//! The web port: the built frontend, and the same API behind a cookie the page cannot read.

#[path = "../support/mod.rs"]
mod support;

use support::{Client, Folder, PASSWORD};

fn site() -> Folder {
    let site = Folder::new("site");
    std::fs::write(site.0.join("index.html"), "<!doctype html><title>Stonqs</title>").unwrap();
    std::fs::create_dir_all(site.0.join("assets")).unwrap();
    std::fs::write(site.0.join("assets/app.js"), "console.log(1)").unwrap();
    site
}

#[test]
fn the_web_port_serves_the_frontend_with_a_strict_policy() {
    let (data, site) = (Folder::new("web"), site());
    let server = sq_server::start(support::config(&data.0, PASSWORD, Some(&site.0))).unwrap();
    let client = Client::to(server.web_addr().unwrap());

    let page = client.get("/");
    assert_eq!(page.status, 200);
    assert!(page.body.contains("<title>Stonqs</title>"));
    let policy = page.header("content-security-policy").unwrap();
    assert!(policy.contains("default-src 'self'"), "{policy}");
    assert!(policy.contains("frame-ancestors 'none'"), "{policy}");
    assert_eq!(page.header("x-content-type-options"), Some("nosniff"));

    assert!(client.get("/assets/app.js").body.contains("console.log"));
    assert_eq!(client.get("/assets/missing.js").status, 404);
}

#[test]
fn a_web_login_sets_a_cookie_the_page_cannot_read_and_no_token() {
    let (data, site) = (Folder::new("web-login"), site());
    let server = sq_server::start(support::config(&data.0, PASSWORD, Some(&site.0))).unwrap();
    let mut client = Client::to(server.web_addr().unwrap());

    let answer = client.login(PASSWORD);
    assert_eq!(answer.status, 200);
    assert!(
        answer.json().get("token").is_none(),
        "the page never holds the token"
    );
    let set = answer.header("set-cookie").unwrap();
    for part in ["HttpOnly", "Secure", "SameSite=Strict", "Path=/api"] {
        assert!(set.contains(part), "{set} lacks {part}");
    }
    let answer = client.command("accounts_list", serde_json::json!({}));
    assert!(answer.json()["ok"].is_array(), "{}", answer.body);
}

#[test]
fn without_the_web_the_server_opens_one_port() {
    let data = Folder::new("api-only");
    let server = support::start(&data.0);
    assert!(server.web_addr().is_none());
}
