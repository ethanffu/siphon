//! Shared metadata formatting so Download preview, Tools summary and Queue use identical tokens.
use siphon_core::{TextKey as K, Translator, engine::Track};

/// Single-space separator between metadata tokens in every interface.
pub const SEPARATOR: &str = " · ";

/// Joins metadata tokens with the shared single-space separator.
pub fn join(parts: impl IntoIterator<Item = String>) -> String {
    parts.into_iter().collect::<Vec<_>>().join(SEPARATOR)
}

/// Normalizes a codec identifier reported by yt-dlp or ffprobe for display.
pub fn codec_label(raw: &str) -> String {
    let base = raw.split('.').next().unwrap_or(raw).to_ascii_lowercase();
    match base.as_str() {
        "avc1" | "avc3" | "h264" => "H.264".into(),
        "hev1" | "hvc1" | "hevc" => "HEVC".into(),
        "av01" => "AV1".into(),
        "vp9" | "vp09" => "VP9".into(),
        "opus" => "Opus".into(),
        "aac" | "mp4a" => "AAC".into(),
        "flac" => "FLAC".into(),
        "mp3" => "MP3".into(),
        "vorbis" => "Vorbis".into(),
        "alac" => "ALAC".into(),
        "wav" => "WAV".into(),
        "ac3" => "AC-3".into(),
        "eac3" => "E-AC-3".into(),
        "dts" => "DTS".into(),
        _ => base.to_uppercase(),
    }
}

/// Normalizes a container/extension for display.
pub fn container_label(ext: &str) -> String {
    match ext.to_ascii_lowercase().as_str() {
        "mkv" => "MKV".into(),
        "mp4" => "MP4".into(),
        "webm" => "WebM".into(),
        "mov" => "MOV".into(),
        "m4a" => "M4A".into(),
        "mp3" => "MP3".into(),
        "flac" => "FLAC".into(),
        "opus" => "Opus".into(),
        "ogg" => "OGG".into(),
        "wav" => "WAV".into(),
        other => other.to_uppercase(),
    }
}

/// Display container for an audio stream, preferring its codec's natural container.
pub fn audio_container_label(acodec: &str, ext: &str) -> String {
    match acodec
        .split('.')
        .next()
        .unwrap_or("")
        .to_ascii_lowercase()
        .as_str()
    {
        "opus" => "Opus".into(),
        "aac" | "mp4a" | "alac" => "M4A".into(),
        "vorbis" => "OGG".into(),
        "mp3" => "MP3".into(),
        "flac" => "FLAC".into(),
        "wav" => "WAV".into(),
        _ => container_label(ext),
    }
}

/// Localized frame-rate token, e.g. `60 fps` or `60 帧/秒`.
pub fn fps(fps: f32, tr: Translator) -> String {
    format!("{} {}", (fps * 100.).round() / 100., tr.get(K::Fps))
}

/// Localized channel layout token: Mono, Stereo or `N channels`.
pub fn channels(channels: u64, tr: Translator) -> String {
    match channels {
        0 => "—".into(),
        1 => tr.get(K::Mono).into(),
        2 => tr.get(K::Stereo).into(),
        n => format!("{n} {}", tr.get(K::Channels)),
    }
}

/// Row text for one audio track in the multi-track selector.
pub fn track(index: usize, track: &Track, tr: Translator) -> String {
    let mut parts = vec![(index + 1).to_string(), codec_label(&track.codec)];
    if !track.language.is_empty() && track.language != "und" {
        parts.push(track.language.to_uppercase());
    }
    parts.push(channels(track.channels, tr));
    join(parts)
}

#[cfg(test)]
mod tests {
    use super::*;
    use siphon_core::Locale;

    #[test]
    fn labels_share_casing_across_interfaces() {
        for (raw, expected) in [
            ("mkv", "MKV"),
            ("mp4", "MP4"),
            ("webm", "WebM"),
            ("m4a", "M4A"),
            ("mp3", "MP3"),
            ("flac", "FLAC"),
            ("opus", "Opus"),
            ("ogg", "OGG"),
            ("wav", "WAV"),
        ] {
            assert_eq!(container_label(raw), expected);
        }
        for (raw, expected) in [
            ("avc1.64001E", "H.264"),
            ("av01.0.08M", "AV1"),
            ("vp9", "VP9"),
            ("hev1", "HEVC"),
            ("opus", "Opus"),
            ("mp4a.40.2", "AAC"),
            ("flac", "FLAC"),
            ("mp3", "MP3"),
            ("pcm_s16le", "PCM_S16LE"),
        ] {
            assert_eq!(codec_label(raw), expected);
        }
        assert_eq!(audio_container_label("opus", "webm"), "Opus");
        assert_eq!(audio_container_label("mp4a.40.2", "mp4"), "M4A");
        assert_eq!(audio_container_label("vorbis", "webm"), "OGG");
        assert_eq!(audio_container_label("unknown", "webm"), "WebM");
    }

    #[test]
    fn localized_tokens_use_the_shared_separator() {
        let en = Translator::new(Locale::En);
        let zh = Translator::new(Locale::ZhCn);
        assert_eq!(fps(60., en), "60 fps");
        assert_eq!(fps(29.97, zh), "29.97 帧/秒");
        assert_eq!(channels(0, en), "—");
        assert_eq!(channels(1, en), "Mono");
        assert_eq!(channels(2, zh), "立体声");
        assert_eq!(channels(6, en), "6 channels");
        assert_eq!(channels(6, zh), "6 声道");
        assert_eq!(SEPARATOR, " · ");
        assert_eq!(join(["MKV".into(), "0:45".into()]), "MKV · 0:45");
        assert!(!join(["MKV".into(), "0:45".into()]).contains("  ·  "));
        let sample = Track {
            codec: "aac".into(),
            language: "zho".into(),
            channels: 2,
        };
        assert_eq!(track(0, &sample, en), "1 · AAC · ZHO · Stereo");
        assert_eq!(track(0, &sample, zh), "1 · AAC · ZHO · 立体声");
    }
}
