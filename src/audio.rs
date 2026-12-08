//! Spec 013: `/audio` — só o som de um link ou de uma mídia citada, enviado como MP3.
use crate::download::{DlError, Platform, cookies_dir, url, ytdlp};
use std::path::Path;
use std::time::Duration;
use whatsapp_rust::prelude::*;

/// Teto de entrada (link e mídia do chat), igual ao do YouTube no `/baixar`.
const MAX_IN: u64 = 500 * 1024 * 1024;
/// Acima disso o mp3 vai como documento (limite de `audioMessage` a medir no [WA]).
const MAX_AUDIO: u64 = 100 * 1024 * 1024;
const REACOES: &[&str] = &["🎧", "🎵", "🎶", "⏳"];

#[derive(Debug, PartialEq)]
pub enum AudioErr {
    Usage,
    NoAudio,
    Unsupported,
    Dl(DlError),
}

impl AudioErr {
    fn reply(&self) -> &'static str {
        match self {
            AudioErr::Usage => "Uso: /audio <link> ou responda a um vídeo/áudio com /audio.",
            AudioErr::NoAudio => "Isso não tem áudio.",
            AudioErr::Unsupported => "Esse tipo de arquivo não dá para tirar áudio.",
            AudioErr::Dl(e) => e.reply(),
        }
    }
}

/// `/audio` (sem caixa, sem apelido). Some(resto do texto) se for o comando.
pub fn parse_cmd(text: &str) -> Option<&str> {
    let t = text.trim_start();
    let end = t.find(char::is_whitespace).unwrap_or(t.len());
    let (first, rest) = t.split_at(end);
    first.eq_ignore_ascii_case("/audio").then_some(rest.trim())
}

#[derive(Debug, PartialEq)]
enum Src {
    Link(Platform, String),
    Media,
}

/// Escolhe a fonte (pura): link do argumento ou do texto citado vence a mídia.
/// `media`: None = sem mídia; Some(false) = mídia que não serve (foto, PDF...).
fn pick(arg: &str, quoted: Option<&str>, media: Option<bool>) -> Result<Src, AudioErr> {
    let text = if url::first_url(arg).is_some() {
        arg
    } else {
        quoted.unwrap_or("")
    };
    match url::validate(text) {
        Ok((p, l)) => Ok(Src::Link(p, l)),
        Err(DlError::NoUrl) => match media {
            Some(true) => Ok(Src::Media),
            Some(false) => Err(AudioErr::Unsupported),
            None => Err(AudioErr::Usage),
        },
        Err(e) => Err(AudioErr::Dl(e)),
    }
}

/// Mídia da mensagem citada (ou da própria, comando na legenda).
enum Media {
    Video(wa::message::VideoMessage),
    Audio(wa::message::AudioMessage),
    Doc(wa::message::DocumentMessage),
    Bad,
}

fn media_of(msg: &wa::Message) -> Option<Media> {
    use crate::docs::{DocKind, classify_doc};
    let src = msg
        .context_info()
        .and_then(|c| c.quoted_message.as_option())
        .unwrap_or(msg);
    let b = src.get_base_message();
    if let Some(v) = b.video_message.as_option() {
        Some(Media::Video(v.clone()))
    } else if let Some(a) = b.audio_message.as_option() {
        Some(Media::Audio(a.clone()))
    } else if let Some(d) = b.document_message.as_option() {
        let k = classify_doc(
            d.mimetype.as_deref().unwrap_or(""),
            d.file_name.as_deref().unwrap_or(""),
        );
        match k {
            Some(DocKind::Audio | DocKind::Video | DocKind::Gif) => Some(Media::Doc(d.clone())),
            _ => Some(Media::Bad),
        }
    } else if b.image_message.as_option().is_some() || b.sticker_message.as_option().is_some() {
        Some(Media::Bad)
    } else {
        None
    }
}

async fn say(ctx: &MessageContext, sent: &crate::wa::Sent, t: &str) {
    if let Ok(r) = ctx.reply_quoting(t).await {
        sent.add(r.message_id.as_str());
    }
}

/// ffmpeg → MP3 128 kbps em `out`. Sem faixa de áudio = `NoAudio`.
/// shortcut: sempre reencoda (nem copia mp3), simples; trocar por `-c:a copy` se pesar.
async fn to_mp3(input: &str, out: &Path) -> Result<(), AudioErr> {
    let cmd = tokio::process::Command::new("ffmpeg")
        .args(["-nostdin", "-hide_banner", "-loglevel", "error", "-y", "-i"])
        .arg(input)
        .args([
            "-vn",
            "-map",
            "0:a:0",
            "-c:a",
            "libmp3lame",
            "-b:a",
            "128k",
            "-id3v2_version",
            "3",
        ])
        .arg(out)
        .stdin(std::process::Stdio::null())
        .stdout(std::process::Stdio::null())
        .stderr(std::process::Stdio::piped())
        .kill_on_drop(true)
        .output();
    let o = match tokio::time::timeout(Duration::from_secs(600), cmd).await {
        Ok(Ok(o)) => o,
        Ok(Err(_)) => return Err(AudioErr::Dl(DlError::Missing)),
        Err(_) => return Err(AudioErr::Dl(DlError::Timeout)),
    };
    if o.status.success() {
        return Ok(());
    }
    let err = String::from_utf8_lossy(&o.stderr);
    if err.contains("matches no streams") || err.contains("does not contain any stream") {
        Err(AudioErr::NoAudio)
    } else {
        Err(AudioErr::Dl(DlError::Other))
    }
}

/// Duração do mp3 em segundos (ffprobe); None se falhar.
async fn duration(path: &Path) -> Option<u32> {
    let cmd = tokio::process::Command::new("ffprobe")
        .args(["-v", "error", "-show_entries", "format=duration"])
        .args(["-of", "csv=p=0"])
        .arg(path)
        .stdin(std::process::Stdio::null())
        .stderr(std::process::Stdio::null())
        .kill_on_drop(true)
        .output();
    let o = tokio::time::timeout(Duration::from_secs(30), cmd)
        .await
        .ok()?
        .ok()?;
    let s: f64 = String::from_utf8_lossy(&o.stdout).trim().parse().ok()?;
    Some(s.round() as u32)
}

/// Baixa a mídia citada e converte (vídeo vai em memfd, nunca toca o disco).
async fn from_chat(ctx: &MessageContext, m: Media, out: &Path) -> Result<(), AudioErr> {
    use whatsapp_rust::download::DownloadLimits;
    let lim = DownloadLimits::new(MAX_IN + 65_536, MAX_IN);
    let (len, bytes) = match &m {
        Media::Video(v) => (v.file_length, ctx.client.download(v, lim).await),
        Media::Audio(a) => (a.file_length, ctx.client.download(a, lim).await),
        Media::Doc(d) => (d.file_length, ctx.client.download(d, lim).await),
        Media::Bad => return Err(AudioErr::Unsupported),
    };
    if len.unwrap_or(0) > MAX_IN {
        return Err(AudioErr::Dl(DlError::TooBig));
    }
    let bytes = bytes.map_err(|_| AudioErr::Dl(DlError::Other))?;
    let mem =
        crate::stickers::memfd::MemFile::new(&bytes).map_err(|_| AudioErr::Dl(DlError::Other))?;
    drop(bytes);
    to_mp3(&mem.path(), out).await
}

/// Trata `/audio`. Log só com origem, bytes e segundos (nunca URL nem nome de arquivo).
pub async fn handle(
    ctx: &MessageContext,
    st: &crate::state::AppState,
    sent: &crate::wa::Sent,
    arg: &str,
) {
    let chat = ctx.info.source.chat.to_string();
    st.dbg("audio_comando", &format!("chat {chat}"));
    let fail = |e: AudioErr| {
        st.dbg("audio_recusa", &format!("{e:?}"));
        say(ctx, sent, e.reply())
    };
    let quoted = ctx
        .message
        .context_info()
        .and_then(|c| c.quoted_message.as_option())
        .map(|q| q.get_base_message())
        .and_then(|b| b.text_content().or_else(|| b.get_caption()));
    let media = media_of(&ctx.message);
    let src = match pick(
        arg,
        quoted,
        media.as_ref().map(|m| !matches!(m, Media::Bad)),
    ) {
        Ok(s) => s,
        Err(e) => return fail(e).await,
    };
    let max = st.store.dl_per_min().unwrap_or(2);
    match st.dl_limit.check(&chat, std::time::Instant::now(), max) {
        crate::stickers::limit::Verdict::Allow => {}
        crate::stickers::limit::Verdict::DenyFirst => {
            st.dbg("audio_recusa", "limite por minuto");
            return say(ctx, sent, "Calma, muitos downloads. Tente daqui a pouco.").await;
        }
        crate::stickers::limit::Verdict::DenySilent => return,
    }
    if matches!(src, Src::Link(..)) {
        if !ytdlp::ok() {
            ytdlp::probe().await;
        }
        if !ytdlp::ok() {
            return fail(AudioErr::Dl(DlError::Missing)).await;
        }
    }
    let Ok(_permit) = st.shared.heavy.try_acquire() else {
        return fail(AudioErr::Dl(DlError::Busy)).await;
    };
    let Ok(tmp) = tempfile::tempdir() else {
        return fail(AudioErr::Dl(DlError::Other)).await;
    };
    match ctx.react(crate::stickers::variante(REACOES)).await {
        Ok(r) => sent.add(r.message_id.as_str()),
        Err(e) => {
            st.dbg("audio_erro_reacao", &e.to_string());
            st.push_event("audio_erro_reacao", &chat);
        }
    }
    let out = tmp.path().join("out.mp3");
    let origem = match (src, media) {
        (Src::Link(plat, link), _) => {
            let base = st.store.dl_timeout_s().unwrap_or(120);
            let t = Duration::from_secs(if plat == Platform::YouTube {
                base * 5
            } else {
                base
            });
            let got = match ytdlp::fetch_audio(&link, plat, &cookies_dir(), tmp.path(), t).await {
                Ok(g) => g,
                Err(e) => {
                    st.dbg("audio_erro_ytdlp", &format!("{e:?} plataforma {plat:?}"));
                    return fail(AudioErr::Dl(e)).await;
                }
            };
            if let Err(e) = to_mp3(&got.path.to_string_lossy(), &out).await {
                return fail(e).await;
            }
            "link"
        }
        (Src::Media, Some(m)) => {
            if let Err(e) = from_chat(ctx, m, &out).await {
                return fail(e).await;
            }
            "chat"
        }
        (Src::Media, None) => return fail(AudioErr::Usage).await,
    };
    send(ctx, st, sent, &chat, &out, origem).await;
}

async fn send(
    ctx: &MessageContext,
    st: &crate::state::AppState,
    sent: &crate::wa::Sent,
    chat: &str,
    out: &Path,
    origem: &str,
) {
    use whatsapp_rust::download::MediaType;
    let Ok(bytes) = tokio::fs::read(out).await else {
        return say(ctx, sent, "Não consegui enviar").await;
    };
    let size = bytes.len() as u64;
    if size > MAX_IN {
        st.dbg("audio_recusa", "TooBig (saída)");
        return say(ctx, sent, DlError::TooBig.reply()).await;
    }
    let secs = duration(out).await;
    let doc = size > MAX_AUDIO;
    let kind = if doc {
        MediaType::Document
    } else {
        MediaType::Audio
    };
    let up = match ctx
        .client
        .upload(bytes, kind, whatsapp_rust::upload::UploadOptions::new())
        .await
    {
        Ok(u) => u,
        Err(e) => {
            st.dbg("audio_erro_upload", &e.to_string());
            st.push_event("audio_erro_upload", chat);
            return say(ctx, sent, "Não consegui enviar").await;
        }
    };
    let quote = Some(Box::new(ctx.build_quote_context()));
    let m = if doc {
        let mut o = whatsapp_rust::media::DocumentOptions::default();
        o.mimetype = Some("audio/mpeg".into());
        o.file_name = Some("audio.mp3".into());
        o.caption = Some("Passou do limite de áudio, vai como arquivo.".into());
        o.context_info = quote;
        whatsapp_rust::media::document_message(up, o)
    } else {
        let mut o = whatsapp_rust::media::AudioOptions::default();
        o.mimetype = Some("audio/mpeg".into());
        o.duration_seconds = secs;
        o.ptt = Some(false);
        o.context_info = quote;
        whatsapp_rust::media::audio_message(up, o)
    };
    match ctx.send_message(m).await {
        Ok(r) => {
            sent.add(r.message_id.as_str());
            st.push_event(if doc { "audio_documento" } else { "audio" }, chat);
            st.dbg(
                "audio_ok",
                &format!(
                    "origem {origem}; {size} bytes; {} s; documento={doc}",
                    secs.unwrap_or(0)
                ),
            );
        }
        Err(e) => {
            st.dbg("audio_erro_envio", &e.to_string());
            st.push_event("audio_erro_envio", chat);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parse_cmd_cases() {
        assert_eq!(parse_cmd("/audio"), Some(""));
        assert_eq!(parse_cmd("/AUDIO https://x.com/a"), Some("https://x.com/a"));
        assert_eq!(parse_cmd("  /audio   oi "), Some("oi"));
        assert_eq!(parse_cmd("/audios"), None);
        assert_eq!(parse_cmd("/mp3"), None);
        assert_eq!(parse_cmd("audio"), None);
    }

    #[test]
    fn pick_cases() {
        let yt = "https://www.youtube.com/watch?v=abc";
        let tt = "https://www.tiktok.com/@a/video/1";
        assert!(matches!(
            pick(yt, None, Some(true)),
            Ok(Src::Link(Platform::YouTube, _))
        ));
        // link do argumento vence o citado e a mídia
        assert!(matches!(
            pick(yt, Some(tt), Some(true)),
            Ok(Src::Link(Platform::YouTube, _))
        ));
        // link no texto citado
        assert!(matches!(
            pick("", Some(tt), None),
            Ok(Src::Link(Platform::TikTok, _))
        ));
        assert_eq!(pick("", None, Some(true)), Ok(Src::Media));
        assert_eq!(pick("", None, Some(false)), Err(AudioErr::Unsupported));
        assert_eq!(pick("", None, None), Err(AudioErr::Usage));
        assert_eq!(
            pick("https://evil.io/x", None, Some(true)),
            Err(AudioErr::Dl(DlError::BadHost))
        );
    }

    fn gera(dir: &Path, name: &str, args: &[&str]) -> std::path::PathBuf {
        let p = dir.join(name);
        let ok = std::process::Command::new("ffmpeg")
            .args(["-v", "error", "-y"])
            .args(args)
            .arg(&p)
            .status()
            .unwrap()
            .success();
        assert!(ok, "ffmpeg não gerou {name}");
        p
    }

    #[tokio::test]
    async fn converte_e_detecta_mudo() {
        let d = tempfile::tempdir().unwrap();
        let sine = ["-f", "lavfi", "-i", "sine=duration=2"];
        let m4a = gera(d.path(), "a.m4a", &sine);
        let mp4 = gera(
            d.path(),
            "v.mp4",
            &[
                "-f",
                "lavfi",
                "-i",
                "sine=duration=2",
                "-f",
                "lavfi",
                "-i",
                "color=c=red:d=2:s=64x64",
            ],
        );
        let mudo = gera(
            d.path(),
            "m.mp4",
            &["-f", "lavfi", "-i", "color=c=red:d=2:s=64x64"],
        );
        for (inp, nome) in [(&m4a, "1.mp3"), (&mp4, "2.mp3")] {
            let out = d.path().join(nome);
            to_mp3(&inp.to_string_lossy(), &out).await.unwrap();
            let s = duration(&out).await.unwrap();
            assert!((1..=3).contains(&s), "duração {s}");
        }
        let out = d.path().join("3.mp3");
        assert_eq!(
            to_mp3(&mudo.to_string_lossy(), &out).await,
            Err(AudioErr::NoAudio)
        );
    }
}
