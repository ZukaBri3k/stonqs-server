//! A device's own filter, theme and language on a shared profile (ADR-1003): put in the host
//! before each of its commands, read back after, kept out of what the profile stores.

use serde::{Deserialize, Serialize};
use serde_json::Value;
use sq_app_lib::error::UiResult;
use sq_app_lib::scope::DataScope;
use sq_app_lib::state::AppState;

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub(crate) struct Session {
    /// `None` until the device picks one: the whole portfolio.
    #[serde(default)]
    pub scope: Option<DataScope>,
    /// `UiState::theme`, opaque here as it is to the host.
    #[serde(default)]
    pub theme: Option<Value>,
    #[serde(default)]
    pub language: Option<String>,
}

impl Session {
    /// Before a command: the device's filter in the host, and its own picks taken out of what the
    /// command would store for the profile.
    pub(crate) fn enter(&mut self, state: &AppState, command: &str, args: &mut Value) -> UiResult<()> {
        *state.scope()? = self.scope.clone().unwrap_or_default();
        match command {
            "ui_state_save" => {
                if let Some(ui) = args.get_mut("ui") {
                    let shared = state.settings()?.ui.get("theme").cloned();
                    self.theme = swap(ui, "theme", shared).or(self.theme.take());
                }
            }
            "settings_save" => {
                if let Some(settings) = args.get_mut("settings") {
                    let shared = Some(Value::String(state.settings()?.language.clone()));
                    let own = swap(settings, "language", shared);
                    if let Some(Value::String(language)) = own {
                        self.language = Some(language);
                    }
                }
            }
            _ => {}
        }
        Ok(())
    }

    /// After a command: the filter it may have changed, and the device's picks laid over what it
    /// answers.
    pub(crate) fn leave(&mut self, state: &AppState, command: &str, answer: &mut Value) -> UiResult<()> {
        self.scope = Some(state.scope()?.clone());
        if matches!(command, "settings_get" | "settings_save") {
            if let (Some(theme), Some(ui)) = (&self.theme, answer.get_mut("ui"))
                && let Some(ui) = ui.as_object_mut()
            {
                ui.insert("theme".into(), theme.clone());
            }
            if let (Some(language), Some(settings)) = (&self.language, answer.as_object_mut()) {
                settings.insert("language".into(), Value::String(language.clone()));
            }
        }
        Ok(())
    }
}

/// Puts `shared` at `key` in `object` (or removes the key) and hands back what was there.
fn swap(object: &mut Value, key: &str, shared: Option<Value>) -> Option<Value> {
    let object = object.as_object_mut()?;
    let own = object.remove(key);
    if let Some(shared) = shared {
        object.insert(key.into(), shared);
    }
    own
}
