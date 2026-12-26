use crate::TextKey;
use crate::{Result, SiphonError};
use rustix::process::{Pid, Signal, kill_process_group};
use std::{
    path::{Path, PathBuf},
    process::Stdio,
};
use tokio::{
    io::{AsyncBufReadExt, BufReader},
    process::{Child, Command},
    sync::watch,
};

/// One-shot cancellation shared between a worker and its controller.
#[derive(Clone, Debug, Default)]
pub struct Cancellation(watch::Sender<bool>);
impl Cancellation {
    pub fn cancel(&self) {
        self.0.send_replace(true);
    }
    pub fn check(&self) -> Result<()> {
        if *self.0.borrow() {
            Err(SiphonError::Cancelled)
        } else {
            Ok(())
        }
    }
}

// yt-dlp can start its own ffmpeg. Keep the whole group tied to the future.
struct Group(Child);
impl Group {
    fn stop(&self) {
        if let Some(pid) = self.0.id().and_then(|id| Pid::from_raw(id as i32)) {
            let _ = kill_process_group(pid, Signal::KILL);
        }
    }
}
impl Drop for Group {
    fn drop(&mut self) {
        self.stop();
    }
}

pub(super) async fn run(
    tool: &'static str,
    cmd: &mut Command,
    cancel: &Cancellation,
    mut line: impl FnMut(&str),
) -> Result<()> {
    let mut rx = cancel.0.subscribe();
    cancel.check()?;
    let mut group = Group(
        cmd.stdin(Stdio::null())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped())
            .process_group(0)
            .kill_on_drop(true)
            .spawn()
            .map_err(|e| {
                if e.kind() == std::io::ErrorKind::NotFound {
                    SiphonError::MissingDependency { tool }
                } else {
                    e.into()
                }
            })?,
    );
    let mut out = BufReader::new(group.0.stdout.take().unwrap()).lines();
    let mut err = BufReader::new(group.0.stderr.take().unwrap()).lines();
    // Drain both pipes concurrently. Never forward stderr, which may contain signed URLs.
    let read_out = async {
        while let Some(s) = out.next_line().await? {
            line(&s);
        }
        Ok::<_, std::io::Error>(())
    };
    let read_err = async {
        let mut hint = match tool {
            "ffprobe" => TextKey::BadMedia,
            "ffmpeg" => TextKey::BadCodec,
            _ => TextKey::CheckInput,
        };
        while let Some(s) = err.next_line().await? {
            let s = s.to_ascii_lowercase();
            if s.contains("no space left") {
                hint = TextKey::Full;
            } else if s.contains("permission denied") {
                hint = TextKey::Denied;
            } else if s.contains("invalid data found") {
                hint = TextKey::BadMedia;
            } else if s.contains("matches no streams") {
                hint = TextKey::MissingTrack;
            } else if tool == "ffmpeg" || tool == "ffprobe" {
                continue;
            } else if s.contains("cookie") || s.contains("sign in") || s.contains("403") {
                hint = TextKey::AccessDenied;
            } else if s.contains("format is not available") {
                hint = TextKey::Unavailable;
            } else if s.contains("proxy") || s.contains("timed out") {
                hint = TextKey::Network;
            }
        }
        Ok::<_, std::io::Error>(hint)
    };
    let finish = async {
        let (_, hint) = tokio::try_join!(read_out, read_err)?;
        let status = group.0.wait().await?;
        if status.success() {
            Ok(())
        } else {
            Err(SiphonError::ProcessFailed {
                tool,
                code: status.code(),
                hint,
            })
        }
    };
    let result = tokio::select! {
        biased;
        _ = rx.changed() => Err(SiphonError::Cancelled),
        result = finish => result,
    };
    if group.0.id().is_some() {
        group.stop();
        group.0.wait().await?;
    }
    result
}

pub(super) fn stage(dir: &Path) -> Result<tempfile::TempDir> {
    if dir.as_os_str().is_empty() {
        return Err(SiphonError::InvalidInput(TextKey::FolderRequired));
    }
    std::fs::create_dir_all(dir)?;
    Ok(tempfile::Builder::new()
        .prefix(".siphon-")
        .permissions(std::os::unix::fs::PermissionsExt::from_mode(0o700))
        .tempdir_in(dir.canonicalize()?)?)
}

pub(super) fn publish(file: &Path, target: PathBuf, cancel: &Cancellation) -> Result<PathBuf> {
    let meta = file.symlink_metadata()?;
    if !meta.is_file() || meta.len() == 0 {
        return Err(SiphonError::InvalidInput(TextKey::NoMedia));
    }
    cancel.check()?;
    // Atomic no-replace works even on filesystems without hard links. Fall back on older kernels.
    if let Err(e) = rustix::fs::renameat_with(
        rustix::fs::CWD,
        file,
        rustix::fs::CWD,
        &target,
        rustix::fs::RenameFlags::NOREPLACE,
    ) {
        if e == rustix::io::Errno::EXIST {
            return Err(SiphonError::AlreadyExists);
        }
        std::fs::hard_link(file, &target)?;
    }
    Ok(target)
}

#[cfg(test)]
mod tests {
    use super::*;
    use tokio::time::{Duration, sleep, timeout};

    #[tokio::test]
    async fn cancellation_stops_the_group_and_reaps_parent() {
        let token = Cancellation::default();
        let mut cmd = Command::new("/bin/sh");
        cmd.args(["-c", "sleep 10 & echo $$ $!; wait"]);
        let mut ids = vec![];
        let task = run("fixture", &mut cmd, &token, |line| {
            ids = line
                .split_whitespace()
                .map(|v| v.parse::<u32>().unwrap())
                .collect();
            token.cancel();
        });
        assert!(matches!(
            timeout(Duration::from_secs(3), task).await.unwrap(),
            Err(SiphonError::Cancelled)
        ));
        assert_eq!(ids.len(), 2);
        assert!(!Path::new(&format!("/proc/{}", ids[0])).exists());
        // A killed grandchild may briefly await adoption/reaping by init.
        timeout(Duration::from_secs(2), async {
            while let Ok(stat) = std::fs::read_to_string(format!("/proc/{}/stat", ids[1])) {
                if stat.contains(") Z ") {
                    break;
                }
                sleep(Duration::from_millis(10)).await;
            }
        })
        .await
        .unwrap();
    }

    #[tokio::test]
    async fn errors_do_not_leak_stderr() {
        let mut cmd = Command::new("/bin/sh");
        cmd.args(["-c", "echo 'ERROR: 403 private-marker' >&2; exit 7"]);
        let err = run("fixture", &mut cmd, &Cancellation::default(), |_| {})
            .await
            .unwrap_err();
        assert!(matches!(
            err,
            SiphonError::ProcessFailed { code: Some(7), .. }
        ));
        assert!(err.to_string().contains("Access denied"));
        assert!(!format!("{err:?}").contains("private-marker"));
    }

    #[test]
    fn cannot_replace_an_existing_destination() {
        let dir = tempfile::tempdir().unwrap();
        let target = dir.path().join("existing");
        let file = dir.path().join("candidate");
        std::fs::write(&target, b"old").unwrap();
        std::fs::write(&file, b"new").unwrap();
        assert!(matches!(
            publish(&file, target.clone(), &Cancellation::default()),
            Err(SiphonError::AlreadyExists)
        ));
        assert_eq!(std::fs::read(target).unwrap(), b"old");
    }
}
