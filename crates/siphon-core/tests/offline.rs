//! Fixture executables exercise the public API without media tools or a network.
use siphon_core::*;
use std::{
    fs,
    os::unix::fs::PermissionsExt,
    path::{Path, PathBuf},
};

fn script(dir: &Path, body: &str) -> PathBuf {
    let path = dir.join("fixture tool");
    fs::write(&path, format!("#!/bin/sh\nset -eu\n{body}\n")).unwrap();
    fs::set_permissions(&path, fs::Permissions::from_mode(0o700)).unwrap();
    path
}

#[tokio::test]
async fn selected_streams_and_private_cookies() {
    let tmp = tempfile::tempdir().unwrap();
    let jar = tmp.path().join("original cookies.txt");
    fs::write(&jar, "# Netscape HTTP Cookie File\n").unwrap();
    let fixture = script(
        tmp.path(),
        r#"
test -f cookies.txt
echo changed >cookies.txt
while [ "$1" != "-f" ]; do shift; done
test "$2" = '30080-1[vcodec!=none][acodec=none]+ba/30080-1[vcodec!=none][acodec!=none]'
shift 2
test "$1" = '--merge-output-format'
test "$2" = 'mkv'
test "$3" = '--'
test "$4" = 'https://example.invalid/watch?v=sample&list=one'
echo 'bytes 500 1000 50 10'
echo 'processing'
echo content >'sample file.mkv'
printf 'result "%s/sample file.mkv"\n' "$PWD"
"#,
    );
    let engine = YtDlpEngine::new(fixture, Some("/fake/ffmpeg".into()));
    let mut req = DownloadRequest {
        url: "https://example.invalid/watch?v=sample&list=one".into(),
        mode: DownloadMode::Video,
        format_selector: Some("30080-1".into()),
        audio_format: AudioFormat::Mp3,
        output_dir: tmp.path().join("output"),
        proxy_url: None,
        cookies_from_browser: None,
        cookies_file: Some(jar.clone()),
    };
    let (tx, rx) = std::sync::mpsc::channel();
    let saved = engine
        .download(&req, Box::new(move |p| tx.send(p.status).unwrap()))
        .await
        .unwrap();
    assert_eq!(
        rx.into_iter().collect::<Vec<_>>(),
        [
            TaskStatus::Downloading,
            TaskStatus::PostProcessing,
            TaskStatus::Completed
        ]
    );
    assert_eq!(fs::read_to_string(saved).unwrap(), "content\n");
    assert_eq!(
        fs::read_to_string(jar).unwrap(),
        "# Netscape HTTP Cookie File\n"
    );
    req.format_selector = Some("137,18".into());
    assert!(matches!(
        engine.download(&req, Box::new(|_| {})).await,
        Err(SiphonError::InvalidInput(_))
    ));
    assert_eq!(fs::read_dir(req.output_dir).unwrap().count(), 1);
}

#[tokio::test]
async fn local_encoders_use_staged_files() {
    let tmp = tempfile::tempdir().unwrap();
    let source = tmp.path().join("-input file.mp4");
    fs::write(&source, "example").unwrap();
    let fixture = script(
        tmp.path(),
        r#"
if [ "$3" = "-show_entries" ]; then echo '{"streams":[{"codec_type":"audio","codec_name":"aac"}]}'; exit 0; fi
while [ "$1" != "-c:a" ]; do shift; done
echo "$2" >"$5"
echo out_time_us=100000
"#,
    );
    let processor = FfmpegProcessor::new(fixture.clone(), Some(fixture));
    for format in [
        AudioFormat::Mp3,
        AudioFormat::Flac,
        AudioFormat::M4a,
        AudioFormat::Opus,
    ] {
        let target = source.with_extension(format.extension());
        processor
            .extract_audio(&source, &target, format)
            .await
            .unwrap();
        assert_eq!(
            fs::read_to_string(&target).unwrap().trim(),
            format.ffmpeg_codec()
        );
        assert!(matches!(
            processor.extract_audio(&source, &target, format).await,
            Err(SiphonError::AlreadyExists)
        ));
    }
}
