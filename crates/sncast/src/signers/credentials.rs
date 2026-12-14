use std::env::{self, VarError};
use std::io::{self, IsTerminal};

use crate::signers::KeystoreSpec;
use crate::signers::error::KeystoreError;
use camino::Utf8Path;

pub const SNCAST_KEYSTORE_PASSWORD_ENV: &str = "SNCAST_KEYSTORE_PASSWORD";

/// Clap value parser for `--keystore-password-env`.
///
/// Rejects names that can never be set as an environment variable.
pub fn parse_password_env_name(name: &str) -> Result<String, String> {
    if name.trim().is_empty() {
        return Err("environment variable name must not be empty".to_owned());
    }
    if name.contains(['=', '\0']) {
        return Err("environment variable name must not contain `=` or NUL".to_owned());
    }
    Ok(name.to_owned())
}

/// Resolves the password for an existing keystore.
///
/// See [`resolve_password`] for the lookup rules.
pub fn keystore_password(spec: &KeystoreSpec) -> Result<String, KeystoreError> {
    resolve_password(spec, false)
}

/// Resolves the password for a new keystore.
///
/// Terminal-entered passwords must be confirmed; environment values need no confirmation.
/// Empty passwords are rejected.
pub fn new_keystore_password(spec: &KeystoreSpec) -> Result<String, KeystoreError> {
    let password = resolve_password(spec, true)?;
    if password.is_empty() {
        return Err(KeystoreError::EmptyPassword);
    }
    Ok(password)
}

/// Exactly one environment variable is consulted: the signer's `password_env` when configured,
/// otherwise [`SNCAST_KEYSTORE_PASSWORD_ENV`]. A configured `password_env` never falls back to
/// [`SNCAST_KEYSTORE_PASSWORD_ENV`]. When the variable is unset, an interactive terminal is
/// prompted; otherwise resolution fails.
fn resolve_password(spec: &KeystoreSpec, confirm: bool) -> Result<String, KeystoreError> {
    let variable = spec.password_env().unwrap_or(SNCAST_KEYSTORE_PASSWORD_ENV);
    if let Some(password) = read_password_env(variable)? {
        return Ok(password);
    }
    if io::stdin().is_terminal() {
        return prompt_password(spec.path(), variable, confirm);
    }
    Err(match spec.password_env() {
        Some(variable) => KeystoreError::PasswordEnvUnset {
            variable: variable.to_owned(),
        },
        None => KeystoreError::PasswordUnavailable,
    })
}

fn read_password_env(variable: &str) -> Result<Option<String>, KeystoreError> {
    match env::var(variable) {
        Ok(password) if password.is_empty() => Err(KeystoreError::PasswordEnvEmpty {
            variable: variable.to_owned(),
        }),
        Ok(password) => Ok(Some(password)),
        Err(VarError::NotPresent) => Ok(None),
        Err(VarError::NotUnicode(_)) => Err(KeystoreError::PasswordEnvNotUnicode {
            variable: variable.to_owned(),
        }),
    }
}

fn prompt_password(
    path: &Utf8Path,
    variable: &str,
    confirm: bool,
) -> Result<String, KeystoreError> {
    let read = |prompt: String| {
        rpassword::prompt_password(prompt)
            .map_err(|source| KeystoreError::InteractivePassword { source })
    };
    let password = read(format!(
        "Enter password for keystore {path} (set {variable} to skip this prompt): "
    ))?;
    if confirm {
        let confirmation = read(format!("Confirm password for keystore {path}: "))?;
        if password != confirmation {
            return Err(KeystoreError::PasswordMismatch);
        }
    }
    Ok(password)
}

#[cfg(test)]
mod tests {
    use super::parse_password_env_name;

    #[test]
    fn password_env_name_parser() {
        assert_eq!(
            parse_password_env_name("ALICE_PASSWORD").unwrap(),
            "ALICE_PASSWORD"
        );
        for invalid in ["", "  ", "A=B", "A\0B"] {
            assert!(parse_password_env_name(invalid).is_err(), "{invalid:?}");
        }
    }
}
