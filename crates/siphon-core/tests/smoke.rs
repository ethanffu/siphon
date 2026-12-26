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

#[tokio::test]
#[ignore = "requires FFmpeg and ffprobe"]
async fn local_tracks_and_failures() {
    use TextKey as K;
    use engine::{Cancellation, LocalOperation};
    use std::{fs, os::unix::fs::PermissionsExt};
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path().join("测试 & 100% [!] '");
    fs::create_dir(&root).unwrap();
    let video = root.join("-中文 片段 [1] &.mkv");
    let audio = root.join("音轨 #2.m4a");
    let movie = root.join("双语.mkv");
    let run = |args: &[&str], output: &Path| {
        assert!(
            Command::new("ffmpeg")
                .current_dir(&root)
                .args(["-v", "error"])
                .args(args)
                .arg(output)
                .status()
                .unwrap()
                .success()
        )
    };
    run(
        &["-f", "lavfi", "-i", "color=size=96x96:d=1", "-c:v", "mpeg4"],
        &video,
    );
    run(&["-f", "lavfi", "-i", "sine=d=5", "-c:a", "aac"], &audio);
    run(
        &[
            "-f",
            "lavfi",
            "-i",
            "sine=d=1",
            "-f",
            "lavfi",
            "-i",
            "sine=d=3",
            "-map",
            "0:a",
            "-map",
            "1:a",
            "-metadata:s:a:1",
            "language=zho",
            "-c:a",
            "flac",
        ],
        &movie,
    );
    let ff = FfmpegProcessor::new("ffmpeg".into(), Some("ffprobe".into()));
    let old = fs::read(&video).unwrap();
    let target = root.join("合并 文件.mkv");
    for bad in [Path::new(""), &root.join("missing.wav"), &root] {
        assert!(matches!(
            ff.mux_streams(&video, bad, &target).await,
            Err(SiphonError::InvalidInput(K::NeedAudio))
        ));
    }
    assert!(matches!(
        ff.mux_streams(&audio, &movie, &target).await,
        Err(SiphonError::InvalidInput(K::NoVideo))
    ));
    assert!(matches!(
        ff.mux_streams(&video, &video, &target).await,
        Err(SiphonError::InvalidInput(K::Same))
    ));
    assert!(matches!(
        ff.extract_audio(&video, &root.join("missing.mp3"), AudioFormat::Mp3)
            .await,
        Err(SiphonError::InvalidInput(K::NoAudio))
    ));
    assert!(matches!(
        ff.mux_streams(&video, &movie, &target.with_extension("mp4"))
            .await,
        Err(SiphonError::InvalidInput(K::BadMp4))
    ));
    assert!(matches!(
        ff.mux_streams(&video, &audio, &video).await,
        Err(SiphonError::AlreadyExists)
    ));
    assert_eq!(fs::read(&video).unwrap(), old);
    assert!(!target.exists());
    let multi = ff.inspect(&movie).await.unwrap();
    assert_eq!(multi.audio[1].language, "zho");
    let extracted = root.join("选中.flac");
    ff.process(
        &movie,
        LocalOperation::ExtractTrack(AudioFormat::Flac, 1),
        &extracted,
        Box::new(|_| {}),
    )
    .await
    .unwrap();
    assert!((ff.inspect(&extracted).await.unwrap().duration.unwrap() - 3.).abs() < 0.05);
    assert!(
        ff.inspect(&video)
            .await
            .unwrap()
            .mismatch(&ff.inspect(&audio).await.unwrap())
    );
    for dest in [target.clone(), target.with_extension("mp4")] {
        ff.mux_streams(&video, &audio, &dest).await.unwrap();
        let info = ff.inspect(&dest).await.unwrap();
        assert_eq!(info.video.as_deref(), Some("mpeg4"));
        assert_eq!(info.audio[0].codec, "aac");
        assert!(matches!(
            ff.mux_streams(&video, &audio, &dest).await,
            Err(SiphonError::AlreadyExists)
        ));
    }
    let corrupt = root.join("private-marker.mkv");
    fs::write(&corrupt, b"broken").unwrap();
    let e = ff.inspect(&corrupt).await.unwrap_err();
    assert!(matches!(
        e,
        SiphonError::ProcessFailed {
            tool: "ffprobe",
            hint: K::BadMedia,
            ..
        }
    ));
    assert!(!format!("{e:?}").contains("private-marker"));
    let blocked = root.join("blocked");
    fs::create_dir(&blocked).unwrap();
    fs::set_permissions(&blocked, fs::Permissions::from_mode(0o500)).unwrap();
    if rustix::process::geteuid().as_raw() != 0 {
        assert!(
            matches!(ff.extract_audio(&audio,&blocked.join("out.mp3"),AudioFormat::Mp3).await,Err(SiphonError::Io{source,..}) if source.kind()==std::io::ErrorKind::PermissionDenied)
        );
    }
    let token = Cancellation::default();
    let dest = root.join("cancel.mp3");
    let processor = ff.with_cancellation(token.clone());
    assert!(matches!(
        processor
            .process(
                &audio,
                LocalOperation::Extract(AudioFormat::Mp3),
                &dest,
                Box::new(move |_| token.cancel())
            )
            .await,
        Err(SiphonError::Cancelled)
    ));
    assert!(!dest.exists());
    assert!(!fs::read_dir(root).unwrap().any(|e| {
        e.unwrap()
            .file_name()
            .to_string_lossy()
            .starts_with(".siphon-")
    }));
}
