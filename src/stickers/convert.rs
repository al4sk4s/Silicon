//! T3: conversão via ffmpeg (stdin/stdout para imagem, memfd para vídeo).
use std::{process::Stdio, time::Duration};
use tokio::{
    io::AsyncReadExt, io::AsyncWriteExt, process::Command, sync::Semaphore, time::timeout,
};

#[derive(Debug, PartialEq, Eq)]
pub enum ConvErr {
    /// Escada esgotada ou timeout: "Mídia pesada demais".
    TooBig,
    /// ffmpeg recusou a entrada: "Formato não suportado".
    Unsupported,
    /// ffmpeg ausente/falha ao subir.
    NoFfmpeg,
    /// Modo `qualidade`: o ffmpeg estourou o tempo (≠ "não coube": não adianta descer a escada).
    Timeout,
}

/// Modo de conversão do vídeo (`video_sticker_mode`); lixo cai em `Qualidade`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Mode {
    Silicon,
    Malvin,
    Qualidade,
}

impl Mode {
    pub fn parse(s: &str) -> Mode {
        match s {
            "silicon" => Mode::Silicon,
            "malvin" => Mode::Malvin,
            _ => Mode::Qualidade,
        }
    }
}

/// Enquadramento (`sticker_framing`); lixo cai em `Esticar`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Framing {
    Esticar,
    Cortar,
    Inteiro,
}

impl Framing {
    pub fn parse(s: &str) -> Framing {
        match s {
            "cortar" => Framing::Cortar,
            "inteiro" => Framing::Inteiro,
            _ => Framing::Esticar,
        }
    }
}

/// Prioridade da escada (`sticker_priority`); lixo cai em `Fluidez` (fps alto, qualidade cai antes).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Priority {
    Nitidez,
    Fluidez,
}

impl Priority {
    pub fn parse(s: &str) -> Priority {
        if s == "nitidez" {
            Priority::Nitidez
        } else {
            Priority::Fluidez
        }
    }
}

/// O que o pedido de conversão pode usar: modo, enquadramento, teto de bytes e duração (s).
#[derive(Clone, Copy, Debug)]
pub struct AnimOpts {
    pub mode: Mode,
    pub framing: Framing,
    pub priority: Priority,
    pub max_bytes: usize,
    pub secs: u32,
}

impl AnimOpts {
    /// Sem som: 10 s e 500 KB (limite oficial do WhatsApp).
    pub fn base(mode: Mode) -> AnimOpts {
        AnimOpts {
            mode,
            framing: Framing::Esticar,
            priority: Priority::Fluidez,
            max_bytes: ANIM_MAX,
            secs: 10,
        }
    }
}

/// Degrau escolhido (para o log): largura de trabalho, fps, qualidade e duração (s) do vídeo.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Rung {
    pub w: u16,
    pub fps: u8,
    pub q: u8,
    pub secs: u32,
}

/// Um ffmpeg de vídeo por vez.
static SEM: Semaphore = Semaphore::const_new(1);
/// Imagem leva ~0,2 s: fila própria, para não esperar um vídeo de 10+ s.
static SEM_IMG: Semaphore = Semaphore::const_new(2);

const STATIC_MAX: usize = 100_000;
const ANIM_MAX: usize = 500_000;

/// (fps, q): primeiro baixa a qualidade, depois o fps. Duração (10 s) e 512x512 nunca mudam.
/// Medido com um vídeo real de 10 s e muito movimento (23/11/2026): 15 fps q0 ≈ 480 KB, 12 fps q0 ≈ 385 KB;
/// vídeo assim só cabe nos degraus de baixo (borrado); vídeo calmo para nos de cima.
const ANIM_LADDER: [(u8, u8); 9] = [
    (20, 50),
    (20, 25),
    (15, 40),
    (15, 20),
    (15, 5),
    (15, 0),
    (12, 0),
    (10, 0),
    (8, 0),
];

enum Run {
    Timeout,
    NoFfmpeg,
    Fail,
}

/// Saída por pipe vem com o tamanho RIFF zerado: corrige e confere `RIFF....WEBP`.
fn fix_riff(mut out: Vec<u8>) -> Option<Vec<u8>> {
    if out.len() < 12 || &out[..4] != b"RIFF" || &out[8..12] != b"WEBP" {
        return None;
    }
    let n = (out.len() - 8) as u32;
    out[4..8].copy_from_slice(&n.to_le_bytes());
    Some(out)
}

/// Modo "malvin" (como o bot MALVIN-XD): baixa para 320 px e sobe para 512 (canvas 512x512 mantido),
/// 15 fps, qualidade alta primeiro; mais leve e mais borrado. Mesma regra: 10 s inteiros.
const MALVIN_LADDER: [(u8, u8); 7] = [
    (15, 75),
    (15, 50),
    (15, 30),
    (15, 10),
    (15, 0),
    (12, 0),
    (10, 0),
];
const MALVIN_FILTER: &str = "scale=320:320,scale=512:512,setsar=1,format=rgba";

/// Estica para o quadrado (sem barras nem encolher): a tela é sempre 512x512.
const FILTER: &str = "scale=512:512,setsar=1,format=rgba";

/// Roda o ffmpeg; `stdin` só para imagem. O stderr não é capturado (nunca logamos conteúdo).
async fn run(
    args: Vec<String>,
    stdin: Option<&[u8]>,
    secs: u64,
    fmt: &str,
) -> Result<Vec<u8>, Run> {
    let mut child = Command::new("ffmpeg")
        .args(["-hide_banner", "-v", "error"])
        .args(&args)
        .args(["-f", fmt, "pipe:1"])
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::null())
        .kill_on_drop(true)
        .spawn()
        .map_err(|e| {
            if e.kind() == std::io::ErrorKind::NotFound {
                Run::NoFfmpeg
            } else {
                Run::Fail
            }
        })?;
    let mut sin = child.stdin.take().ok_or(Run::Fail)?;
    let mut sout = child.stdout.take().ok_or(Run::Fail)?;
    // Escreve em task separada enquanto lê o stdout (evita deadlock); drop fecha o stdin.
    let data = stdin.map(<[u8]>::to_vec);
    tokio::spawn(async move {
        if let Some(d) = data {
            let _ = sin.write_all(&d).await;
        }
    });
    let work = async {
        let mut out = Vec::new();
        sout.read_to_end(&mut out).await.ok()?;
        let st = child.wait().await.ok()?;
        st.success().then_some(out)
    };
    // Estourou: `child` cai e kill_on_drop mata o processo.
    match timeout(Duration::from_secs(secs), work).await {
        Err(_) => Err(Run::Timeout),
        Ok(None) => Err(Run::Fail),
        Ok(Some(out)) => Ok(out),
    }
}

/// Imagem (PNG/JPEG/WebP...) -> WebP 512x512 estático, <= 100.000 B.
pub async fn to_static(bytes: &[u8]) -> Result<Vec<u8>, ConvErr> {
    let _g = SEM_IMG.acquire().await.map_err(|_| ConvErr::NoFfmpeg)?;
    for q in [75, 50, 30] {
        let args = ["-i", "pipe:0", "-frames:v", "1", "-vf"]
            .map(String::from)
            .into_iter()
            .chain([FILTER.to_string()])
            .chain(["-c:v", "libwebp", "-lossless", "0", "-q:v"].map(String::from))
            .chain([q.to_string()])
            .collect();
        match run(args, Some(bytes), 5, "webp").await {
            Err(Run::NoFfmpeg) => return Err(ConvErr::NoFfmpeg),
            Err(Run::Fail) => return Err(ConvErr::Unsupported),
            Err(Run::Timeout) => continue,
            Ok(out) => {
                let out = fix_riff(out).ok_or(ConvErr::Unsupported)?;
                if out.len() <= STATIC_MAX {
                    return Ok(out);
                }
            }
        }
    }
    Err(ConvErr::TooBig)
}

/// Uma tentativa da escada. `Some(bytes)` se coube no teto; timeout conta como "não coube".
async fn attempt(
    path: String,
    fps: u8,
    q: u8,
    filter: &'static str,
) -> Result<Option<Vec<u8>>, ConvErr> {
    let args = vec![
        "-i".into(),
        path,
        "-an".into(),
        "-t".into(),
        "10".into(),
        "-vf".into(),
        format!("fps={fps},{filter}"),
        "-c:v".into(),
        "libwebp".into(),
        "-lossless".into(),
        "0".into(),
        "-compression_level".into(),
        "5".into(), // medido: ~5% menor que 4, ~7% mais lento
        "-q:v".into(),
        q.to_string(),
        "-loop".into(),
        "0".into(),
    ];
    match run(args, None, 25, "webp").await {
        Err(Run::NoFfmpeg) => Err(ConvErr::NoFfmpeg),
        Err(Run::Fail) => Err(ConvErr::Unsupported),
        Err(Run::Timeout) => Ok(None),
        Ok(out) => {
            let out = fix_riff(out).ok_or(ConvErr::Unsupported)?;
            Ok((out.len() <= ANIM_MAX).then_some(out))
        }
    }
}

/// Roda os degraus `idxs` ao mesmo tempo (o encoder WebP usa ~1 núcleo por processo).
async fn round(
    path: &str,
    filter: &'static str,
    combos: &[(u8, u8)],
) -> Result<Vec<Option<Vec<u8>>>, ConvErr> {
    let tasks: Vec<_> = combos
        .iter()
        .map(|&(fps, q)| tokio::spawn(attempt(path.to_string(), fps, q, filter)))
        .collect();
    let mut out = Vec::new();
    for t in tasks {
        out.push(t.await.map_err(|_| ConvErr::NoFfmpeg)??);
    }
    Ok(out)
}

/// Vídeo/GIF -> WebP animado 512x512, <= 500.000 B. Entrada sempre por `memfd::MemFile`.
/// Devolve também (fps, q) usados, para o log.
/// Busca em até 2 rodadas de 3 ffmpeg em paralelo: sonda o topo, o meio e o fim da escada e,
/// se o topo não coube, refina entre a sonda anterior e a primeira que coube (vale o degrau de
/// melhor qualidade que coube, igual à descida um a um, só que ~3x mais rápida).
async fn to_animated_legacy(bytes: &[u8], malvin: bool) -> Result<(Vec<u8>, u8, u8), ConvErr> {
    let (ladder, filter): (&'static [(u8, u8)], &'static str) = if malvin {
        (&MALVIN_LADDER, MALVIN_FILTER)
    } else {
        (&ANIM_LADDER, FILTER)
    };
    let _g = SEM.acquire().await.map_err(|_| ConvErr::NoFfmpeg)?;
    // Vivo até o fim: o ffmpeg lê de /proc/self/fd/N (moov no fim não importa).
    let mem = super::memfd::MemFile::new(bytes).map_err(|_| ConvErr::Unsupported)?;
    let path = mem.path();
    let n = ladder.len();
    let probes = [0, (n - 1) / 2, n - 1];
    let mut res = round(&path, filter, &probes.map(|i| ladder[i])).await?;
    let k = res
        .iter()
        .position(Option::is_some)
        .ok_or(ConvErr::TooBig)?;
    let mut pick = (probes[k], res[k].take().ok_or(ConvErr::TooBig)?);
    if k > 0 {
        let between: Vec<usize> = (probes[k - 1] + 1..probes[k]).collect();
        let combos: Vec<_> = between.iter().map(|&i| ladder[i]).collect();
        let found = round(&path, filter, &combos).await?;
        if let Some((j, out)) = found
            .into_iter()
            .enumerate()
            .find_map(|(j, o)| o.map(|o| (j, o)))
        {
            pick = (between[j], out);
        }
    }
    let (fps, mut q) = ladder[pick.0];
    let mut best = pick.1;
    // Refino: com o fps decidido, sobe o q até o teto de 500 KB (a escada tem degraus largos).
    // Se o degrau de cima é do mesmo fps, o limite é o q dele (já sabemos que não coube).
    if pick.0 > 0 {
        let hi = match ladder[pick.0 - 1] {
            (f, hq) if f == fps => hq,
            _ => (q + 30).min(100),
        };
        let gap = hi.saturating_sub(q);
        if gap >= 4 {
            let cands: Vec<(u8, u8)> = [gap / 4, gap / 2, gap * 3 / 4]
                .iter()
                .map(|d| (fps, q + d))
                .collect();
            let tries = round(&path, filter, &cands).await?;
            if let Some((c, out)) = cands
                .iter()
                .zip(tries)
                .rev()
                .find_map(|(c, o)| o.map(|o| (*c, o)))
            {
                q = c.1;
                best = out;
            }
        }
    }
    drop(mem);
    Ok((best, fps, q))
}

// ---- Modo `qualidade` (spec 016) ----

/// (largura de trabalho, fps, q). Medido na bancada (2026-12-06, clips reais de 20–30 s): clip de muito
/// movimento só cabe nos degraus de baixo; clip calmo para nos de cima. Os 7 primeiros têm q ≥ 40.
const NITIDEZ: [(u16, u8, u8); 12] = [
    (512, 15, 80),
    (512, 12, 75),
    (512, 10, 70),
    (512, 8, 65),
    (448, 8, 60),
    (384, 8, 55),
    (320, 6, 50),
    (256, 6, 40),
    (224, 6, 30),
    (192, 6, 20),
    (192, 5, 15),
    (160, 4, 10),
];
/// Padrão: segura 15 fps e deixa a qualidade cair antes da resolução (spec 016, pedido do dono).
const FLUIDEZ: [(u16, u8, u8); 17] = [
    (512, 15, 80),
    (512, 15, 70),
    (512, 15, 60),
    (512, 15, 50),
    (512, 15, 40),
    (448, 15, 40),
    (448, 12, 40),
    (384, 12, 35),
    (384, 12, 30),
    (320, 12, 30),
    (320, 10, 25),
    (256, 10, 25),
    (256, 8, 20),
    (224, 8, 18),
    (192, 8, 15),
    (192, 6, 12),
    (160, 6, 10),
];
/// Tempo máximo de um pedido inteiro (conversão); passou, desiste.
const TOTAL_BUDGET_S: u64 = 300;
/// Encodes completos por pedido (a estimativa por amostra evita o resto).
const MAX_FULL: usize = 3;

/// Timeout de um encode completo: 4× a duração, no mínimo 25 s.
fn full_timeout(secs: u32) -> u64 {
    (4 * u64::from(secs)).max(25)
}

/// Bytes estimados de `secs` s a partir de bytes/s medidos nas amostras, com 10 % de margem
/// (bancada: real/estimado ficou entre 0,7 e 1,16).
fn estimate(rate_bps: u64, secs: u32) -> u64 {
    rate_bps * u64::from(secs) * 11 / 10
}

/// Durações tentadas, da maior para a menor: se nem o último degrau bom cabe, encurta (o som
/// acompanha). `fit` = duração que cabe nesse degrau (pela amostra); sem ela, metade.
fn stages(eff: u32, fit: Option<u32>) -> Vec<u32> {
    let mut v = vec![eff];
    for s in [fit.unwrap_or(eff / 2), 10] {
        if s >= 10 && s < *v.last().unwrap_or(&0) {
            v.push(s);
        }
    }
    v
}

/// Filtro do degrau: enquadra em `w`x`w`, sobe para 512x512 (a tela é sempre 512) e fixa o pixel.
fn rung_vf(framing: Framing, w: u16) -> String {
    let up = if w < 512 {
        ",scale=512:512:flags=lanczos"
    } else {
        ""
    };
    match framing {
        Framing::Esticar => format!("scale={w}:{w}:flags=lanczos{up},setsar=1,format=yuv420p"),
        Framing::Cortar => format!(
            "scale={w}:{w}:force_original_aspect_ratio=increase:flags=lanczos,crop={w}:{w}{up},setsar=1,format=yuv420p"
        ),
        Framing::Inteiro => format!(
            "scale={w}:{w}:force_original_aspect_ratio=decrease:flags=lanczos,format=yuva420p,pad={w}:{w}:(ow-iw)/2:(oh-ih)/2:color=black@0{up},setsar=1,format=yuva420p"
        ),
    }
}

/// Um encode WebP animado do intermediário: `ss` = início (s), `t` = duração (s).
async fn webp_q(
    path: &str,
    ss: f64,
    t: u32,
    r: (u16, u8, u8),
    framing: Framing,
    tmo: u64,
) -> Result<Vec<u8>, Run> {
    let args = vec![
        "-ss".into(),
        format!("{ss:.2}"),
        "-i".into(),
        path.to_string(),
        "-an".into(),
        "-t".into(),
        t.to_string(),
        "-vf".into(),
        format!("fps={},{}", r.1, rung_vf(framing, r.0)),
        "-c:v".into(),
        "libwebp_anim".into(),
        "-lossless".into(),
        "0".into(),
        "-compression_level".into(),
        "5".into(),
        "-q:v".into(),
        r.2.to_string(),
        "-loop".into(),
        "0".into(),
    ];
    let out = run(args, None, tmo, "webp").await?;
    fix_riff(out).ok_or(Run::Fail)
}

/// bytes/s do degrau. Em 3 janelas (início, meio, fim) encoda 1 s e 3 s: a diferença/2 é o custo
/// marginal por segundo, sem o quadro-chave inicial (que inflaria 4–5× clips calmos; bancada).
/// `None` = nenhuma janela rendeu (a estimativa é só uma ajuda; o encode completo decide).
async fn sample_rate(
    path: &str,
    dur: f64,
    r: (u16, u8, u8),
    framing: Framing,
) -> Result<Option<u64>, ConvErr> {
    let ss = [0.0, dur * 0.45, (dur - 3.5).max(0.0)];
    let tasks: Vec<_> = ss
        .into_iter()
        .flat_map(|ss| [(ss, 1), (ss, 3)])
        .map(|(ss, t)| {
            let p = path.to_string();
            tokio::spawn(async move { webp_q(&p, ss, t, r, framing, 25).await })
        })
        .collect();
    let mut sizes = Vec::new();
    for t in tasks {
        match t.await.map_err(|_| ConvErr::NoFfmpeg)? {
            Err(Run::NoFfmpeg) => return Err(ConvErr::NoFfmpeg),
            Ok(o) => sizes.push(o.len() as u64),
            Err(_) => sizes.push(0),
        }
    }
    let rates: Vec<u64> = sizes
        .chunks(2)
        .filter_map(|w| match (w[0], w[1]) {
            (0, _) => None,
            (b1, b3) if b3 > b1 => Some((b3 - b1) / 2),
            (b1, _) => Some(b1),
        })
        .collect();
    Ok((!rates.is_empty()).then(|| rates.iter().sum::<u64>() / rates.len() as u64))
}

/// Vídeo/GIF -> WebP animado 512x512 pelo modo `qualidade`: decodifica 1× para um intermediário
/// (x264 crf10, ≤512 px, ≤20 fps) e, por degrau, mede 3 janelas de 1 s para estimar o tamanho,
/// gastando no máximo `MAX_FULL` encodes completos.
async fn to_animated_q(bytes: &[u8], o: &AnimOpts) -> Result<(Vec<u8>, Rung), ConvErr> {
    let _g = SEM.acquire().await.map_err(|_| ConvErr::NoFfmpeg)?;
    let t0 = std::time::Instant::now();
    let src = super::memfd::MemFile::new(bytes).map_err(|_| ConvErr::Unsupported)?;
    let args = [
        "-i",
        &src.path(),
        "-an",
        "-t",
        &o.secs.to_string(),
        "-vf",
        "fps=20,scale=512:512:force_original_aspect_ratio=decrease:force_divisible_by=2:flags=lanczos",
        "-c:v",
        "libx264",
        "-crf",
        "10",
        "-preset",
        "veryfast",
        "-pix_fmt",
        "yuv420p",
    ]
    .map(String::from)
    .to_vec();
    let inter = match run(args, None, full_timeout(o.secs), "matroska").await {
        Ok(b) if !b.is_empty() => b,
        Ok(_) | Err(Run::Fail) => return Err(ConvErr::Unsupported),
        Err(Run::NoFfmpeg) => return Err(ConvErr::NoFfmpeg),
        Err(Run::Timeout) => return Err(ConvErr::Timeout),
    };
    // A duração real da origem manda: vídeo mais curto que o teto não gera estágios à toa.
    let dur = match probe_source(bytes).await.and_then(|i| i.video_ms) {
        Some(ms) => (f64::from(ms) / 1000.0).min(f64::from(o.secs)),
        None => f64::from(o.secs),
    };
    drop(src);
    let mem = super::memfd::MemFile::new(&inter).map_err(|_| ConvErr::Unsupported)?;
    drop(inter);
    let path = mem.path();
    let ladder: &[(u16, u8, u8)] = match o.priority {
        Priority::Nitidez => &NITIDEZ,
        Priority::Fluidez => &FLUIDEZ,
    };
    let eff = (dur.ceil() as u32).clamp(1, o.secs);
    let curto = dur <= 3.0; // barato: sem estimativa, vale a escada inteira
    let mut rates: Vec<Option<Option<u64>>> = vec![None; ladder.len()];
    let mut full = 0;
    // Antes do último estágio só valem os degraus com ≥ 256 px: encurtar o vídeo é melhor que 160–224 px.
    let piso = ladder.iter().take_while(|r| r.0 >= 256).count();
    // Duração que cabe no pior degrau bom: o 2º estágio é ela (ex.: 13 s) e não metade (15 s) nem 10 s.
    let mut fit = None;
    if !curto && eff > 10 {
        let r = sample_rate(&path, dur, ladder[piso - 1], o.framing).await?;
        rates[piso - 1] = Some(r);
        fit = r
            .filter(|&b| b > 0)
            .map(|b| (o.max_bytes as u64 * 10 / (b * 11)) as u32);
    }
    let sts = stages(eff, fit);
    for (si, &st) in sts.iter().enumerate() {
        let lim = if si + 1 == sts.len() {
            ladder.len()
        } else {
            piso
        };
        for (i, &r) in ladder[..lim].iter().enumerate() {
            if !curto {
                if rates[i].is_none() {
                    rates[i] = Some(sample_rate(&path, dur, r, o.framing).await?);
                }
                let est = rates[i].flatten().map(|b| estimate(b, st));
                eprintln!(
                    "DBG st={st} i={i} rate={:?} est={est:?} dur={dur}",
                    rates[i]
                );
                if est.is_some_and(|e| e > o.max_bytes as u64) {
                    continue;
                }
            }
            if t0.elapsed().as_secs() > TOTAL_BUDGET_S {
                return Err(ConvErr::Timeout);
            }
            full += 1;
            match webp_q(&path, 0.0, st, r, o.framing, full_timeout(st)).await {
                Ok(out) if out.len() <= o.max_bytes => {
                    let rung = Rung {
                        w: r.0,
                        fps: r.1,
                        q: r.2,
                        secs: st,
                    };
                    return Ok((out, rung));
                }
                Ok(_) => {}
                Err(Run::NoFfmpeg) => return Err(ConvErr::NoFfmpeg),
                Err(Run::Timeout) => return Err(ConvErr::Timeout),
                Err(Run::Fail) => return Err(ConvErr::Unsupported),
            }
            if !curto && full >= MAX_FULL {
                return Err(ConvErr::TooBig);
            }
        }
    }
    Err(ConvErr::TooBig)
}

/// Vídeo/GIF -> WebP animado 512x512 dentro de `o.max_bytes`. `silicon`/`malvin` ficam como eram
/// (10 s, 500 KB, `libwebp`); `qualidade` usa o encoder e a escada novos.
pub async fn to_animated(bytes: &[u8], o: &AnimOpts) -> Result<(Vec<u8>, Rung), ConvErr> {
    match o.mode {
        Mode::Qualidade => to_animated_q(bytes, o).await,
        m => {
            let (b, fps, q) = to_animated_legacy(bytes, m == Mode::Malvin).await?;
            let w = if m == Mode::Malvin { 320 } else { 512 };
            Ok((
                b,
                Rung {
                    w,
                    fps,
                    q,
                    secs: 10,
                },
            ))
        }
    }
}

/// Primeira trilha de áudio -> Ogg/Opus mono, até `secs` s. Sem áudio -> `Ok(None)`.
pub async fn extract_audio(bytes: &[u8], secs: u32) -> Result<Option<Vec<u8>>, ConvErr> {
    let _g = SEM.acquire().await.map_err(|_| ConvErr::NoFfmpeg)?;
    let mem = super::memfd::MemFile::new(bytes).map_err(|_| ConvErr::Unsupported)?;
    // Sem faixa de áudio o ffmpeg falha ("does not contain any stream"); a mídia já foi lida com
    // sucesso pelo `to_animated`, então falha aqui = sem áudio, não erro (sem ler stderr).
    let probe = ["-i", &mem.path(), "-map", "0:a:0", "-vn", "-t", "0.1"]
        .map(String::from)
        .to_vec();
    match run(probe, None, 10, "null").await {
        Ok(_) => {}
        Err(Run::NoFfmpeg) => return Err(ConvErr::NoFfmpeg),
        Err(Run::Timeout) => return Err(ConvErr::TooBig),
        Err(Run::Fail) => return Ok(None),
    }
    // Duração real do trecho (a mídia pode ser mais curta que `secs`): o fade-out vai no fim dele.
    let real = probe_source(bytes)
        .await
        .and_then(|i| i.video_ms)
        .map_or(f64::from(secs), |ms| {
            (f64::from(ms) / 1000.0).min(f64::from(secs))
        });
    let fade = format!(
        "afade=t=in:d=0.02,afade=t=out:st={:.2}:d=0.12",
        (real - 0.12).max(0.0)
    );
    let args = [
        "-i",
        &mem.path(),
        "-map",
        "0:a:0",
        "-vn",
        "-t",
        &secs.to_string(),
        "-af",
        &fade,
        "-c:a",
        "libopus",
        "-b:a",
        "32k",
        "-ac",
        "1",
    ]
    .map(String::from)
    .to_vec();
    match run(args, None, 15, "ogg").await {
        Err(Run::NoFfmpeg) => Err(ConvErr::NoFfmpeg),
        Err(Run::Fail) => Err(ConvErr::Unsupported),
        Err(Run::Timeout) => Err(ConvErr::TooBig),
        Ok(out) => Ok((!out.is_empty()).then_some(out)),
    }
}

/// Spec 014: a duração declarada (s) diverge da real (ms) por mais de 300 ms?
pub fn diverge(declared_s: u32, real_ms: u32) -> bool {
    (i64::from(declared_s) * 1000 - i64::from(real_ms)).abs() > 300
}

/// Fatos da mídia de origem, só para o Debug (spec 014).
#[derive(Debug, Default, PartialEq, Eq)]
pub struct SrcInfo {
    pub video_ms: Option<u32>,
    pub a_codec: Option<String>,
    pub a_rate: Option<u32>,
    pub has_audio: bool,
}

/// Lê a saída padrão do ffprobe (`[STREAM]`/`[FORMAT]` com `chave=valor`). Vazio -> tudo "não".
pub fn parse_src(txt: &str) -> SrcInfo {
    let mut info = SrcInfo::default();
    let (mut tipo, mut codec, mut rate) = (String::new(), String::new(), String::new());
    for l in txt.lines() {
        match l.split_once('=') {
            Some(("codec_type", v)) => tipo = v.into(),
            Some(("codec_name", v)) => codec = v.into(),
            Some(("sample_rate", v)) => rate = v.into(),
            Some(("duration", v)) => {
                info.video_ms = v.parse::<f64>().ok().map(|s| (s * 1000.0).round() as u32);
            }
            _ if l == "[/STREAM]" => {
                if tipo == "audio" && !info.has_audio {
                    info.has_audio = true;
                    info.a_codec = Some(codec.clone());
                    info.a_rate = rate.parse().ok();
                }
                (tipo, codec, rate) = Default::default();
            }
            _ => {}
        }
    }
    info
}

/// ffprobe sobre um memfd (seekable: o pipe devolve duração N/A). Stdout só; None se falhar.
async fn ffprobe(bytes: &[u8], entries: &str) -> Option<String> {
    let mem = super::memfd::MemFile::new(bytes).ok()?;
    let out = timeout(
        Duration::from_secs(10),
        Command::new("ffprobe")
            .args(["-v", "error", "-show_entries", entries, "-i", &mem.path()])
            .stdin(Stdio::null())
            .stderr(Stdio::null())
            .kill_on_drop(true)
            .output(),
    )
    .await
    .ok()?
    .ok()?;
    out.status
        .success()
        .then(|| String::from_utf8_lossy(&out.stdout).into_owned())
}

/// Sonda a origem (duração, faixa de áudio). `None` = ffprobe falhou (≠ "sem faixa").
pub async fn probe_source(bytes: &[u8]) -> Option<SrcInfo> {
    let t = ffprobe(
        bytes,
        "stream=codec_type,codec_name,sample_rate:format=duration",
    )
    .await?;
    Some(parse_src(&t))
}

/// Duração (ms) que o container do Ogg declara; difere da decodificada = Ogg mal fechado.
pub async fn probe_ogg(ogg: &[u8]) -> Option<u32> {
    parse_src(&ffprobe(ogg, "format=duration").await?).video_ms
}

/// Diagnóstico: (pico, RMS, duração em ms) do áudio extraído, em escala 0..32767. None se não decodificar.
/// Só para a aba Debug dizer se o som está mudo na origem.
pub async fn audio_level(ogg: &[u8]) -> Option<(u16, u32, u32)> {
    let args = ["-i", "pipe:0", "-ac", "1", "-ar", "8000"]
        .map(String::from)
        .to_vec();
    let pcm = run(args, Some(ogg), 10, "s16le").await.ok()?;
    let s: Vec<i16> = pcm
        .as_chunks::<2>()
        .0
        .iter()
        .map(|b| i16::from_le_bytes(*b))
        .collect();
    if s.is_empty() {
        return None;
    }
    let peak = s.iter().map(|v| v.unsigned_abs()).max()?;
    let rms = (s.iter().map(|&v| f64::from(v).powi(2)).sum::<f64>() / s.len() as f64).sqrt();
    Some((peak, rms as u32, (s.len() / 8) as u32)) // 8000 amostras/s = 8 por ms
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn fix_riff_corrige_tamanho_e_valida() {
        let mut v = b"RIFF\0\0\0\0WEBPVP8 xx".to_vec();
        let n = (v.len() - 8) as u32;
        v = fix_riff(v).unwrap();
        assert_eq!(v[4..8], n.to_le_bytes());
        assert!(fix_riff(b"RIFF\0\0\0\0WAVEfmt ".to_vec()).is_none());
        assert!(fix_riff(b"RIFF".to_vec()).is_none());
    }

    #[test]
    fn diverge_fronteiras() {
        assert!(!diverge(9, 9000));
        assert!(diverge(10, 9000));
        assert!(!diverge(10, 10_100));
        assert!(!diverge(10, 9700) && !diverge(10, 10_300)); // 300 ms ainda ok
        assert!(diverge(10, 9699) && diverge(10, 10_301));
    }

    #[test]
    fn parse_src_casos() {
        let com = "[STREAM]\ncodec_name=mpeg4\ncodec_type=video\n[/STREAM]\n[STREAM]\ncodec_name=aac\ncodec_type=audio\nsample_rate=44100\n[/STREAM]\n[FORMAT]\nduration=3.023000\n[/FORMAT]\n";
        let i = parse_src(com);
        assert_eq!(i.video_ms, Some(3023));
        assert!(i.has_audio && i.a_codec.as_deref() == Some("aac") && i.a_rate == Some(44100));
        let sem = "[STREAM]\ncodec_name=h264\ncodec_type=video\n[/STREAM]\n[FORMAT]\nduration=N/A\n[/FORMAT]\n";
        let i = parse_src(sem);
        assert!(!i.has_audio && i.video_ms.is_none());
        assert_eq!(parse_src(""), SrcInfo::default());
    }

    /// Ogg/Opus mono de `s` segundos, como o `extract_audio` gera.
    async fn ogg_gen(s: &str) -> Vec<u8> {
        let o = Command::new("ffmpeg")
            .args(["-hide_banner", "-v", "error", "-f", "lavfi", "-i"])
            .arg(format!("sine=d={s}"))
            .args([
                "-c:a", "libopus", "-b:a", "32k", "-ac", "1", "-f", "ogg", "pipe:1",
            ])
            .output()
            .await
            .unwrap();
        assert!(o.status.success());
        o.stdout
    }

    #[tokio::test]
    #[ignore = "precisa de ffmpeg, ffprobe e memfd"]
    async fn ogg_duracao_real_e_container() {
        for (s, ms) in [("9", 9000), ("10.8", 10_800)] {
            let ogg = ogg_gen(s).await;
            let dec = audio_level(&ogg).await.unwrap().2;
            let cont = probe_ogg(&ogg).await.unwrap();
            assert!(dec.abs_diff(ms) <= 300, "decodificado {dec} vs {ms}");
            assert!(cont.abs_diff(ms) <= 300, "container {cont} vs {ms}");
        }
    }

    /// Áudio extraído de um vídeo de 12 s com som: Ogg ≈ 12 s (fade não corta) e só a 1ª faixa.
    #[tokio::test]
    #[ignore = "precisa de ffmpeg, ffprobe e memfd"]
    async fn extract_audio_dura_o_que_o_video() {
        let o = Command::new("ffmpeg")
            .args(["-hide_banner", "-v", "error", "-f", "lavfi", "-i"])
            .arg("testsrc=size=320x240:rate=15:duration=12")
            .args([
                "-f",
                "lavfi",
                "-i",
                "sine=d=12",
                "-c:v",
                "mpeg4",
                "-c:a",
                "aac",
            ])
            .args(["-f", "matroska", "pipe:1"])
            .output()
            .await
            .unwrap();
        assert!(o.status.success());
        let ogg = extract_audio(&o.stdout, 30).await.unwrap().unwrap();
        let ms = audio_level(&ogg).await.unwrap().2;
        assert!(ms.abs_diff(12_000) <= 300, "{ms}");
        let cut = extract_audio(&o.stdout, 5).await.unwrap().unwrap();
        assert!(audio_level(&cut).await.unwrap().2.abs_diff(5000) <= 300);
    }

    #[tokio::test]
    #[ignore = "precisa de ffmpeg, ffprobe e memfd"]
    async fn probe_source_com_e_sem_audio() {
        let mkv = ffmpeg_gen(&["-c:v", "mpeg4", "-f", "matroska"]).await;
        let i = probe_source(&mkv).await.unwrap();
        assert!(!i.has_audio && i.video_ms.is_some());
        assert!(probe_source(b"lixo").await.is_none());
    }

    async fn ffmpeg_gen(args: &[&str]) -> Vec<u8> {
        let o = Command::new("ffmpeg")
            .args([
                "-hide_banner",
                "-v",
                "error",
                "-f",
                "lavfi",
                "-i",
                "testsrc=size=640x480:rate=15",
                "-t",
                "3",
            ])
            .args(args)
            .arg("pipe:1")
            .output()
            .await
            .unwrap();
        assert!(o.status.success());
        o.stdout
    }

    #[test]
    fn escada_so_mexe_em_fps_e_q() {
        // 512x512 e 10 s são fixos; cada fps desce o q antes de o fps cair.
        assert!(FILTER.starts_with("scale=512:512") && !FILTER.contains("pad"));
        for w in ANIM_LADDER.windows(2) {
            assert!(w[1].0 < w[0].0 || (w[1].0 == w[0].0 && w[1].1 < w[0].1));
        }
    }

    #[test]
    fn escadas_qualidade() {
        for l in [&NITIDEZ[..], &FLUIDEZ[..]] {
            for w in l.windows(2) {
                assert!(w[1].0 <= w[0].0 && w[1].1 <= w[0].1 && w[1].2 <= w[0].2);
                assert_ne!(w[0], w[1]);
            }
            assert!(l[..7].iter().all(|r| r.2 >= 40)); // RF2: q baixo só no fim
            assert_eq!(l[0].0, 512);
        }
    }

    #[test]
    fn timeout_estimativa_e_estagios() {
        assert_eq!(full_timeout(1), 25);
        assert_eq!(full_timeout(30), 120);
        assert_eq!(full_timeout(60), 240);
        assert_eq!(estimate(10_000, 30), 330_000);
        assert_eq!(stages(60, None), [60, 30, 10]);
        assert_eq!(stages(30, None), [30, 15, 10]);
        assert_eq!(stages(30, Some(13)), [30, 13, 10]);
        assert_eq!(stages(30, Some(8)), [30, 10]);
        assert_eq!(stages(30, Some(40)), [30, 10]);
        assert_eq!(stages(12, None), [12, 10]);
        assert_eq!(stages(10, None), [10]);
        assert_eq!(stages(4, None), [4]);
    }

    #[test]
    fn parse_de_modo_enquadramento_prioridade() {
        assert_eq!(Mode::parse("silicon"), Mode::Silicon);
        assert_eq!(Mode::parse("malvin"), Mode::Malvin);
        assert_eq!(Mode::parse("lixo"), Mode::Qualidade);
        assert_eq!(Framing::parse("cortar"), Framing::Cortar);
        assert_eq!(Framing::parse("inteiro"), Framing::Inteiro);
        assert_eq!(Framing::parse("x"), Framing::Esticar);
        assert_eq!(Priority::parse("nitidez"), Priority::Nitidez);
        assert_eq!(Priority::parse("x"), Priority::Fluidez);
    }

    #[test]
    fn filtros_de_enquadramento() {
        assert!(rung_vf(Framing::Esticar, 512).ends_with("format=yuv420p"));
        assert!(!rung_vf(Framing::Esticar, 512).contains(",scale=512:512"));
        assert!(rung_vf(Framing::Esticar, 256).contains("scale=512:512"));
        assert!(rung_vf(Framing::Cortar, 512).contains("crop=512:512"));
        let i = rung_vf(Framing::Inteiro, 512);
        assert!(i.contains("pad=") && i.ends_with("format=yuva420p"));
    }

    #[test]
    fn sondas_cobrem_a_escada() {
        // 3 sondas (topo, meio, fim) deixam no máximo 3 degraus por rodada de refino.
        for n in [ANIM_LADDER.len(), MALVIN_LADDER.len()] {
            let p = [0, (n - 1) / 2, n - 1];
            assert!(p.windows(2).all(|w| w[1] - w[0] - 1 <= 3));
        }
    }

    #[tokio::test]
    #[ignore = "precisa de ffmpeg"]
    async fn png_vira_webp_estatico() {
        let png = ffmpeg_gen(&["-frames:v", "1", "-f", "image2pipe", "-c:v", "png"]).await;
        let out = to_static(&png).await.unwrap();
        assert!(out.len() <= STATIC_MAX);
        assert_eq!(&out[..4], b"RIFF");
        assert_eq!(&out[8..12], b"WEBP");
        assert!(matches!(&out[12..16], b"VP8 " | b"VP8X" | b"VP8L"));
    }

    /// Vídeo real do dono: `VIDEO_TESTE=/caminho.mp4 cargo test -j1 video_real -- --ignored --nocapture`.
    #[tokio::test]
    #[ignore = "precisa de ffmpeg e VIDEO_TESTE"]
    async fn video_real_cabe_inteiro() {
        let b = std::fs::read(std::env::var("VIDEO_TESTE").unwrap()).unwrap();
        let mode = std::env::var("MODO").map_or(Mode::Qualidade, |m| Mode::parse(&m));
        let secs = std::env::var("SECS").map_or(10, |v| v.parse().unwrap());
        let o = AnimOpts {
            secs,
            max_bytes: if secs > 10 { 900_000 } else { ANIM_MAX },
            ..AnimOpts::base(mode)
        };
        let (out, r) = to_animated(&b, &o).await.unwrap();
        eprintln!("{r:?} bytes={}", out.len());
        assert!(out.len() <= o.max_bytes);
    }

    #[tokio::test]
    #[ignore = "precisa de ffmpeg e memfd"]
    async fn video_vira_webp_animado() {
        let mkv = ffmpeg_gen(&["-c:v", "mpeg4", "-f", "matroska"]).await;
        for mode in [Mode::Silicon, Mode::Malvin, Mode::Qualidade] {
            let (out, _) = to_animated(&mkv, &AnimOpts::base(mode)).await.unwrap();
            assert!(out.len() <= ANIM_MAX, "{mode:?}");
            assert!(out.windows(4).any(|w| w == b"ANIM"), "{mode:?}");
        }
    }

    /// Cada enquadramento sai 512x512 animado, e 30 s com teto de 900 KB cabem.
    #[tokio::test]
    #[ignore = "precisa de ffmpeg, ffprobe e memfd"]
    async fn qualidade_30s_cabe_no_teto() {
        let o = Command::new("ffmpeg")
            .args(["-hide_banner", "-v", "error", "-f", "lavfi", "-i"])
            .arg("testsrc2=size=1280x720:rate=30")
            .args(["-t", "30", "-c:v", "mpeg4", "-f", "matroska", "pipe:1"])
            .output()
            .await
            .unwrap();
        assert!(o.status.success());
        for framing in [Framing::Esticar, Framing::Cortar, Framing::Inteiro] {
            let opts = AnimOpts {
                framing,
                secs: 30,
                max_bytes: 900_000,
                ..AnimOpts::base(Mode::Qualidade)
            };
            let (out, r) = to_animated(&o.stdout, &opts).await.unwrap();
            assert!(out.len() <= 900_000, "{framing:?} {r:?} {}", out.len());
            assert!((10..=30).contains(&r.secs), "{r:?}"); // clip pesado pode encurtar, nunca passa do pedido
            assert!(whatsapp_rust::webp::is_animated(&out));
            // canvas 512x512: VP8X guarda (largura-1) e (altura-1) em 3 bytes
            let v = out.windows(4).position(|w| w == b"VP8X").unwrap() + 8;
            let dim =
                |i: usize| u32::from_le_bytes([out[v + i], out[v + i + 1], out[v + i + 2], 0]) + 1;
            assert_eq!((dim(4), dim(7)), (512, 512));
        }
    }

    // Caminho real do bot: animado do ffmpeg + EXIF continua animado e carrega o EXIF.
    #[tokio::test]
    #[ignore = "precisa de ffmpeg"]
    async fn animado_com_exif() {
        let mkv = ffmpeg_gen(&["-c:v", "mpeg4", "-f", "matroska"]).await;
        let (out, _) = to_animated(&mkv, &AnimOpts::base(Mode::Qualidade))
            .await
            .unwrap();
        let w = crate::stickers::exif::with_exif(&out, "Silicon™", "@al4sk4s").unwrap();
        assert!(whatsapp_rust::webp::is_animated(&w));
        assert!(w.windows(4).any(|x| x == b"EXIF"));
    }
}
