//! A model's files under `app_data/models/`: whether all are there, what an interrupted
//! download can leave behind, and how integrity is checked. A file served gzipped
//! (TinyASR) is unpacked here. No network — downloading stays in `stt.rs`.

use std::io::Read;
use std::path::{Path, PathBuf};

use sha2::{Digest, Sha256};

use crate::stt_catalog::ModelFile;

pub fn file_matches_size(path: &Path, expected: u64) -> bool {
    std::fs::metadata(path).map(|m| m.len() == expected).unwrap_or(false)
}

/// Every file at its pinned size. Cheap on purpose: the Hub asks without hashing GBs.
pub fn all_installed(dir: &Path, files: &[ModelFile]) -> bool {
    files.iter().all(|f| file_matches_size(&dir.join(f.file), f.size_bytes))
}

fn file_sha256(path: &Path) -> Result<String, String> {
    let mut file = std::fs::File::open(path).map_err(|e| e.to_string())?;
    let mut hasher = Sha256::new();
    let mut buf = [0u8; 65536];
    loop {
        let n = file.read(&mut buf).map_err(|e| e.to_string())?;
        if n == 0 {
            break;
        }
        hasher.update(&buf[..n]);
    }
    Ok(format!("{:x}", hasher.finalize()))
}

pub fn verify_file_sha256(path: &Path, expected: &str) -> Result<(), String> {
    let got = file_sha256(path)?;
    if got.eq_ignore_ascii_case(expected) {
        Ok(())
    } else {
        Err(format!(
            "integrity check failed for {}: expected {expected}, got {got}",
            path.file_name().and_then(|n| n.to_str()).unwrap_or("download")
        ))
    }
}

/// `true` when `path` already holds the pinned content; a mismatch is deleted.
pub fn remove_invalid_file(path: &Path, expected: &str) -> Result<bool, String> {
    if !path.exists() {
        return Ok(false);
    }
    if verify_file_sha256(path, expected).is_ok() {
        return Ok(true);
    }
    std::fs::remove_file(path)
        .map_err(|e| format!("invalid download could not be replaced: {e}"))?;
    Ok(false)
}

fn suffixed(path: &Path, suffix: &str) -> PathBuf {
    let mut name = path.as_os_str().to_owned();
    name.push(suffix);
    PathBuf::from(name)
}

/// Where the `.gz` of `dest` is downloaded to.
pub fn archive_path(dest: &Path) -> PathBuf {
    suffixed(dest, ".gz")
}

fn unpacking_path(dest: &Path) -> PathBuf {
    suffixed(dest, ".unpack")
}

/// Every half-done file an interrupted download of `dest` can leave.
fn partial_paths(dest: &Path) -> [PathBuf; 4] {
    let archive = archive_path(dest);
    [
        dest.with_extension("part"),
        archive.with_extension("part"),
        unpacking_path(dest),
        archive,
    ]
}

fn remove_if_present(path: &Path, what: &str) -> Result<(), String> {
    if !path.exists() {
        return Ok(());
    }
    std::fs::remove_file(path).map_err(|e| format!("failed to delete {what}: {e}"))
}

/// Delete every file of a model, finished or not.
pub fn delete(dir: &Path, files: &[ModelFile]) -> Result<(), String> {
    for file in files {
        let dest = dir.join(file.file);
        for partial in partial_paths(&dest) {
            remove_if_present(&partial, "partial model")?;
        }
        remove_if_present(&dest, "model")?;
    }
    Ok(())
}

/// Unpack `archive` (its own hash already verified) into `dest`, which is published only
/// when the result matches the file's pin. The archive is removed on success.
pub fn unpack_gzip(archive: &Path, dest: &Path, file: &ModelFile) -> Result<(), String> {
    let temp = unpacking_path(dest);
    let result = write_unpacked(archive, &temp, file)
        .and_then(|()| std::fs::rename(&temp, dest).map_err(|e| e.to_string()));
    if result.is_err() {
        let _ = std::fs::remove_file(&temp);
        return result;
    }
    let _ = std::fs::remove_file(archive);
    Ok(())
}

fn write_unpacked(archive: &Path, temp: &Path, file: &ModelFile) -> Result<(), String> {
    let fail = |e: std::io::Error| format!("unpacking {} failed: {e}", file.file);
    let source = std::fs::File::open(archive).map_err(fail)?;
    let mut out = std::fs::File::create(temp).map_err(fail)?;
    // One byte past the pin is enough to reject an oversized stream without writing it all.
    let mut unpacked = flate2::read::GzDecoder::new(source).take(file.size_bytes + 1);
    let written = std::io::copy(&mut unpacked, &mut out).map_err(fail)?;
    if written != file.size_bytes {
        return Err(format!("unpacking {} failed: unexpected size {written}", file.file));
    }
    drop(out);
    verify_file_sha256(temp, file.sha256)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::Write;

    /// SHA-256 of `abc`.
    const ABC_SHA: &str = "ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad";

    fn temp_dir(tag: &str) -> PathBuf {
        let nonce = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap()
            .as_nanos();
        let dir = std::env::temp_dir().join(format!("mia-files-{tag}-{nonce}"));
        std::fs::create_dir_all(&dir).unwrap();
        dir
    }

    fn abc_file(file: &'static str, size_bytes: u64) -> ModelFile {
        ModelFile { file, url: "https://example.invalid/x.gz", sha256: ABC_SHA, size_bytes, gzip: None }
    }

    fn write_gzip(path: &Path, content: &[u8]) {
        let out = std::fs::File::create(path).unwrap();
        let mut gz = flate2::write::GzEncoder::new(out, flate2::Compression::default());
        gz.write_all(content).unwrap();
        gz.finish().unwrap();
    }

    #[test]
    fn remove_invalid_file_keeps_valid_and_deletes_mismatch() {
        let dir = temp_dir("invalid");
        let (valid, invalid) = (dir.join("valid.bin"), dir.join("invalid.bin"));
        std::fs::write(&valid, b"abc").unwrap();
        std::fs::write(&invalid, b"bad").unwrap();

        assert!(remove_invalid_file(&valid, ABC_SHA).unwrap());
        assert!(valid.exists());
        assert!(!remove_invalid_file(&invalid, ABC_SHA).unwrap());
        assert!(!invalid.exists());

        std::fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn installed_means_every_file_at_its_size() {
        let dir = temp_dir("installed");
        let files = [abc_file("a.bin", 3), abc_file("b.bin", 3)];
        std::fs::write(dir.join("a.bin"), b"abc").unwrap();
        assert!(!all_installed(&dir, &files));
        std::fs::write(dir.join("b.bin"), b"ab").unwrap();
        assert!(!all_installed(&dir, &files));
        std::fs::write(dir.join("b.bin"), b"abc").unwrap();
        assert!(all_installed(&dir, &files));
        std::fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn delete_removes_every_file_and_leftover() {
        let dir = temp_dir("delete");
        let names = ["a.tzf", "a.part", "a.tzf.gz", "a.tzf.part", "a.tzf.unpack", "b.bin"];
        for name in names {
            std::fs::write(dir.join(name), b"x").unwrap();
        }
        delete(&dir, &[abc_file("a.tzf", 3), abc_file("b.bin", 3)]).unwrap();
        assert_eq!(std::fs::read_dir(&dir).unwrap().count(), 0);
        std::fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn gzip_is_unpacked_only_when_it_matches_the_pin() {
        let dir = temp_dir("gzip");
        let dest = dir.join("m.bin");
        let archive = archive_path(&dest);
        write_gzip(&archive, b"abc");
        unpack_gzip(&archive, &dest, &abc_file("m.bin", 3)).unwrap();
        assert_eq!(std::fs::read(&dest).unwrap(), b"abc");
        assert!(!archive.exists() && !unpacking_path(&dest).exists());
        std::fs::remove_file(&dest).unwrap();

        // Longer, shorter or different content is never published.
        for wrong in [&b"abcd"[..], &b"ab"[..], &b"abd"[..]] {
            write_gzip(&archive, wrong);
            assert!(unpack_gzip(&archive, &dest, &abc_file("m.bin", 3)).is_err());
            assert!(!dest.exists() && !unpacking_path(&dest).exists());
        }
        std::fs::write(&archive, b"not gzip").unwrap();
        assert!(unpack_gzip(&archive, &dest, &abc_file("m.bin", 3)).is_err());
        std::fs::remove_dir_all(&dir).unwrap();
    }
}
