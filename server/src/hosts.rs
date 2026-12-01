//! One host per profile (ADR-1003). The desktop's `AppState` holds exactly one open profile, so the
//! server keeps one of them per profile any device is on, each inside Tauri's mock app: a command
//! takes a `State`, and only an app hands one out.

use sq_app_lib::error::UiResult;
use sq_app_lib::profiles::Profiles;
use sq_app_lib::state::AppState;
use std::collections::HashMap;
use std::path::PathBuf;
use std::sync::{Arc, Mutex};
use tauri::test::MockRuntime;
use tauri::{App, AppHandle, Manager, State};

pub(crate) struct Host {
    /// Never used again, only kept alive: the app owns what the handle reaches, and it is not
    /// `Sync`, where the handle is.
    _app: Mutex<App<MockRuntime>>,
    handle: AppHandle<MockRuntime>,
}

impl Host {
    pub(crate) fn state(&self) -> State<'_, AppState> {
        self.handle.state::<AppState>()
    }
}

pub(crate) struct Hosts {
    dir: PathBuf,
    registry: Profiles,
    open: Mutex<HashMap<String, Arc<Host>>>,
}

impl Hosts {
    pub(crate) fn new(dir: PathBuf) -> Hosts {
        Hosts {
            registry: Profiles::new(&dir),
            dir,
            open: Mutex::new(HashMap::new()),
        }
    }

    pub(crate) fn registry(&self) -> &Profiles {
        &self.registry
    }

    /// The profile a device is on: its own choice while that profile exists, else the last used.
    pub(crate) fn profile_for(&self, chosen: Option<&str>) -> UiResult<String> {
        if let Some(id) = chosen
            && self.registry.find(id).is_ok()
        {
            return Ok(id.to_string());
        }
        Ok(self.registry.ensure("Default")?.id)
    }

    /// Opened on first use and kept: opening runs migrations and reads the vault, once.
    pub(crate) fn get(&self, profile: &str) -> UiResult<Arc<Host>> {
        let mut open = self.open.lock().unwrap_or_else(|poisoned| poisoned.into_inner());
        if let Some(host) = open.get(profile) {
            return Ok(host.clone());
        }
        let app = tauri::test::mock_app();
        app.manage(AppState::at(&self.dir)?);
        app.state::<AppState>().open_profile(profile)?;
        let host = Arc::new(Host {
            handle: app.handle().clone(),
            _app: Mutex::new(app),
        });
        open.insert(profile.to_string(), host.clone());
        Ok(host)
    }
}
