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
use tauri::{App, AppHandle, Listener, Manager, State};
use tokio::sync::broadcast;

/// What the host announced, as the window would have heard it: the event's name and its JSON.
#[derive(Debug, Clone)]
pub(crate) struct Event {
    pub name: &'static str,
    pub payload: String,
}

/// The events a window listens to (`lib/api/events.ts`).
const EVENTS: [&str; 2] = ["data:changed", "market:progress"];

const SCOPE_CHANGED: &str = r#"{"scope":"scope"}"#;

/// Every `DataChangeKind` (`app/src/lib/types/primitives.ts`): what a device that missed events is
/// told, so it refetches everything rather than trusts what it holds.
pub(crate) const EVERYTHING: [&str; 15] = [
    "accounts",
    "assets",
    "ai_chats",
    "alerts",
    "goals",
    "plans",
    "portfolio",
    "quotes",
    "scope",
    "securities",
    "settings",
    "targets",
    "taxonomies",
    "transactions",
    "watchlists",
];

pub(crate) struct Host {
    /// Never used again, only kept alive: the app owns what the handle reaches, and it is not
    /// `Sync`, where the handle is.
    _app: Mutex<App<MockRuntime>>,
    handle: AppHandle<MockRuntime>,
    /// One command at a time: the device's own state is put in the host for each (`session.rs`).
    turn: Mutex<()>,
    events: broadcast::Sender<Event>,
}

impl Host {
    pub(crate) fn handle(&self) -> &AppHandle<MockRuntime> {
        &self.handle
    }

    pub(crate) fn state(&self) -> State<'_, AppState> {
        self.handle.state::<AppState>()
    }

    pub(crate) fn turn(&self) -> std::sync::MutexGuard<'_, ()> {
        self.turn.lock().unwrap_or_else(|poisoned| poisoned.into_inner())
    }

    /// Every device on the profile gets what any device's command announced (ADR-1003).
    pub(crate) fn subscribe(&self) -> broadcast::Receiver<Event> {
        self.events.subscribe()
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

    /// The profile a device is on and its host.
    pub(crate) fn for_device(&self, device: &crate::devices::Device) -> UiResult<(String, Arc<Host>)> {
        let profile = self.profile_for(device.profile.as_deref())?;
        let host = self.get(&profile)?;
        Ok((profile, host))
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
        // A device that falls this far behind misses old progress, not the next change.
        let (events, _) = broadcast::channel(256);
        for name in EVENTS {
            let events = events.clone();
            app.listen_any(name, move |event| {
                // A filter is a device's own; the device that set it refetches by itself.
                if event.payload() == SCOPE_CHANGED {
                    return;
                }
                let _ = events.send(Event {
                    name,
                    payload: event.payload().to_string(),
                });
            });
        }
        let host = Arc::new(Host {
            handle: app.handle().clone(),
            _app: Mutex::new(app),
            turn: Mutex::new(()),
            events,
        });
        open.insert(profile.to_string(), host.clone());
        Ok(host)
    }
}
