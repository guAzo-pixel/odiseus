//! Generated secrets, one file each (spec: state-and-steps, R15).
//!
//! Unix only: relies on file modes and ownership.

use std::fs::{self, File, OpenOptions};
use std::io::{Read, Write};
use std::os::unix::fs::{DirBuilderExt, MetadataExt, OpenOptionsExt, PermissionsExt};
use std::path::{Path, PathBuf};

/// `open` flag: fail instead of following a symbolic link (Linux value).
pub(crate) const O_NOFOLLOW: i32 = 0o400000;
/// Error number `open` gives for a link refused by `O_NOFOLLOW`.
const ELOOP: i32 = 40;

#[derive(Debug, PartialEq, Eq)]
pub enum SecretError {
    Missing(String),
    BadName(String),
    Unsafe(String),
    Io(String),
}

impl std::fmt::Display for SecretError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            SecretError::Missing(n) => write!(
                f,
                "secret `{n}` is missing; Odiseus will not make a new one because apps may still use the old one"
            ),
            SecretError::BadName(n) => write!(f, "`{n}` is not a valid secret name"),
            SecretError::Unsafe(why) => write!(f, "secret store is not safe: {why}"),
            SecretError::Io(e) => write!(f, "secret store error: {e}"),
        }
    }
}

fn io(e: std::io::Error) -> SecretError {
    SecretError::Io(e.to_string())
}

/// The secret folder. Values never leave this type except through `get` and `redact`.
pub struct SecretStore {
    dir: PathBuf,
    /// Expected owner of the folder and files (root in production, the test user in tests).
    owner_uid: u32,
}

impl SecretStore {
    /// Opens (creating if needed) the folder with mode 700 and checks its owner.
    pub fn open(dir: &Path, owner_uid: u32) -> Result<Self, SecretError> {
        if let Ok(meta) = fs::symlink_metadata(dir) {
            if meta.file_type().is_symlink() {
                return Err(SecretError::Unsafe(format!(
                    "{} is a symbolic link",
                    dir.display()
                )));
            }
        } else {
            fs::DirBuilder::new()
                .recursive(true)
                .mode(0o700)
                .create(dir)
                .map_err(io)?;
        }
        let meta = fs::metadata(dir).map_err(io)?;
        if meta.uid() != owner_uid {
            return Err(SecretError::Unsafe(format!(
                "{} belongs to uid {}, expected {owner_uid}",
                dir.display(),
                meta.uid()
            )));
        }
        if meta.permissions().mode() & 0o077 != 0 {
            fs::set_permissions(dir, fs::Permissions::from_mode(0o700)).map_err(io)?;
        }
        Ok(Self {
            dir: dir.to_owned(),
            owner_uid,
        })
    }

    /// Like `open`, but creates and changes nothing, for reading only.
    pub fn open_existing(dir: &Path, owner_uid: u32) -> Result<Self, SecretError> {
        let meta = fs::symlink_metadata(dir).map_err(io)?;
        if !meta.is_dir() || meta.uid() != owner_uid {
            return Err(SecretError::Unsafe(format!(
                "{} is not a folder of uid {owner_uid}",
                dir.display()
            )));
        }
        Ok(Self {
            dir: dir.to_owned(),
            owner_uid,
        })
    }

    fn path(&self, name: &str) -> Result<PathBuf, SecretError> {
        let ok = !name.is_empty()
            && name
                .chars()
                .all(|c| c.is_ascii_alphanumeric() || c == '.' || c == '_' || c == '-')
            && !name.starts_with('.');
        if !ok {
            return Err(SecretError::BadName(name.to_owned()));
        }
        Ok(self.dir.join(name))
    }

    /// Reads a secret. A missing secret is an error, never a reason to make a new one.
    /// The file is opened without following links and checked through the open handle,
    /// so it cannot be swapped between the check and the read.
    pub fn get(&self, name: &str) -> Result<String, SecretError> {
        let path = self.path(name)?;
        let mut f = match OpenOptions::new()
            .read(true)
            .custom_flags(O_NOFOLLOW)
            .open(&path)
        {
            Ok(f) => f,
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => {
                return Err(SecretError::Missing(name.to_owned()));
            }
            Err(e) if e.raw_os_error() == Some(ELOOP) => {
                return Err(SecretError::Unsafe(format!("{name} is a symbolic link")));
            }
            Err(e) => return Err(io(e)),
        };
        let meta = f.metadata().map_err(io)?;
        if !meta.file_type().is_file() {
            return Err(SecretError::Unsafe(format!("{name} is not a regular file")));
        }
        if meta.uid() != self.owner_uid || meta.permissions().mode() & 0o077 != 0 {
            return Err(SecretError::Unsafe(format!(
                "{name} must belong to uid {} with mode 600",
                self.owner_uid
            )));
        }
        let mut value = String::new();
        f.read_to_string(&mut value).map_err(io)?;
        Ok(value)
    }

    /// Stores a secret the app generated itself (for example Bazarr's API key).
    /// If one is stored already it must be the same value: a different one means the
    /// app was reset, which needs a person to decide.
    pub fn record_generated(&self, name: &str, value: &str) -> Result<(), SecretError> {
        match self.get(name) {
            Ok(v) if v == value => Ok(()),
            Ok(_) => Err(SecretError::Unsafe(format!(
                "{name} changed in the app since Odiseus stored it"
            ))),
            Err(SecretError::Missing(_)) => self.write(name, value),
            Err(e) => Err(e),
        }
    }
    /// Returns the secret, generating it first if it has never existed.
    /// Only call this when the app has not been given a value yet.
    pub fn get_or_create(&self, name: &str) -> Result<String, SecretError> {
        match self.get(name) {
            Err(SecretError::Missing(_)) => {
                let value = random_hex(16)?;
                self.write(name, &value)?;
                Ok(value)
            }
            other => other,
        }
    }

    /// Stores a value a person gives, in place of the one before.
    pub fn replace(&self, name: &str, value: &str) -> Result<(), SecretError> {
        let path = self.path(name)?;
        self.prepare(value)?
            .persist(path)
            .map_err(|e| io(e.error))?;
        self.sync()
    }

    /// Forgets a value that a person gave and is of no use.
    pub fn remove(&self, name: &str) -> Result<(), SecretError> {
        match std::fs::remove_file(self.path(name)?) {
            Err(e) if e.kind() != std::io::ErrorKind::NotFound => Err(io(e)),
            _ => self.sync(),
        }
    }

    /// Writes durably: temporary file created with mode 600, flushed, renamed, folder flushed.
    fn write(&self, name: &str, value: &str) -> Result<(), SecretError> {
        let path = self.path(name)?;
        self.prepare(value)?
            .persist_noclobber(path)
            .map_err(|e| io(e.error))?;
        self.sync()
    }

    fn prepare(&self, value: &str) -> Result<tempfile::NamedTempFile, SecretError> {
        let mut tmp = tempfile::NamedTempFile::new_in(&self.dir).map_err(io)?;
        tmp.write_all(value.as_bytes()).map_err(io)?;
        tmp.as_file().sync_all().map_err(io)?;
        Ok(tmp)
    }

    fn sync(&self) -> Result<(), SecretError> {
        File::open(&self.dir).and_then(|d| d.sync_all()).map_err(io)
    }

    /// Replaces every stored secret value in `text` with `<secret>`. If the store cannot
    /// be read, the whole text is hidden rather than risk showing a secret.
    pub fn redact(&self, text: &str) -> String {
        let mut out = text.to_owned();
        let Ok(entries) = fs::read_dir(&self.dir) else {
            return "(hidden: the secret store could not be read)".to_owned();
        };
        {
            for e in entries.flatten() {
                let name = e.file_name().to_string_lossy().into_owned();
                if let Ok(v) = self.get(&name)
                    && !v.is_empty()
                {
                    out = out.replace(&v, "<secret>");
                }
            }
        }
        out
    }
}

/// Hex string from the OS random generator.
pub(crate) fn random_hex(bytes: usize) -> Result<String, SecretError> {
    let mut buf = vec![0u8; bytes];
    File::open("/dev/urandom")
        .and_then(|mut f| f.read_exact(&mut buf))
        .map_err(io)?;
    Ok(buf.iter().map(|b| format!("{b:02x}")).collect())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn uid() -> u32 {
        fs::metadata(std::env::temp_dir()).map(|_| ()).unwrap();
        let probe = tempfile::NamedTempFile::new().unwrap();
        probe.as_file().metadata().unwrap().uid()
    }

    fn store() -> (tempfile::TempDir, SecretStore) {
        let dir = tempfile::tempdir().unwrap();
        let s = SecretStore::open(&dir.path().join("secrets"), uid()).unwrap();
        (dir, s)
    }

    #[test]
    fn created_once_with_safe_modes() {
        let (_d, s) = store();
        let a = s.get_or_create("sonarr.api_key").unwrap();
        assert_eq!(a.len(), 32);
        assert_eq!(
            s.get_or_create("sonarr.api_key").unwrap(),
            a,
            "not regenerated"
        );
        let meta = fs::metadata(s.dir.join("sonarr.api_key")).unwrap();
        assert_eq!(meta.permissions().mode() & 0o777, 0o600);
        let dmeta = fs::metadata(&s.dir).unwrap();
        assert_eq!(dmeta.permissions().mode() & 0o777, 0o700);
    }

    #[test]
    fn missing_secret_is_an_error() {
        let (_d, s) = store();
        assert_eq!(s.get("x"), Err(SecretError::Missing("x".into())));
    }

    #[test]
    fn leftover_temporary_file_keeps_old_value() {
        let (_d, s) = store();
        let tmp = s.dir.join(".k.tmp");
        fs::write(&tmp, "unrelated").unwrap();
        let a = s.get_or_create("k").unwrap();
        assert_eq!(fs::read_to_string(&tmp).unwrap(), "unrelated");
        // A crash after writing the temporary file but before the rename.
        fs::write(tmp, "half").unwrap();
        assert_eq!(s.get("k").unwrap(), a);
    }

    #[test]
    fn symlinks_and_loose_modes_are_refused() {
        let (_d, s) = store();
        std::os::unix::fs::symlink("/etc/hostname", s.dir.join("link")).unwrap();
        assert!(matches!(s.get("link"), Err(SecretError::Unsafe(_))));
        s.get_or_create("open").unwrap();
        fs::set_permissions(s.dir.join("open"), fs::Permissions::from_mode(0o644)).unwrap();
        assert!(matches!(s.get("open"), Err(SecretError::Unsafe(_))));
    }

    #[test]
    fn wrong_owner_is_refused() {
        let dir = tempfile::tempdir().unwrap();
        let other = uid().wrapping_add(1);
        assert!(matches!(
            SecretStore::open(dir.path(), other),
            Err(SecretError::Unsafe(_))
        ));
    }

    #[test]
    fn bad_names_are_refused() {
        let (_d, s) = store();
        for n in ["", "../x", "a/b", ".hidden"] {
            assert!(matches!(s.get(n), Err(SecretError::BadName(_))), "{n}");
        }
    }

    #[test]
    fn app_generated_secret_is_recorded_once() {
        let (_d, s) = store();
        s.record_generated("bazarr.api_key", "abc").unwrap();
        s.record_generated("bazarr.api_key", "abc").unwrap();
        assert!(matches!(
            s.record_generated("bazarr.api_key", "other"),
            Err(SecretError::Unsafe(_))
        ));
        assert_eq!(s.get("bazarr.api_key").unwrap(), "abc");
    }

    #[test]
    fn redact_hides_values() {
        let (_d, s) = store();
        let v = s.get_or_create("p").unwrap();
        assert_eq!(
            s.redact(&format!("login with {v} failed")),
            "login with <secret> failed"
        );
    }
}
