//! Validated user defaults. No session data belongs on disk.
use crate::AppConfig;
use std::{
    env, fs, io,
    path::{Path, PathBuf},
};
pub const MAX_JOBS: usize = 8;

fn absolute(key: &str) -> Option<PathBuf> {
    env::var_os(key)
        .map(PathBuf::from)
        .filter(|p| p.is_absolute())
}
fn path() -> io::Result<PathBuf> {
    absolute("XDG_CONFIG_HOME")
        .or_else(|| absolute("HOME").map(|h| h.join(".config")))
        .map(|base| base.join("siphon/preferences.json"))
        .ok_or(io::ErrorKind::NotFound.into())
}
fn usable(dir: &Path) -> bool {
    dir.is_absolute()
        && dir
            .to_str()
            .is_some_and(|s| !s.contains(['\0', '\n', '\r']))
        && dir.is_dir()
        && tempfile::NamedTempFile::new_in(dir).is_ok()
}
fn fallback() -> PathBuf {
    let downloads = AppConfig::default().output_dir;
    let home = absolute("HOME");
    [
        Some(downloads),
        home.as_ref().map(|p| p.join("Downloads")),
        home,
    ]
    .into_iter()
    .flatten()
    .find(|d| usable(d))
    .unwrap_or_default()
}
pub fn load() -> AppConfig {
    read(path().ok().as_deref())
}
fn read(file: Option<&Path>) -> AppConfig {
    let mut settings: AppConfig = file
        .and_then(|p| fs::read(p).ok())
        .and_then(|b| serde_json::from_slice(&b).ok())
        .unwrap_or_default();
    if !(1..=MAX_JOBS).contains(&settings.max_concurrent_downloads) {
        settings.max_concurrent_downloads = AppConfig::default().max_concurrent_downloads
    }
    if !usable(&settings.output_dir) {
        settings.output_dir = fallback()
    }
    settings
}
pub fn save(settings: &AppConfig) -> io::Result<()> {
    write(&path()?, settings)
}
fn write(file: &Path, settings: &AppConfig) -> io::Result<()> {
    if !(1..=MAX_JOBS).contains(&settings.max_concurrent_downloads) || !usable(&settings.output_dir)
    {
        return Err(io::ErrorKind::InvalidInput.into());
    }
    let dir = file.parent().ok_or(io::ErrorKind::InvalidInput)?;
    fs::create_dir_all(dir)?;
    let tmp = tempfile::NamedTempFile::new_in(dir)?;
    serde_json::to_writer_pretty(tmp.as_file(), settings)?;
    tmp.as_file().sync_all()?;
    tmp.persist(file)?;
    Ok(())
}
#[cfg(test)]
mod tests {
    use super::*;
    use crate::{AudioFormat, DownloadMode, Locale};
    #[test]
    fn round_trip_excludes_secrets_and_rejects_invalid_replacement() {
        let dir = tempfile::tempdir().unwrap();
        let file = dir.path().join("config/preferences.json");
        let mut c = AppConfig {
            output_dir: dir.path().into(),
            default_mode: DownloadMode::AudioExtract,
            default_audio_format: AudioFormat::Opus,
            max_concurrent_downloads: 5,
            locale_override: Some(Locale::ZhCn),
            proxy_url: Some("private".into()),
            cookies_file: Some("private".into()),
            cookies_from_browser: Some("private".into()),
        };
        write(&file, &c).unwrap();
        let data = fs::read_to_string(&file).unwrap();
        assert!(!data.contains("private"));
        assert_eq!(
            serde_json::from_str::<serde_json::Value>(&data)
                .unwrap()
                .as_object()
                .unwrap()
                .len(),
            5
        );
        c.proxy_url = None;
        c.cookies_file = None;
        c.cookies_from_browser = None;
        assert_eq!(read(Some(&file)), c);
        c.max_concurrent_downloads = 0;
        assert!(write(&file, &c).is_err());
        assert_eq!(fs::read_to_string(file).unwrap(), data);
    }
    #[test]
    fn corrupt_and_unsafe_settings_fall_back() {
        let dir = tempfile::tempdir().unwrap();
        let file = dir.path().join("settings");
        for contents in [
            "{",
            r#"{"output_dir":"relative","default_mode":"Video","default_audio_format":"Mp3","max_concurrent_downloads":999,"proxy_url":"private","locale_override":"En"}"#,
        ] {
            fs::write(&file, contents).unwrap();
            let c = read(Some(&file));
            assert_eq!(c.max_concurrent_downloads, 3);
            assert!(c.proxy_url.is_none());
            assert!(c.output_dir.is_absolute() || c.output_dir.as_os_str().is_empty());
        }
    }
}
