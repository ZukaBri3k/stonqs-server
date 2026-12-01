//! Step 2 (ADR-1003): every device writes, every device on the profile hears of it, and what is
//! a device's own — its account filter, its theme, its language — stays its own.

#[path = "../support/mod.rs"]
mod support;

use serde_json::{Value, json};
use std::time::Duration;
use support::{Client, Folder, logged_in, start};

/// The `ok` of a command, failing the test with the server's `err` otherwise.
fn ok(client: &Client, command: &str, args: Value) -> Value {
    let answer = client.command(command, args);
    assert_eq!(answer.status, 200, "{command}: {}", answer.body);
    let body = answer.json();
    assert!(body.get("err").is_none(), "{command}: {}", body["err"]);
    body["ok"].clone()
}

fn new_account(client: &Client, name: &str) -> Value {
    let input = json!({
        "id": null, "name": name, "currency": "EUR", "kind": "DEPOSIT",
        "reference_account_id": null, "is_active": true, "opened_at": null
    });
    ok(client, "account_save", json!({ "input": input }))
}

#[test]
fn a_write_on_one_device_is_read_on_another() {
    let data = Folder::new("write-read");
    let server = start(&data.0);
    let (phone, laptop) = (logged_in(&server), logged_in(&server));
    new_account(&phone, "Everyday");
    let accounts = ok(&laptop, "accounts_list", json!({}));
    let names: Vec<&str> = accounts
        .as_array()
        .unwrap()
        .iter()
        .filter_map(|a| a["name"].as_str())
        .collect();
    assert!(names.contains(&"Everyday"), "{names:?}");
}

#[test]
fn a_write_reaches_every_device_on_the_profile_as_an_event() {
    let data = Folder::new("events");
    let server = start(&data.0);
    let (phone, laptop) = (logged_in(&server), logged_in(&server));
    let heard = laptop.events();
    new_account(&phone, "Savings");
    let event = heard
        .recv_timeout(Duration::from_secs(5))
        .expect("an event within 5 s");
    assert!(event.starts_with("data:changed "), "{event}");
    assert!(event.contains("\"accounts\""), "{event}");
}

#[test]
fn each_device_keeps_its_own_account_filter() {
    let data = Folder::new("scope");
    let server = start(&data.0);
    let (phone, laptop) = (logged_in(&server), logged_in(&server));
    let account = new_account(&phone, "Brokerage cash");
    let id = account["id"].as_str().unwrap();

    ok(
        &phone,
        "scope_set",
        json!({ "scope": { "kind": "ACCOUNT", "id": id } }),
    );
    let scope_of = |client: &Client| ok(client, "scope_get", json!({}))["scope"]["kind"].clone();
    assert_eq!(scope_of(&phone), "ACCOUNT");
    assert_eq!(
        scope_of(&laptop),
        "PORTFOLIO",
        "the laptop still sees the whole portfolio"
    );
    assert_eq!(
        scope_of(&phone),
        "ACCOUNT",
        "and the phone kept its own after the laptop's command"
    );
}

#[test]
fn the_theme_and_language_are_the_devices_own_and_the_boards_are_shared() {
    let data = Folder::new("ui");
    let server = start(&data.0);
    let (phone, laptop) = (logged_in(&server), logged_in(&server));

    ok(
        &phone,
        "ui_state_save",
        json!({ "ui": { "theme": "dark", "boards": ["phone's board"] } }),
    );
    let mut settings = ok(&phone, "settings_get", json!({}));
    settings["language"] = json!("ru");
    ok(&phone, "settings_save", json!({ "settings": settings }));

    let phone_sees = ok(&phone, "settings_get", json!({}));
    assert_eq!(phone_sees["ui"]["theme"], "dark");
    assert_eq!(phone_sees["language"], "ru");

    let laptop_sees = ok(&laptop, "settings_get", json!({}));
    assert_eq!(
        laptop_sees["ui"]["boards"],
        json!(["phone's board"]),
        "boards are the profile's"
    );
    assert_ne!(laptop_sees["ui"]["theme"], "dark", "the theme is the phone's");
    assert_ne!(laptop_sees["language"], "ru", "so is the language");
}

#[test]
fn the_assistant_and_imports_wait_for_their_steps() {
    let data = Folder::new("later");
    let server = start(&data.0);
    let client = logged_in(&server);
    for command in [
        "ai_chat_create",
        "import_prices_commit",
        "attributes_import_commit",
    ] {
        let answer = client.command(command, json!({}));
        let message = answer.json()["err"]["message"]
            .as_str()
            .unwrap_or_default()
            .to_string();
        assert!(
            message.contains("not available on a server yet"),
            "{command}: {}",
            answer.body
        );
    }
}

#[test]
fn a_change_to_the_boards_reaches_the_other_devices() {
    let data = Folder::new("settings-event");
    let server = start(&data.0);
    let (phone, laptop) = (logged_in(&server), logged_in(&server));
    let heard = laptop.events();
    ok(&phone, "ui_state_save", json!({ "ui": { "boards": ["new"] } }));
    let event = heard
        .recv_timeout(Duration::from_secs(5))
        .expect("an event within 5 s");
    assert_eq!(event, r#"data:changed {"scope":"settings"}"#);
}

#[test]
fn a_filter_is_not_announced_to_the_other_devices() {
    let data = Folder::new("scope-quiet");
    let server = start(&data.0);
    let (phone, laptop) = (logged_in(&server), logged_in(&server));
    let id = new_account(&phone, "Quiet")["id"].as_str().unwrap().to_string();
    let heard = laptop.events();
    ok(
        &phone,
        "scope_set",
        json!({ "scope": { "kind": "ACCOUNT", "id": id } }),
    );
    new_account(&phone, "Loud");
    let event = heard
        .recv_timeout(Duration::from_secs(5))
        .expect("the account's event");
    assert!(
        event.contains("\"accounts\""),
        "the first event is the account's, not the filter's: {event}"
    );
}

#[test]
fn a_deleted_account_stops_being_another_devices_filter() {
    let data = Folder::new("scope-deleted");
    let server = start(&data.0);
    let (phone, laptop) = (logged_in(&server), logged_in(&server));
    let id = new_account(&phone, "Short-lived")["id"]
        .as_str()
        .unwrap()
        .to_string();
    ok(
        &laptop,
        "scope_set",
        json!({ "scope": { "kind": "ACCOUNT", "id": id } }),
    );
    ok(&phone, "account_delete", json!({ "id": id, "force": true }));
    assert_eq!(ok(&laptop, "scope_get", json!({}))["scope"]["kind"], "PORTFOLIO");
}

#[test]
fn a_filter_belongs_to_the_profile_it_was_set_on() {
    let data = Folder::new("scope-profile");
    let registry = sq_app_lib::profiles::Profiles::new(&data.0);
    registry.ensure("Default").unwrap();
    let family = registry.create("Family").unwrap();
    let server = start(&data.0);
    let phone = logged_in(&server);
    let id = new_account(&phone, "Personal")["id"]
        .as_str()
        .unwrap()
        .to_string();
    ok(
        &phone,
        "scope_set",
        json!({ "scope": { "kind": "ACCOUNT", "id": id } }),
    );
    ok(&phone, "profile_open", json!({ "id": family.id }));
    assert_eq!(ok(&phone, "scope_get", json!({}))["scope"]["kind"], "PORTFOLIO");
    ok(&phone, "profile_open", json!({ "id": "default" }));
    assert_eq!(
        ok(&phone, "scope_get", json!({}))["scope"]["kind"],
        "ACCOUNT",
        "and it is back there"
    );
}
