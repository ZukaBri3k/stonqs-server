//! The devices that logged in (ADR-1002/1003): a token each, of which only a digest is kept, and
//! the device's own session — for now, the profile it is on.

use crate::StartError;
use crate::password::{Fingerprint, sha256_hex};
use base64::Engine;
use serde::{Deserialize, Serialize};
use std::path::PathBuf;
use std::sync::Mutex;

#[derive(Debug, Clone, Serialize, Deserialize)]
pub(crate) struct Device {
    pub id: String,
    /// What the client called itself; empty when it said nothing. Shown, never worded, here.
    pub name: String,
    token_digest: String,
    password_fingerprint: String,
    pub created_at: String,
    /// The last used profile at login, then the device's own choice. `None` only if the registry
    /// could not be read at login; the device is then on whatever was last used.
    #[serde(default)]
    pub profile: Option<String>,
}

/// Every device issued under the password the server runs with, and only those.
pub(crate) struct Devices {
    path: PathBuf,
    password: Fingerprint,
    list: Mutex<Vec<Device>>,
}

impl Devices {
    /// Devices issued under another password are dropped here: changing it logs every one out.
    pub(crate) fn load(path: PathBuf, password: Fingerprint) -> Result<Devices, StartError> {
        let mut list: Vec<Device> = match std::fs::read(&path) {
            Ok(bytes) => serde_json::from_slice(&bytes)?,
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => Vec::new(),
            Err(e) => return Err(e.into()),
        };
        list.retain(|d| d.password_fingerprint == password.as_str());
        let devices = Devices {
            path,
            password,
            list: Mutex::new(list),
        };
        devices.save(&devices.lock())?;
        Ok(devices)
    }

    /// Answers the token itself, which is never kept and never shown again. The device starts on
    /// `profile`, so another device switching later does not move it.
    pub(crate) fn issue(&self, name: &str, profile: Option<String>) -> Result<String, StartError> {
        let mut raw = [0u8; 32];
        getrandom::fill(&mut raw)?;
        let token = base64::engine::general_purpose::URL_SAFE_NO_PAD.encode(raw);
        let mut list = self.lock();
        list.push(Device {
            id: uuid::Uuid::new_v4().to_string(),
            name: name.chars().take(80).collect(),
            token_digest: sha256_hex(token.as_bytes()),
            password_fingerprint: self.password.as_str().into(),
            created_at: chrono::Utc::now().to_rfc3339(),
            profile,
        });
        self.save(&list)?;
        Ok(token)
    }

    pub(crate) fn find(&self, token: &str) -> Option<Device> {
        let digest = sha256_hex(token.as_bytes());
        self.lock().iter().find(|d| d.token_digest == digest).cloned()
    }

    pub(crate) fn set_profile(&self, id: &str, profile: &str) -> Result<(), StartError> {
        let mut list = self.lock();
        if let Some(device) = list.iter_mut().find(|d| d.id == id) {
            device.profile = Some(profile.into());
        }
        self.save(&list)
    }

    fn lock(&self) -> std::sync::MutexGuard<'_, Vec<Device>> {
        self.list.lock().unwrap_or_else(|poisoned| poisoned.into_inner())
    }

    /// Written whole and renamed into place, so a crash leaves the old list or the new one.
    fn save(&self, list: &[Device]) -> Result<(), StartError> {
        let next = self.path.with_extension("json.next");
        std::fs::write(&next, serde_json::to_vec_pretty(list)?)?;
        std::fs::rename(&next, &self.path)?;
        Ok(())
    }
}
