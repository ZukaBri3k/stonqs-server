//! Step 2 of ADR-1001: the commands the browser host's table cannot call — `AppHandle` writes and
//! the network lookups. Imports, the assistant and passwords come with steps 3 and 4.

use serde::Serialize;
use serde::de::DeserializeOwned;
use serde_json::{Value, json};
use sq_app_lib::commands::{
    accounts, alerts, allocation, attributes, corporate_actions, goals, inflation, listings, lookup,
    networth, plans, portfolio, securities, sources, transactions, watchlists,
};
use sq_app_lib::error::UiResult;
use sq_app_lib::state::AppState;
use sq_app_lib::{jobs, scope};
use tauri::test::MockRuntime;
use tauri::{AppHandle, Manager};

pub(crate) type Reply = Result<Value, Value>;

// `arg` and `reply` repeat the browser host's own (`routes.rs`), which are private to that file.

/// Tauri renames a command's snake_case parameters to camelCase on the wire; so does the frontend.
fn arg<T: DeserializeOwned>(args: &Value, name: &str) -> Result<T, Value> {
    let mut camel = String::with_capacity(name.len());
    let mut upper = false;
    for c in name.chars() {
        match (c, upper) {
            ('_', _) => upper = true,
            (c, true) => {
                camel.extend(c.to_uppercase());
                upper = false;
            }
            (c, false) => camel.push(c),
        }
    }
    let value = args.get(&camel).cloned().unwrap_or(Value::Null);
    serde_json::from_value(value)
        .map_err(|e| json!({ "code": "invalid", "message": format!("argument {name}: {e}") }))
}

fn reply<T: Serialize>(result: UiResult<T>) -> Reply {
    match result {
        Ok(value) => serde_json::to_value(value).map_err(|e| Value::String(e.to_string())),
        Err(error) => Err(serde_json::to_value(error).unwrap_or(Value::Null)),
    }
}

macro_rules! writes {
    (
        handle { $($handle:ident :: $h:ident { $($h_arg:ident),* };)* }
        lookups { $($lookup:ident :: $l:ident { $($l_arg:ident),* };)* }
    ) => {
        /// The writes answered here, by their wire name.
        pub(crate) const WRITES: &[&str] = &[$(stringify!($h)),*];

        /// The lookups answered here: network calls that need no device's session.
        pub(crate) const LOOKUPS: &[&str] = &[$(stringify!($l),)* "security_identify"];

        /// `None` when the command is not one of the writes.
        pub(crate) fn answer(app: &AppHandle<MockRuntime>, command: &str, args: &Value) -> Option<Reply> {
            $(
                if command == stringify!($h) {
                    let call = || -> Reply {
                        reply($handle::$h(app.clone(), app.state::<AppState>() $(, arg(args, stringify!($h_arg))?)*))
                    };
                    return Some(call());
                }
            )*
            None
        }

        /// `None` when the command is not one of the lookups.
        pub(crate) fn lookup(app: &AppHandle<MockRuntime>, command: &str, args: &Value) -> Option<Reply> {
            if command == "security_identify" {
                return Some(identify(app, args));
            }
            $(
                if command == stringify!($l) {
                    let call = || -> Reply {
                        let future = $lookup::$l(app.state::<AppState>() $(, arg(args, stringify!($l_arg))?)*);
                        reply(tauri::async_runtime::block_on(future))
                    };
                    return Some(call());
                }
            )*
            None
        }
    };
}

writes! {
    handle {
        portfolio::portfolio_save { input };
        portfolio::setup_portfolio { input };
        accounts::account_save { input };
        accounts::account_delete { id, force };
        accounts::account_group_save { input };
        accounts::account_group_delete { id };
        scope::scope_set { scope };
        attributes::attribute_def_save { input };
        attributes::attribute_def_delete { id };
        securities::security_save { input };
        securities::security_delete { id };
        securities::securities_adopt_source { source };
        corporate_actions::corporate_action_save { input };
        corporate_actions::corporate_action_delete { id };
        alerts::alert_save { input };
        alerts::alert_delete { id };
        alerts::alerts_take_notifications {};
        alerts::security_event_save { input };
        alerts::security_event_delete { id };
        listings::security_set_listing { choice };
        transactions::transaction_save { input };
        transactions::transaction_delete { id };
        transactions::transfer_link { ids };
        inflation::inflation_region_set { region };
        allocation::taxonomy_save { input };
        allocation::taxonomy_delete { id };
        allocation::taxonomy_group_commit { attribute_id, into, name };
        allocation::taxonomy_node_save { input };
        allocation::taxonomy_node_delete { id };
        allocation::classification_save { input };
        allocation::classification_delete { subject_id, node_id };
        allocation::taxonomy_exclude { taxonomy_id, subject_id, excluded };
        allocation::target_save { input };
        allocation::target_delete { id };
        jobs::market_refresh { mode };
        plans::plan_save { input };
        plans::plan_delete { id };
        plans::plan_commit { plan_id, date, drafts };
        goals::goal_save { input };
        goals::goal_delete { id };
        goals::limit_save { input };
        goals::limit_delete { id };
        networth::asset_save { input };
        networth::asset_delete { id };
        networth::asset_value_save { input };
        networth::asset_value_delete { asset_id, date };
        watchlists::watchlist_save { input };
        watchlists::watchlist_delete { id };
    }
    lookups {
        listings::security_listings { id, refresh };
        lookup::security_search { query };
        lookup::security_resolve { query, currency };
        lookup::security_profile { source, symbol };
        sources::market_custom_test { source, symbol, currency };
    }
}

/// `security_identify` is the one lookup that also writes, and so announces it.
fn identify(app: &AppHandle<MockRuntime>, args: &Value) -> Reply {
    let id = arg(args, "id")?;
    reply(tauri::async_runtime::block_on(securities::security_identify(
        app.clone(),
        app.state::<AppState>(),
        id,
    )))
}

/// The browser host's own `others` (state-only writes, and reads of what they change) that step 2
/// opens; its imports, plugin and assistant commands wait for their steps.
pub(crate) const OTHERS: &[&str] = &[
    "alerts_mark_seen",
    "period_save",
    "period_delete",
    "periods_restore",
    "market_refresh_cancel",
    "refresh_status",
    "settings_save",
    "ui_state_save",
    "market_source_switch",
    "market_sources_confirm",
    "market_custom_save",
    "market_custom_delete",
];

/// The writes the desktop host announces to nobody, since one window holds what they change. On a
/// server the other devices hold a copy, and a stale one written back would undo this one.
pub(crate) const SETTINGS: &[&str] = &[
    "settings_save",
    "ui_state_save",
    "period_save",
    "period_delete",
    "periods_restore",
    "market_source_switch",
    "market_sources_confirm",
    "market_custom_save",
    "market_custom_delete",
];
