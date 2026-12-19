use std::fs::{self, File};
use std::io::{self, Write};
use std::path::{Path, PathBuf};
use std::time::Duration;

use sha2::{Digest, Sha256};

/// Identifies a program by its contents.
pub type Sha256Hash = [u8; 32];

pub fn hash(data: &[u8]) -> Sha256Hash {
    Sha256::digest(data).into()
}

/// Files that are still being written start with this.
const TEMPORARY: &str = "upload-";

/// The bots' programs, in a directory. Each file is named by the SHA-256 hash of its
/// contents, so the same program is stored only once, and no name comes from a user.
#[derive(Debug, Clone)]
pub struct BotFiles {
    dir: PathBuf,
}

impl BotFiles {
    pub fn new(dir: impl Into<PathBuf>) -> Self {
        Self { dir: dir.into() }
    }

    fn path(&self, hash: &Sha256Hash) -> PathBuf {
        let name: String = hash.iter().map(|byte| format!("{byte:02x}")).collect();
        self.dir.join(name)
    }

    /// Stores a program unless it exists already.
    pub fn save(&self, program: &[u8]) -> io::Result<Sha256Hash> {
        let hash = hash(program);
        let path = self.path(&hash);
        if path.exists() {
            return Ok(hash);
        }
        // Renaming is atomic, so nobody ever sees half a file under its final name.
        let temporary = self.dir.join(format!("{TEMPORARY}{:016x}", random_u64()?));
        let result = write(&temporary, program).and_then(|()| fs::rename(&temporary, &path));
        if result.is_err() {
            let _ = fs::remove_file(&temporary);
        }
        result.map(|()| hash)
    }

    /// Loads a program and checks that it is still the one that was stored.
    pub fn load(&self, expected: &Sha256Hash) -> io::Result<Vec<u8>> {
        let program = fs::read(self.path(expected))?;
        if hash(&program) != *expected {
            return Err(io::Error::new(
                io::ErrorKind::InvalidData,
                "the stored program has changed",
            ));
        }
        Ok(program)
    }

    /// Removes programs that are not used, and temporary files that were left behind. Files
    /// younger than `min_age` and files with other names stay.
    pub(crate) fn remove_unused(
        &self,
        is_used: impl Fn(&Sha256Hash) -> bool,
        min_age: Duration,
    ) -> io::Result<usize> {
        let mut removed = 0;
        for entry in fs::read_dir(&self.dir)? {
            let entry = entry?;
            let name = entry.file_name();
            let name = name.to_string_lossy();
            let is_unused = match parse_hash(&name) {
                Some(hash) => !is_used(&hash),
                None => name.starts_with(TEMPORARY),
            };
            // A time in the future counts as young.
            let age = entry.metadata()?.modified()?.elapsed().unwrap_or_default();
            if is_unused && age >= min_age {
                fs::remove_file(entry.path())?;
                removed += 1;
            }
        }
        Ok(removed)
    }
}

/// The reverse of [`BotFiles::path`].
fn parse_hash(name: &str) -> Option<Sha256Hash> {
    let is_hash = |c: u8| matches!(c, b'0'..=b'9' | b'a'..=b'f');
    if name.len() != 64 || !name.bytes().all(is_hash) {
        return None;
    }
    let mut hash = [0; 32];
    for (index, byte) in hash.iter_mut().enumerate() {
        *byte = u8::from_str_radix(name.get(2 * index..2 * index + 2)?, 16).ok()?;
    }
    Some(hash)
}

fn write(path: &Path, data: &[u8]) -> io::Result<()> {
    let mut file = File::create_new(path)?;
    file.write_all(data)?;
    file.sync_all()
}

pub(crate) fn random_u64() -> io::Result<u64> {
    getrandom::u64().map_err(io::Error::from)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn files(name: &str) -> BotFiles {
        let dir = std::env::temp_dir().join(format!("arena-store-{name}-{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(&dir).unwrap();
        BotFiles::new(dir)
    }

    #[test]
    fn same_program_is_stored_once_under_its_hash() {
        let files = files("once");
        let hash = files.save(b"abc").unwrap();
        assert_eq!(files.save(b"abc").unwrap(), hash);
        let names: Vec<_> = fs::read_dir(&files.dir)
            .unwrap()
            .map(|entry| entry.unwrap().file_name().into_string().unwrap())
            .collect();
        assert_eq!(
            names,
            ["ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad"]
        );
        assert_eq!(files.load(&hash).unwrap(), b"abc");
    }

    #[test]
    fn only_old_unused_files_are_removed() {
        let files = files("unused");
        let used = files.save(b"used").unwrap();
        let unused = files.save(b"unused").unwrap();
        for name in ["upload-0123456789abcdef", "notes.txt"] {
            fs::write(files.dir.join(name), b"x").unwrap();
        }
        let remove = |min_age| files.remove_unused(|hash| *hash == used, min_age).unwrap();

        assert_eq!(remove(Duration::from_secs(600)), 0);
        assert!(files.load(&unused).is_ok());
        assert_eq!(remove(Duration::ZERO), 2);
        assert!(files.load(&unused).is_err());
        assert!(files.load(&used).is_ok());
        assert!(files.dir.join("notes.txt").exists());
        assert_eq!(remove(Duration::ZERO), 0);
    }

    #[test]
    fn changed_or_missing_program_is_an_error() {
        let files = files("changed");
        let hash = files.save(b"abc").unwrap();
        fs::write(files.path(&hash), b"abd").unwrap();
        assert_eq!(
            files.load(&hash).unwrap_err().kind(),
            io::ErrorKind::InvalidData
        );
        assert_eq!(
            files.load(&[0; 32]).unwrap_err().kind(),
            io::ErrorKind::NotFound
        );
    }
}
