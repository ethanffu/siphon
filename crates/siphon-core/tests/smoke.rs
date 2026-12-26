//! Opt in with cargo test -p siphon-core --test smoke -- --ignored
use siphon_core::*;
use std::{
    io::{BufRead, BufReader},
    path::Path,
    process::{Command, Stdio},
    sync::{
        Arc,
        atomic::{AtomicBool, Ordering},
    },
};

struct Server(std::process::Child);
impl Drop for Server {
    fn drop(&mut self) {
        let _ = self.0.kill();
        let _ = self.0.wait();
    }
}

#[tokio::test]
#[ignore = "requires python3, yt-dlp, ffmpeg and ffprobe"]
async fn real_tools() {
    let tmp = tempfile::tempdir().unwrap();
    let dir = tmp.path();
    let tools = deps::locate_all();
    let ff = tools.ffmpeg.unwrap().path;
    let probe = tools.ffprobe.unwrap().path;
    let local = FfmpegProcessor::new(ff.clone(), Some(probe.clone()));
    let remote = YtDlpEngine::new(tools.yt_dlp.unwrap().path, Some(ff.clone()));
    let source = dir.join("sample.mp4");
    assert!(
        Command::new(&ff)
            .args([
                "-v",
                "error",
                "-f",
                "lavfi",
                "-i",
                "color=size=160x120:duration=1",
                "-f",
                "lavfi",
                "-i",
                "sine=duration=1",
                "-c:v",
                "mpeg4",
                "-c:a",
                "aac"
            ])
            .arg(&source)
            .status()
            .unwrap()
            .success()
    );
    assert!(
        Command::new(&ff)
            .current_dir(dir)
            .args([
                "-v",
                "error",
                "-i",
                "sample.mp4",
                "-c",
                "copy",
                "-f",
                "dash",
                "split.mpd"
            ])
            .status()
            .unwrap()
            .success()
    );
    let mut server = Server(
        Command::new("python3")
            .current_dir(dir)
            .args([
                "-uc",
                r#"
from http.server import ThreadingHTTPServer, SimpleHTTPRequestHandler
server = ThreadingHTTPServer(('127.0.0.1',0), SimpleHTTPRequestHandler)
print(server.server_port)
server.serve_forever()
"#,
            ])
            .stdout(Stdio::piped())
            .spawn()
            .unwrap(),
    );
    let port = BufReader::new(server.0.stdout.take().unwrap())
        .lines()
        .next()
        .unwrap()
        .unwrap();
    let url = format!("http://127.0.0.1:{port}/sample.mp4");
    let item = remote.probe(&url, &AppConfig::default()).await.unwrap();
    assert_eq!(item.title, "sample");
    let mut req = DownloadRequest {
        url,
        mode: DownloadMode::Video,
        format_selector: None,
        audio_format: AudioFormat::Mp3,
        output_dir: dir.join("saved media"),
        proxy_url: None,
        cookies_from_browser: None,
        cookies_file: None,
    };
    let tracks = |path: &Path| {
        let out = Command::new(&probe)
            .args([
                "-v",
                "error",
                "-show_entries",
                "stream=codec_type",
                "-of",
                "csv=p=0",
            ])
            .arg(path)
            .output()
            .unwrap();
        assert!(out.status.success());
        String::from_utf8(out.stdout).unwrap()
    };
    let seen = Arc::new(AtomicBool::new(false));
    let flag = seen.clone();
    let movie = remote
        .download(
            &req,
            Box::new(move |p| {
                if p.downloaded_bytes > 0 {
                    flag.store(true, Ordering::Relaxed)
                }
            }),
        )
        .await
        .unwrap();
    assert!(seen.load(Ordering::Relaxed));
    assert_eq!(tracks(&movie), "video\naudio\n");
    assert!(matches!(
        remote.download(&req, Box::new(|_| {})).await,
        Err(SiphonError::AlreadyExists)
    ));
    let mut dash = req.clone();
    dash.url = format!("http://127.0.0.1:{port}/split.mpd");
    let split = remote
        .probe(&dash.url, &AppConfig::default())
        .await
        .unwrap();
    dash.format_selector = Some(
        split
            .formats
            .iter()
            .find(|f| f.is_video_only())
            .unwrap()
            .format_id
            .clone(),
    );
    let merged = remote.download(&dash, Box::new(|_| {})).await.unwrap();
    assert_eq!(tracks(&merged), "video\naudio\n");
    req.mode = DownloadMode::AudioExtract;
    for f in [
        AudioFormat::Mp3,
        AudioFormat::Flac,
        AudioFormat::M4a,
        AudioFormat::Opus,
    ] {
        req.audio_format = f;
        let downloaded = remote.download(&req, Box::new(|_| {})).await.unwrap();
        assert_eq!(downloaded.extension().unwrap(), f.extension());
        assert_eq!(tracks(&downloaded), "audio\n");
        let audio = dir.join(format!("local.{}", f.extension()));
        local.extract_audio(&movie, &audio, f).await.unwrap();
        assert_eq!(tracks(&audio), "audio\n");
    }
    let muxed = local
        .mux_streams(&movie, &dir.join("local.m4a"), &dir.join("mux.mkv"))
        .await
        .unwrap();
    assert_eq!(tracks(&muxed), "video\naudio\n");
}
