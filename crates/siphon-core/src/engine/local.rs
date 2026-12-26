use super::{process::*, *};
use crate::TextKey;
use crate::{SiphonError, TaskStatus};
use tokio::process::Command;

/// The secondary input for muxing or the requested audio encoder for extraction.
pub enum LocalOperation<'a> {
    Extract(AudioFormat),
    Mux(&'a Path),
}

impl FfmpegProcessor {
    /// Process local media while reporting progress from FFmpeg.
    pub async fn process(
        &self,
        input: &Path,
        operation: LocalOperation<'_>,
        output: &Path,
        report: ProgressCallback,
    ) -> Result<PathBuf> {
        let ext = output
            .extension()
            .and_then(|v| v.to_str())
            .unwrap_or_default();
        let matches_operation = match operation {
            LocalOperation::Mux(_) => matches!(ext, "mp4" | "mkv" | "webm"),
            LocalOperation::Extract(format) => ext == format.extension(),
        };
        if !matches_operation {
            return Err(SiphonError::InvalidInput(TextKey::OutputExtension));
        }
        if output.try_exists()? {
            return Err(SiphonError::AlreadyExists);
        }
        let input = input.canonicalize()?;
        let mut duration = None;
        if let Some(probe) = &self.ffprobe_path {
            let mut cmd = Command::new(probe);
            cmd.args([
                "-v",
                "error",
                "-show_entries",
                "format=duration",
                "-of",
                "csv=p=0",
                "-protocol_whitelist",
                "file",
                "-i",
            ])
            .arg(&input);
            run("ffprobe", &mut cmd, &self.cancel, |s| {
                duration = s.parse::<f64>().ok().filter(|n| *n > 0.)
            })
            .await?;
        }
        let tmp = stage(std::path::absolute(output)?.parent().unwrap())?;
        let file = tmp.path().join(format!("media.{ext}"));
        let mut cmd = Command::new(&self.ffmpeg_path);
        cmd.args([
            "-nostdin",
            "-n",
            "-v",
            "error",
            "-progress",
            "pipe:1",
            "-protocol_whitelist",
            "file",
            "-i",
        ])
        .arg(input);
        match operation {
            LocalOperation::Mux(path) => {
                cmd.args(["-protocol_whitelist", "file", "-i"])
                    .arg(path.canonicalize()?)
                    .args(["-map", "0:v:0", "-map", "1:a:0", "-c", "copy"]);
            }
            LocalOperation::Extract(format) => {
                cmd.args(["-map", "0:a:0", "-vn", "-c:a", format.ffmpeg_codec()]);
            }
        }
        cmd.arg(&file);
        run("ffmpeg", &mut cmd, &self.cancel, |s| {
            if let Some(us) = s
                .strip_prefix("out_time_us=")
                .and_then(|s| s.parse::<f64>().ok())
            {
                report(DownloadProgress {
                    status: TaskStatus::PostProcessing,
                    fraction: duration.map(|d| (us / 1e6 / d).clamp(0., 1.)),
                    ..Default::default()
                });
            }
        })
        .await?;
        publish(&file, output.into(), &self.cancel)
    }
}
impl MediaProcessor for FfmpegProcessor {
    fn name(&self) -> &'static str {
        "ffmpeg"
    }
    fn extract_audio<'a>(
        &'a self,
        input: &'a Path,
        output: &'a Path,
        format: AudioFormat,
    ) -> BoxFuture<'a, Result<PathBuf>> {
        Box::pin(self.process(
            input,
            LocalOperation::Extract(format),
            output,
            Box::new(|_| {}),
        ))
    }
    fn mux_streams<'a>(
        &'a self,
        video: &'a Path,
        audio: &'a Path,
        output: &'a Path,
    ) -> BoxFuture<'a, Result<PathBuf>> {
        Box::pin(self.process(video, LocalOperation::Mux(audio), output, Box::new(|_| {})))
    }
}
