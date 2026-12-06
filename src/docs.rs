//! Classificação de documentos (mime + extensão) em tipo de mídia.

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum DocKind {
    Gif,
    Image,
    Video,
    Audio,
}

/// Mime específico manda; só mime vazio/`octet-stream` cai para a extensão.
// shortcut: image/* e video/* genéricos aceitos sem lista fechada; ffmpeg decide se decodifica.
pub fn classify_doc(mime: &str, file_name: &str) -> Option<DocKind> {
    let mime = mime.split(';').next().unwrap_or("").trim().to_lowercase();
    if mime.is_empty() || mime == "application/octet-stream" {
        let ext = file_name.rsplit_once('.')?.1.to_lowercase();
        return match ext.as_str() {
            "gif" => Some(DocKind::Gif),
            "jpg" | "jpeg" | "jfif" | "png" | "webp" => Some(DocKind::Image),
            "mp4" | "mov" | "webm" | "mkv" => Some(DocKind::Video),
            "mp3" | "m4a" | "aac" | "ogg" | "opus" | "wav" | "flac" => Some(DocKind::Audio),
            _ => None,
        };
    }
    if mime == "image/gif" {
        Some(DocKind::Gif)
    } else if mime.starts_with("image/") {
        Some(DocKind::Image)
    } else if mime.starts_with("video/") {
        Some(DocKind::Video)
    } else if mime.starts_with("audio/") {
        Some(DocKind::Audio)
    } else {
        None
    }
}

/// WebP animado: contêiner RIFF/WEBP com chunk VP8X e o bit de animação (0x02) ligado.
pub fn is_animated_webp(b: &[u8]) -> bool {
    b.len() > 20 && &b[..4] == b"RIFF" && &b[8..16] == b"WEBPVP8X" && b[20] & 0x02 != 0
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn por_extensao_com_octet_stream() {
        let o = "application/octet-stream";
        assert_eq!(classify_doc(o, "a.gif"), Some(DocKind::Gif));
        for e in ["jpg", "jfif", "png", "webp"] {
            assert_eq!(classify_doc(o, &format!("a.{e}")), Some(DocKind::Image));
        }
        for e in ["mp4", "mov", "webm", "mkv"] {
            assert_eq!(classify_doc(o, &format!("a.{e}")), Some(DocKind::Video));
        }
        assert_eq!(classify_doc(o, "x.JFIF"), Some(DocKind::Image));
    }

    #[test]
    fn webp_animado() {
        let mut b = b"RIFF\0\0\0\0WEBPVP8X\x0a\0\0\0\x02".to_vec();
        assert!(is_animated_webp(&b));
        b[20] = 0x10; // VP8X sem animação (só alfa/ICC)
        assert!(!is_animated_webp(&b));
        assert!(!is_animated_webp(b"RIFF\0\0\0\0WEBPVP8 abcdefgh"));
        assert!(!is_animated_webp(b""));
    }

    #[test]
    fn mime_manda() {
        assert_eq!(classify_doc("", "x.mp4"), Some(DocKind::Video));
        assert_eq!(classify_doc("application/pdf", "a.mp4"), None);
        assert_eq!(classify_doc("image/jpeg", "x.exe"), Some(DocKind::Image));
        assert_eq!(classify_doc("audio/mpeg", "x"), Some(DocKind::Audio));
        assert_eq!(classify_doc("image/gif;x=y", "x"), Some(DocKind::Gif));
    }
}
