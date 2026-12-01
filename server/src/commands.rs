//! Which commands a device may run, and on which profile's host, in the device's own session. A
//! command of a later step is named and refused, so a screen shows its error state.

use crate::devices::{Device, Devices};
use crate::hosts::{Host, Hosts};
use crate::writes;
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
pub(crate) fn run(hosts: &Hosts, devices: &Devices, device: &Device, command: &str, args: Value) -> Outcome {
    if command == "profile_open" {
        let id = args.get("id").and_then(Value::as_str).unwrap_or_default();
        return match hosts.registry().find(id) {
            Ok(profile) => Outcome::OpenProfile(profile.id),
            Err(e) => Outcome::Answer(Err(json!(e))),
        };
    }
    if PLUGIN_READS.contains(&command) || command == "plugin_state_save" {
        return refused(format!("{command}: plugins are off on a server"));
    }
    if command == "plugins_list" {
        return Outcome::Answer(Ok(json!(no_plugins())));
    }
    let routed = routes::READS.contains(&command) || writes::OTHERS.contains(&command);
    let lookup = writes::LOOKUPS.contains(&command);
    if !routed && !lookup && !writes::WRITES.contains(&command) {
        let known =
            routes::ROUTED.contains(&command) || routes::DESKTOP_ONLY.iter().any(|(c, _)| *c == command);
        return if known {
            unavailable(command)
        } else {
            Outcome::Unknown
        };
    }
    let (profile, host) = match hosts.for_device(device) {
        Ok(found) => found,
        Err(e) => return Outcome::Answer(Err(json!(e))),
    };
    // A lookup waits on the network and reads no device's filter, so it does not hold the turn.
    let reply = if lookup {
        writes::lookup(host.handle(), command, &args)
    } else {
        in_turn(&host, devices, &device.id, &profile, command, args, routed)
    };
    match reply {
        Some(reply) => Outcome::Answer(reply),
        None => Outcome::Unknown,
    }
}

/// One command in the device's session on its profile, the session read and written back under
/// the same turn so two of the device's own requests cannot undo each other.
fn in_turn(
    host: &Host,
    devices: &Devices,
    id: &str,
    profile: &str,
    command: &str,
    mut args: Value,
    routed: bool,
) -> Option<writes::Reply> {
    let _turn = host.turn();
    let state = host.state();
    let before = devices.session(id, profile);
    let mut session = before.clone();
    if let Err(e) = session.enter(&state, command, &mut args) {
        return Some(Err(json!(e)));
    }
    let mut reply = if routed {
        routes::answer(&state, command, &args)?
    } else {
        writes::answer(host.handle(), command, &args)?
    };
    if let Ok(answer) = &mut reply {
        if let Err(e) = session.leave(&state, command, answer) {
            return Some(Err(json!(e)));
        }
        // Losing these costs the device a re-pick, not the command its answer.
        if session != before {
            let _ = devices.set_session(id, profile, session);
        }
        if matches!(command, "account_delete" | "account_group_delete")
            && let Some(deleted) = args.get("id").and_then(Value::as_str)
        {
            let _ = devices.forget_scope(profile, deleted);
        }
        if writes::SETTINGS.contains(&command) {
            let _ = sq_app_lib::events::emit_changed(host.handle(), "settings");
        }
    }
    Some(reply)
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
