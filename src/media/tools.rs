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
#[cfg(not(target_os = "linux"))]
const PLAYER_RELEASE: &str = "9.1";
#[cfg(target_os = "linux")]
const PLAYER_RELEASE: &str = "autobuild-2026-11-30-12-45";
const PLAYER_CHECKSUMS: &str = include_str!("ffplay.sha256");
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

    let (tools_platform, player_platform) = match (env::consts::OS, env::consts::ARCH) {
        ("macos", "aarch64") => ("darwin-arm64", "osx-arm64"),
        ("macos", "x86_64") => ("darwin-x64", "osx-x64"),
        ("linux", "aarch64") => ("linux-arm64", "linux-arm64"),
        ("linux", "x86_64") => ("linux-x64", "linux-x64"),
        ("windows", "x86_64") => ("win32-x64", "windows-x64"),
        _ => {
            return Err(ReelError::Environment(format!(
                "no automatic download for this platform; install {name} or pass --{name} PATH"
            )));
        }
    };
    let (release, platform, checksums) = if name == "ffplay" {
        (PLAYER_RELEASE, player_platform, PLAYER_CHECKSUMS)
    } else {
        (RELEASE, tools_platform, CHECKSUMS)
    };
    let asset = format!("{name}-{platform}");
    let digest =
        checksum(checksums, &asset).map_err(|err| ReelError::Environment(err.to_string()))?;
    let cache = env::var_os("REEL_CACHE_DIR")
        .filter(|path| !path.is_empty())
        .map(PathBuf::from)
        .or_else(|| dirs::cache_dir().map(|dir| dir.join("reel")))
        .ok_or_else(|| {
            ReelError::Environment("set REEL_CACHE_DIR or install FFmpeg on PATH".into())
        })?;
    let dir = cache.join(release).join(platform);
    let path = dir.join(&filename);
    ensure_cached(&path, digest, |dest| {
        if env::var_os("REEL_OFFLINE").is_some() {
            return Err(io::Error::other("download disabled by REEL_OFFLINE"));
        }
        eprintln!(
            "Downloading {asset} ({release}) from GitHub to {}",
            path.display()
        );
        if name == "ffplay" {
            let (archive, url) = player_archive(platform);
            let expected = checksum(checksums, &archive)?;
            let mut package = NamedTempFile::new_in(&dir)?;
            copy_limited(download(&url)?, package.as_file_mut())?;
            if !matches_digest(package.path(), expected)? {
                return Err(io::Error::other(
                    "ffplay archive failed SHA-256 verification",
                ));
            }
            extract_player(package.as_file_mut(), &filename, dest)
        } else {
            let url = format!(
                "https://github.com/eugeneware/ffmpeg-static/releases/download/{release}/{asset}"
            );
            copy_limited(download(&url)?, dest)
        }
    })
    .map_err(|err| {
        ReelError::Environment(format!(
            "could not prepare {name}: {err}. Install it on PATH or pass --{name} PATH"
        ))
    })?;
    Ok(path)
}

fn checksum<'a>(list: &'a str, asset: &str) -> io::Result<&'a str> {
    list.lines()
        .find_map(|line| {
            let (hash, file) = line.split_once("  ")?;
            (file == asset).then_some(hash)
        })
        .ok_or_else(|| io::Error::other(format!("missing checksum for {asset}")))
}

fn download(url: &str) -> io::Result<impl Read> {
    let response = ureq::get(url)
        .config()
        .https_only(true)
        .timeout_connect(Some(Duration::from_secs(30)))
        .timeout_global(Some(Duration::from_secs(600)))
        .build()
        .call()
        .map_err(io::Error::other)?;
    Ok(response.into_body().into_reader())
}

fn copy_limited(input: impl Read, dest: &mut File) -> io::Result<()> {
    if io::copy(&mut input.take(MAX_BYTES + 1), dest)? > MAX_BYTES {
        return Err(io::Error::other("tool download exceeds size limit"));
    }
    Ok(())
}

#[cfg(target_os = "linux")]
fn player_archive(platform: &str) -> (String, String) {
    let arch = if platform == "linux-arm64" {
        "linuxarm64"
    } else {
        "linux64"
    };
    let name = format!("ffmpeg-n8.1.3-1018-g945159fc5b-{arch}-lgpl-8.1.tar.xz");
    let url =
        format!("https://github.com/BtbN/FFmpeg-Builds/releases/download/{PLAYER_RELEASE}/{name}");
    (name, url)
}

#[cfg(target_os = "linux")]
fn extract_player(archive: &mut File, filename: &str, dest: &mut File) -> io::Result<()> {
    use std::io::Seek;
    archive.rewind()?;
    let reader = lzma_rust2::XzReader::new(io::BufReader::new(archive), false);
    for entry in tar::Archive::new(reader).entries()? {
        let entry = entry?;
        if entry.header().entry_type().is_file()
            && entry.path()?.ends_with(Path::new("bin").join(filename))
        {
            return copy_limited(entry, dest);
        }
    }
    Err(io::Error::other("ffplay missing from archive"))
}

#[cfg(not(target_os = "linux"))]
fn player_archive(platform: &str) -> (String, String) {
    let name = format!("ffmpeg-{platform}.zip");
    let url =
        format!("https://github.com/Tyrrrz/FFmpegBin/releases/download/{PLAYER_RELEASE}/{name}");
    (name, url)
}

#[cfg(not(target_os = "linux"))]
fn extract_player(archive: &mut File, filename: &str, dest: &mut File) -> io::Result<()> {
    // Only read the expected entry. Never use archive paths as destinations.
    let mut zip = zip::ZipArchive::new(archive)?;
    copy_limited(zip.by_name(filename)?, dest)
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

fn ensure_cached(
    path: &Path,
    expected: &str,
    fetch: impl FnOnce(&mut File) -> io::Result<()>,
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
    let mut temp = NamedTempFile::new_in(dir)?;
    fetch(temp.as_file_mut())?;
    if !matches_digest(temp.path(), expected)? {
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

        let err = ensure_cached(&path, &hash, |f| copy_limited(&b"bad"[..], f)).unwrap_err();
        assert!(err.to_string().contains("SHA-256"));
        assert!(!path.exists());

        ensure_cached(&path, &hash, |f| copy_limited(bytes, f)).unwrap();
        assert!(executable(&path));
        ensure_cached(&path, &hash, |_| panic!("cache hit must not download")).unwrap();

        fs::write(&path, "corrupted").unwrap();
        ensure_cached(&path, &hash, |f| copy_limited(bytes, f)).unwrap();
        assert_eq!(fs::read(path).unwrap(), bytes);
    }

    #[cfg(not(target_os = "linux"))]
    #[test]
    fn player_zip_installs_only_the_named_executable() {
        use std::io::Write;
        use zip::write::SimpleFileOptions;

        let dir = tempfile::tempdir().unwrap();
        let mut archive = tempfile::tempfile().unwrap();
        let mut zip = zip::ZipWriter::new(&mut archive);
        for name in ["ffmpeg", "ffplay", "ffplay.exe"] {
            zip.start_file(name, SimpleFileOptions::default()).unwrap();
            zip.write_all(name.as_bytes()).unwrap();
        }
        zip.finish().unwrap();
        for name in ["ffplay", "ffplay.exe"] {
            let path = dir.path().join(name);
            let hash = format!("{:x}", Sha256::digest(name.as_bytes()));
            ensure_cached(&path, &hash, |out| extract_player(&mut archive, name, out)).unwrap();
            assert_eq!(fs::read_to_string(&path).unwrap(), name);
        }
        assert!(!dir.path().join("ffmpeg").exists());
        let missing = dir.path().join("missing");
        assert!(
            ensure_cached(&missing, "", |out| extract_player(
                &mut archive,
                "missing",
                out
            ))
            .is_err()
        );
        assert!(!missing.exists());
    }

    #[test]
    fn player_release_has_archive_and_binary_checksums() {
        #[cfg(target_os = "linux")]
        let platforms = ["linux-x64", "linux-arm64"];
        #[cfg(not(target_os = "linux"))]
        let platforms = ["osx-arm64", "osx-x64", "windows-x64"];
        for platform in platforms {
            let (archive, url) = player_archive(platform);
            assert!(url.ends_with(&archive));
            for asset in [archive, format!("ffplay-{platform}")] {
                let digest = checksum(PLAYER_CHECKSUMS, &asset).unwrap();
                assert_eq!(digest.len(), 64);
                assert!(digest.bytes().all(|b| b.is_ascii_hexdigit()));
            }
        }
    }

    #[test]
    fn explicit_path_wins_even_if_missing() {
        let custom = Path::new("missing/custom-ffprobe");
        assert_eq!(resolve_tool_path(Some(custom), "ffprobe").unwrap(), custom);
    }
}
