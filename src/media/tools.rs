//! Resolve explicitly configured, installed, or verified per-user FFmpeg tools.
use std::env;
use std::fs::{self, File};
use std::io::{self, Read};
use std::path::{Path, PathBuf};
use std::time::Duration;

use sha2::{Digest, Sha256};
use tempfile::NamedTempFile;

use crate::error::ReelError;

const RELEASE: &str = "b6.1.1";
const CHECKSUMS: &str = include_str!("b6.1.1.sha256");
const MAX_BYTES: u64 = 256 * 1024 * 1024;

pub fn resolve_tool_path(explicit: Option<&Path>, name: &str) -> Result<PathBuf, ReelError> {
    if let Some(path) = explicit {
        return Ok(path.to_owned());
    }
    let filename = format!("{name}{}", env::consts::EXE_SUFFIX);
    if let Some(path) = env::var_os("PATH").and_then(|paths| {
        env::split_paths(&paths)
            .map(|dir| dir.join(&filename))
            .find(|path| executable(path))
    }) {
        return Ok(path);
    }

    let platform = match (env::consts::OS, env::consts::ARCH) {
        ("macos", "aarch64") => "darwin-arm64",
        ("macos", "x86_64") => "darwin-x64",
        ("linux", "aarch64") => "linux-arm64",
        ("linux", "x86_64") => "linux-x64",
        ("windows", "x86_64") => "win32-x64",
        _ => {
            return Err(ReelError::Environment(format!(
                "no automatic download for this platform; install {name} or pass --{name} PATH"
            )));
        }
    };
    let asset = format!("{name}-{platform}");
    let digest = CHECKSUMS
        .lines()
        .find_map(|line| {
            let (hash, file) = line.split_once("  ")?;
            (file == asset).then_some(hash)
        })
        .ok_or_else(|| ReelError::Environment(format!("missing checksum for {asset}")))?;
    let cache = env::var_os("REEL_CACHE_DIR")
        .filter(|path| !path.is_empty())
        .map(PathBuf::from)
        .or_else(|| dirs::cache_dir().map(|dir| dir.join("reel")))
        .ok_or_else(|| {
            ReelError::Environment("set REEL_CACHE_DIR or install FFmpeg on PATH".into())
        })?;
    let path = cache.join(RELEASE).join(platform).join(filename);
    ensure_cached(&path, digest, || {
        if env::var_os("REEL_OFFLINE").is_some() {
            return Err(io::Error::other("download disabled by REEL_OFFLINE"));
        }
        let url = format!(
            "https://github.com/eugeneware/ffmpeg-static/releases/download/{RELEASE}/{asset}"
        );
        eprintln!(
            "Downloading {asset} ({RELEASE}) from GitHub to {}",
            path.display()
        );
        let response = ureq::get(&url)
            .config()
            .https_only(true)
            .timeout_connect(Some(Duration::from_secs(30)))
            .timeout_global(Some(Duration::from_secs(600)))
            .build()
            .call()
            .map_err(io::Error::other)?;
        Ok(response.into_body().into_reader())
    })
    .map_err(|err| {
        ReelError::Environment(format!(
            "could not prepare {name}: {err}. Install it on PATH or pass --{name} PATH"
        ))
    })?;
    Ok(path)
}

fn executable(path: &Path) -> bool {
    let Ok(meta) = path.metadata() else {
        return false;
    };
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        if meta.permissions().mode() & 0o111 == 0 {
            return false;
        }
    }
    meta.is_file()
}

fn matches_digest(path: &Path, expected: &str) -> io::Result<bool> {
    let mut hash = Sha256::new();
    io::copy(&mut File::open(path)?.take(MAX_BYTES + 1), &mut hash)?;
    Ok(format!("{:x}", hash.finalize()) == expected)
}

fn ensure_cached<R: Read>(
    path: &Path,
    expected: &str,
    fetch: impl FnOnce() -> io::Result<R>,
) -> io::Result<()> {
    let dir = path
        .parent()
        .ok_or_else(|| io::Error::other("invalid cache path"))?;
    fs::create_dir_all(dir)?;
    // A second reel process waits for the download, then verifies the same file.
    let lock = File::options()
        .create(true)
        .write(true)
        .truncate(false)
        .open(path.with_extension("lock"))?;
    lock.lock()?;
    if executable(path) && matches_digest(path, expected)? {
        return Ok(());
    }
    let mut input = fetch()?.take(MAX_BYTES + 1);
    let mut temp = NamedTempFile::new_in(dir)?;
    if io::copy(&mut input, &mut temp)? > MAX_BYTES || !matches_digest(temp.path(), expected)? {
        return Err(io::Error::other("download failed SHA-256 verification"));
    }
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        temp.as_file()
            .set_permissions(fs::Permissions::from_mode(0o700))?;
    }
    temp.persist(path)?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn verifies_before_install_and_reuses_only_intact_files() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("ffmpeg");
        let bytes = b"test tool".as_slice();
        let hash = format!("{:x}", Sha256::digest(bytes));

        let err = ensure_cached(&path, &hash, || Ok(&b"bad"[..])).unwrap_err();
        assert!(err.to_string().contains("SHA-256"));
        assert!(!path.exists());

        ensure_cached(&path, &hash, || Ok(bytes)).unwrap();
        assert!(executable(&path));
        ensure_cached(&path, &hash, || -> io::Result<&[u8]> {
            panic!("cache hit must not download")
        })
        .unwrap();

        fs::write(&path, "corrupted").unwrap();
        ensure_cached(&path, &hash, || Ok(bytes)).unwrap();
        assert_eq!(fs::read(path).unwrap(), bytes);
    }

    #[test]
    fn explicit_path_wins_even_if_missing() {
        let custom = Path::new("missing/custom-ffprobe");
        assert_eq!(resolve_tool_path(Some(custom), "ffprobe").unwrap(), custom);
    }
}
