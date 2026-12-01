//! The access password (ADR-1002). The environment is its only source; what is kept on disk is a
//! salt, so that a plain password hashes to the same string on every start and the tokens bound to
//! it survive a restart — and stop opening anything once the password changes.

use crate::StartError;
use crate::config::PasswordSource;
use argon2::Argon2;
use argon2::password_hash::{PasswordHash, PasswordHasher, PasswordVerifier, SaltString};
use sha2::{Digest, Sha256};
use std::path::Path;

/// Names a password without being a way to test guesses against it: 32 bits, so a list of devices
/// read off the disk narrows a guess to one in four billion instead of confirming it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct Fingerprint(String);

impl Fingerprint {
    pub(crate) fn as_str(&self) -> &str {
        &self.0
    }
}

pub(crate) struct Password {
    phc: String,
    fingerprint: Fingerprint,
}

impl Password {
    pub(crate) fn new(source: &PasswordSource, server_dir: &Path) -> Result<Password, StartError> {
        let phc = match source {
            PasswordSource::Plain(plain) => {
                let salt = SaltString::encode_b64(&salt(server_dir)?).map_err(|e| e.to_string())?;
                Argon2::default()
                    .hash_password(plain.as_bytes(), &salt)
                    .map_err(|e| e.to_string())?
                    .to_string()
            }
            PasswordSource::Hash(phc) => {
                let hash = PasswordHash::new(phc).map_err(|e| format!("STONQS_PASSWORD_HASH: {e}"))?;
                // Any other algorithm parses, starts, and then refuses every login.
                if hash.algorithm != argon2::Algorithm::Argon2id.ident() {
                    return Err("STONQS_PASSWORD_HASH is not an Argon2id hash".into());
                }
                phc.clone()
            }
        };
        let mut fingerprint = sha256_hex(phc.as_bytes());
        fingerprint.truncate(8);
        Ok(Password {
            phc,
            fingerprint: Fingerprint(fingerprint),
        })
    }

    /// Deliberately slow (Argon2id): the caller runs it off the async workers.
    pub(crate) fn verify(&self, given: &str) -> bool {
        PasswordHash::new(&self.phc)
            .is_ok_and(|hash| Argon2::default().verify_password(given.as_bytes(), &hash).is_ok())
    }

    /// A token is valid only under the password it was issued for.
    pub(crate) fn fingerprint(&self) -> &Fingerprint {
        &self.fingerprint
    }
}

/// Created once, beside the devices; not a secret.
fn salt(server_dir: &Path) -> Result<Vec<u8>, StartError> {
    let path = server_dir.join("salt");
    if let Ok(salt) = std::fs::read(&path)
        && salt.len() == 16
    {
        return Ok(salt);
    }
    let mut salt = vec![0; 16];
    getrandom::fill(&mut salt)?;
    std::fs::write(&path, &salt)?;
    Ok(salt)
}

pub(crate) fn sha256_hex(bytes: &[u8]) -> String {
    Sha256::digest(bytes).iter().map(|b| format!("{b:02x}")).collect()
}
