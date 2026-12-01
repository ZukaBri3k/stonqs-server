//! The server seen from outside: a real listener on loopback, spoken to over HTTP.

#[path = "../support/mod.rs"]
mod support;

use support::{Client, Folder, start};

#[test]
fn the_version_is_answered_without_a_login() {
    let data = Folder::new("version");
    let server = start(&data.0);
    let answer = Client::to(server.api_addr()).get("/api/version");
    assert_eq!(answer.status, 200);
    assert_eq!(answer.json()["version"], env!("CARGO_PKG_VERSION"));
}

#[test]
fn a_command_without_a_login_is_refused() {
    let data = Folder::new("anonymous");
    let server = start(&data.0);
    let answer = Client::to(server.api_addr()).command("accounts_list", serde_json::json!({}));
    assert_eq!(answer.status, 401);
}

#[test]
fn a_wrong_password_is_refused() {
    let data = Folder::new("wrong");
    let server = start(&data.0);
    let mut client = Client::to(server.api_addr());
    assert_eq!(client.login("not the password").status, 401);
    assert!(client.token.is_none());
}

#[test]
fn the_api_port_hands_a_token_that_opens_the_commands() {
    let data = Folder::new("token");
    let server = start(&data.0);
    let mut client = Client::to(server.api_addr());
    assert_eq!(client.login(support::PASSWORD).status, 200);
    assert!(client.token.is_some(), "the API port answers a token");
    assert!(client.cookie.is_none(), "and sets no cookie");

    let answer = client.command("accounts_list", serde_json::json!({}));
    assert_eq!(answer.status, 200);
    assert!(answer.json()["ok"].is_array(), "{}", answer.body);
}

#[test]
fn a_token_outlives_a_restart_under_the_same_password() {
    let data = Folder::new("restart");
    let token = {
        let server = start(&data.0);
        let mut client = Client::to(server.api_addr());
        client.login(support::PASSWORD);
        client.token.clone().unwrap()
    };
    let server = start(&data.0);
    let mut client = Client::to(server.api_addr());
    client.token = Some(token);
    assert_eq!(client.command("accounts_list", serde_json::json!({})).status, 200);
}

#[test]
fn a_new_password_logs_every_device_out() {
    let data = Folder::new("revoke");
    let token = {
        let server = start(&data.0);
        let mut client = Client::to(server.api_addr());
        client.login(support::PASSWORD);
        client.token.clone().unwrap()
    };
    let server = sq_server::start(support::config(&data.0, "a different password", None)).unwrap();
    let mut client = Client::to(server.api_addr());
    client.token = Some(token);
    assert_eq!(client.command("accounts_list", serde_json::json!({})).status, 401);
}

#[test]
fn guessing_is_slowed_down_after_five_failures() {
    let data = Folder::new("guess");
    let server = start(&data.0);
    let mut client = Client::to(server.api_addr());
    for _ in 0..5 {
        assert_eq!(client.login("guess").status, 401);
    }
    assert_eq!(
        client.login(support::PASSWORD).status,
        429,
        "even the right one waits"
    );
}

fn logged_in(server: &sq_server::Running) -> Client {
    let mut client = Client::to(server.api_addr());
    assert_eq!(client.login(support::PASSWORD).status, 200);
    client
}

#[test]
fn each_device_stays_on_the_profile_it_chose() {
    let data = Folder::new("profiles");
    let registry = sq_app_lib::profiles::Profiles::new(&data.0);
    registry.ensure("Default").unwrap();
    let family = registry.create("Family").unwrap();
    let server = start(&data.0);
    let phone = logged_in(&server);
    let laptop = logged_in(&server);

    let opened = phone.command("profile_open", serde_json::json!({ "id": family.id }));
    assert_eq!(opened.json()["ok"], serde_json::Value::Null, "{}", opened.body);

    let open =
        |client: &Client| client.command("profiles_list", serde_json::json!({})).json()["ok"]["open"].clone();
    assert_eq!(open(&phone), family.id.as_str());
    assert_eq!(open(&laptop), "default", "the other device did not move");
    assert_eq!(phone.get("/api/session").json()["profile"], family.id.as_str());
}

#[test]
fn opening_a_profile_that_does_not_exist_is_an_error() {
    let data = Folder::new("missing-profile");
    let server = start(&data.0);
    let answer = logged_in(&server).command("profile_open", serde_json::json!({ "id": "nope" }));
    assert_eq!(answer.json()["err"]["code"], "not_found");
}

#[test]
fn a_write_is_named_and_refused_in_this_step() {
    let data = Folder::new("write");
    let server = start(&data.0);
    let answer = logged_in(&server).command("account_delete", serde_json::json!({ "id": "x" }));
    assert_eq!(answer.status, 200, "a screen gets an error it can show");
    let err = &answer.json()["err"];
    assert_eq!(err["code"], "internal");
    assert!(
        err["message"]
            .as_str()
            .unwrap()
            .contains("not available on a server")
    );
}

#[test]
fn a_command_nobody_registered_is_not_found() {
    let data = Folder::new("unknown");
    let server = start(&data.0);
    assert_eq!(
        logged_in(&server).command("rm_rf", serde_json::json!({})).status,
        404
    );
}

#[test]
fn no_plugin_is_listed_or_read_on_a_server() {
    let data = Folder::new("plugins");
    let server = start(&data.0);
    let client = logged_in(&server);
    let list = client.command("plugins_list", serde_json::json!({})).json();
    assert_eq!(list["ok"]["plugins"], serde_json::json!([]));
    assert_eq!(list["ok"]["widgets"], serde_json::json!([]));
    let read = client.command("plugin_state_get", serde_json::json!({ "plugin": "com.example" }));
    let message = read.json()["err"]["message"].as_str().unwrap().to_string();
    assert!(message.contains("plugins are off on a server"), "{message}");
}

#[test]
fn a_body_over_the_limit_is_refused() {
    let data = Folder::new("limit");
    let server = start(&data.0);
    let big = format!("{{\"filter\":\"{}\"}}", "x".repeat(5 * 1024 * 1024));
    // A server that stops reading may close before the client finishes sending; either way the
    // command never ran.
    let status = logged_in(&server).post_status("/api/transactions_list", big);
    assert!(matches!(status, None | Some(413)), "{status:?}");
}

#[test]
fn guesses_sent_at_once_are_counted_before_they_are_checked() {
    let data = Folder::new("burst");
    let server = start(&data.0);
    let addr = server.api_addr();
    let burst: Vec<_> = (0..12)
        .map(|_| std::thread::spawn(move || Client::to(addr).login("guess").status))
        .collect();
    let statuses: Vec<u16> = burst.into_iter().map(|t| t.join().unwrap()).collect();
    let checked = statuses.iter().filter(|s| **s == 401).count();
    assert!(checked <= 5, "{checked} guesses were checked: {statuses:?}");
    assert_eq!(Client::to(addr).login(support::PASSWORD).status, 429);
}

#[test]
fn a_profile_folder_copied_in_is_listed() {
    let source = Folder::new("desktop");
    {
        let server = start(&source.0);
        logged_in(&server).command("accounts_list", serde_json::json!({}));
    }
    let data = Folder::new("copied");
    let copied = data.0.join("profiles").join("from-desktop");
    std::fs::create_dir_all(&copied).unwrap();
    for file in std::fs::read_dir(source.0.join("profiles").join("default")).unwrap() {
        let file = file.unwrap();
        std::fs::copy(file.path(), copied.join(file.file_name())).unwrap();
    }
    let server = start(&data.0);
    let list = logged_in(&server)
        .command("profiles_list", serde_json::json!({}))
        .json();
    let ids: Vec<&str> = list["ok"]["profiles"]
        .as_array()
        .unwrap()
        .iter()
        .map(|p| p["id"].as_str().unwrap())
        .collect();
    assert!(ids.contains(&"from-desktop"), "{ids:?}");
}

#[test]
fn a_hash_that_is_not_argon2id_is_refused_at_start() {
    let data = Folder::new("pbkdf2");
    let mut config = support::config(&data.0, support::PASSWORD, None);
    config.password =
        sq_server::config::PasswordSource::Hash("$pbkdf2-sha256$i=1000$c2FsdHNhbHQ$Zm9vYmFyYmF6cXV4".into());
    assert!(sq_server::start(config).is_err());
}
