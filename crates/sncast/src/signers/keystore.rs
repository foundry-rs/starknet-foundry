use std::fs;
use std::os::unix::fs::PermissionsExt;

use camino::Utf8Path;
use starknet_rust::signers::SigningKey;
use starknet_types_core::felt::Felt;

use crate::helpers::filesystem::ensure_regular_file;
use crate::signers::{KeystoreError, SignerError};

#[derive(Clone, Copy, Debug, Default)]
pub struct KeystoreFile;

impl KeystoreFile {
    pub fn decrypt(path: &Utf8Path, password: &str) -> Result<SigningKey, SignerError> {
        ensure_regular_file(path).map_err(|source| KeystoreError::Inspect {
            path: path.to_owned(),
            source,
        })?;

        SigningKey::from_keystore(path, password).map_err(|source| {
            KeystoreError::Decrypt {
                path: path.to_owned(),
                source,
            }
            .into()
        })
    }

    pub fn create(path: &Utf8Path, private_key: Felt, password: &str) -> Result<(), KeystoreError> {
        ensure_regular_file(path).map_err(|source| KeystoreError::Inspect {
            path: path.to_owned(),
            source,
        })?;

        // Doesn't follow symlinks, so a dangling symlink also counts as existing and nothing is
        // ever written through it.
        match fs::symlink_metadata(path) {
            Ok(_) => Err(KeystoreError::AlreadyExists {
                path: path.to_owned(),
            })?,
            Err(error) if error.kind() == std::io::ErrorKind::NotFound => {}
            Err(source) => Err(KeystoreError::Inspect {
                path: path.to_owned(),
                source,
            })?,
        }

        let parent = path
            .parent()
            .filter(|parent| !parent.as_str().is_empty())
            .unwrap_or(Utf8Path::new("."));
        fs::create_dir_all(parent).map_err(|source| KeystoreError::CreateDirectory {
            keystore_file_parent_path: parent.to_path_buf(),
            source,
        })?;

        // Write to a temporary file in the same directory and move it into place only once it is
        // complete and owner-only. On any failure the temporary file is removed on drop, so nothing
        // is left at `path`.
        let write_error = |source| KeystoreError::Write {
            path: path.to_owned(),
            source,
        };
        let temporary = tempfile::Builder::new()
            .prefix(".sncast-tmp-")
            .permissions(fs::Permissions::from_mode(0o600))
            .tempfile_in(parent)
            .map_err(write_error)?;

        SigningKey::from_secret_scalar(private_key)
            .save_as_keystore(temporary.path(), password)
            .map_err(|source| KeystoreError::Create {
                path: path.to_owned(),
                source,
            })?;

        // Never overwrites, which also covers a file created at `path` after the check above.
        temporary.persist_noclobber(path).map_err(|error| {
            if error.error.kind() == std::io::ErrorKind::AlreadyExists {
                KeystoreError::AlreadyExists {
                    path: path.to_owned(),
                }
            } else {
                write_error(error.error)
            }
        })?;

        Ok(())
    }

    pub fn remove(path: &Utf8Path) -> Result<(), KeystoreError> {
        ensure_regular_file(path).map_err(|source| KeystoreError::Inspect {
            path: path.to_owned(),
            source,
        })?;

        match fs::remove_file(path) {
            Ok(()) => Ok(()),
            Err(error) if error.kind() == std::io::ErrorKind::NotFound => Ok(()),
            Err(error) => Err(error),
        }
        .map_err(|source| KeystoreError::Remove {
            path: path.to_owned(),
            source,
        })
    }
}

#[cfg(test)]
mod tests {
    use camino::Utf8PathBuf;
    use tempfile::tempdir;

    use super::*;

    #[test]
    fn creates_and_decrypts_keystore_with_secret_permissions() {
        let directory = tempdir().unwrap();
        let path = Utf8PathBuf::from_path_buf(directory.path().join("keys/alice.json")).unwrap();

        KeystoreFile::create(&path, Felt::ONE, "secret").unwrap();
        let decrypted = KeystoreFile::decrypt(&path, "secret").unwrap();

        assert_eq!(decrypted.secret_scalar(), Felt::ONE);
        assert!(matches!(
            KeystoreFile::create(&path, Felt::TWO, "secret"),
            Err(KeystoreError::AlreadyExists { .. })
        ));

        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            assert_eq!(
                fs::metadata(path).unwrap().permissions().mode() & 0o777,
                0o600
            );
        }
    }

    #[test]
    fn create_leaves_no_temporary_files() {
        let directory = tempdir().unwrap();
        let path = Utf8PathBuf::from_path_buf(directory.path().join("alice.json")).unwrap();

        KeystoreFile::create(&path, Felt::ONE, "secret").unwrap();
        // A second attempt fails before writing anything.
        KeystoreFile::create(&path, Felt::TWO, "secret").unwrap_err();

        let entries: Vec<_> = fs::read_dir(directory.path())
            .unwrap()
            .map(|entry| entry.unwrap().file_name())
            .collect();
        assert_eq!(entries, ["alice.json"]);
    }

    #[cfg(unix)]
    #[test]
    fn decrypts_keystore_through_symlink() {
        use std::os::unix::fs::symlink;

        let directory = tempdir().unwrap();
        let target = Utf8PathBuf::from_path_buf(directory.path().join("target.json")).unwrap();
        let link = directory.path().join("keystore.json");
        KeystoreFile::create(&target, Felt::ONE, "secret").unwrap();
        symlink(&target, &link).unwrap();
        let link = Utf8PathBuf::from_path_buf(link).unwrap();

        let decrypted = KeystoreFile::decrypt(&link, "secret").unwrap();

        assert_eq!(decrypted.secret_scalar(), Felt::ONE);
    }

    #[cfg(unix)]
    #[test]
    fn create_refuses_dangling_symlink_without_writing_through_it() {
        use std::os::unix::fs::symlink;

        let directory = tempdir().unwrap();
        let target = directory.path().join("target.json");
        let link = directory.path().join("keystore.json");
        symlink(&target, &link).unwrap();
        let link = Utf8PathBuf::from_path_buf(link).unwrap();

        assert!(matches!(
            KeystoreFile::create(&link, Felt::ONE, "secret"),
            Err(KeystoreError::AlreadyExists { path }) if path == link
        ));
        assert!(!target.exists());
    }
}
