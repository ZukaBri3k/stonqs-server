//! Which commands a device may run, and on which profile's host. Step 1 of ADR-1001 answers reads
//! only; every other command is named and refused, so a screen shows its error state.

use crate::devices::Device;
use crate::hosts::Hosts;
use serde_json::{Value, json};
use sq_app_lib::commands::plugins::PluginList;
use sq_app_lib::error::UiError;

// The browser host's table of the host's commands, kept current by upstream and checked against
// `generate_handler!` by `app/src-tauri/tests/browser_host.rs`; the server reuses it as it is.
#[allow(
    dead_code,
    reason = "the browser host's table carries lists the server does not read"
)]
#[path = "../../app/src-tauri/examples/browser_host/routes.rs"]
mod routes;

/// A plugin is a stranger's code, and none runs on a server (ADR-1005).
const PLUGIN_READS: &[&str] = &[
    "plugin_theme_css",
    "plugin_taxonomy_csv",
    "plugin_reads",
    "plugin_state_get",
];

pub(crate) enum Outcome {
    /// `{ ok }` or `{ err }`, as Tauri's IPC would have answered.
    Answer(Result<Value, Value>),
    /// The device chose another profile: the server records it, the frontend reloads.
    OpenProfile(String),
    Unknown,
}

fn refused(message: String) -> Outcome {
    Outcome::Answer(Err(
        serde_json::to_value(UiError::internal(message)).unwrap_or(Value::Null)
    ))
}

/// A write or a desktop-only command, until the step that brings it (issues #2 to #5).
fn unavailable(command: &str) -> Outcome {
    refused(format!("{command} is not available on a server yet"))
}

/// Runs on a blocking thread: the command functions are synchronous and take the store's lock.
pub(crate) fn run(hosts: &Hosts, device: &Device, command: &str, args: &Value) -> Outcome {
    if command == "profile_open" {
        let id = args.get("id").and_then(Value::as_str).unwrap_or_default();
        return match hosts.registry().find(id) {
            Ok(profile) => Outcome::OpenProfile(profile.id),
            Err(e) => Outcome::Answer(Err(json!(e))),
        };
    }
    if PLUGIN_READS.contains(&command) {
        return refused(format!("{command}: plugins are off on a server"));
    }
    if command == "plugins_list" {
        return Outcome::Answer(Ok(json!(no_plugins())));
    }
    if !routes::READS.contains(&command) {
        let known =
            routes::ROUTED.contains(&command) || routes::DESKTOP_ONLY.iter().any(|(c, _)| *c == command);
        return if known {
            unavailable(command)
        } else {
            Outcome::Unknown
        };
    }
    let host = match hosts
        .profile_for(device.profile.as_deref())
        .and_then(|profile| hosts.get(&profile))
    {
        Ok(host) => host,
        Err(e) => return Outcome::Answer(Err(json!(e))),
    };
    match routes::answer(&host.state(), command, args) {
        Some(reply) => Outcome::Answer(reply),
        None => Outcome::Unknown,
    }
}

/// Built field by field, so a list upstream extends fails to compile here instead of leaking.
fn no_plugins() -> PluginList {
    PluginList {
        plugins: vec![],
        themes: vec![],
        taxonomy_sets: vec![],
        writers: vec![],
        widgets: vec![],
        screens: vec![],
        tools: vec![],
        api: sq_app_lib::plugins::API,
    }
}
