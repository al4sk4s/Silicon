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
pub async fn to_animated(bytes: &[u8], malvin: bool) -> Result<(Vec<u8>, u8, u8), ConvErr> {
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
    let args = [
        "-i",
        &mem.path(),
        "-map",
        "0:a:0",
        "-vn",
        "-t",
        &secs.to_string(),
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
        let malvin = std::env::var("MODO_MALVIN").is_ok();
        let (out, fps, q) = to_animated(&b, malvin).await.unwrap();
        eprintln!("fps={fps} q={q} bytes={}", out.len());
        assert!(out.len() <= ANIM_MAX);
    }

    #[tokio::test]
    #[ignore = "precisa de ffmpeg e memfd"]
    async fn video_vira_webp_animado() {
        let mkv = ffmpeg_gen(&["-c:v", "mpeg4", "-f", "matroska"]).await;
        let (out, _, _) = to_animated(&mkv, false).await.unwrap();
        assert!(out.len() <= ANIM_MAX);
        assert!(out.windows(4).any(|w| w == b"ANIM"));
    }

    // Caminho real do bot: animado do ffmpeg + EXIF continua animado e carrega o EXIF.
    #[tokio::test]
    #[ignore = "precisa de ffmpeg"]
    async fn animado_com_exif() {
        let mkv = ffmpeg_gen(&["-c:v", "mpeg4", "-f", "matroska"]).await;
        let (out, _, _) = to_animated(&mkv, false).await.unwrap();
        let w = crate::stickers::exif::with_exif(&out, "Silicon™", "@al4sk4s").unwrap();
        assert!(whatsapp_rust::webp::is_animated(&w));
        assert!(w.windows(4).any(|x| x == b"EXIF"));
    }
}
