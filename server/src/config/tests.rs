use super::*;
use std::collections::HashMap;

fn from(vars: &[(&str, &str)]) -> Result<Config, ConfigError> {
    let vars: HashMap<String, String> = vars.iter().map(|(k, v)| (k.to_string(), v.to_string())).collect();
    Config::from_lookup(|name| vars.get(name).cloned())
}

#[test]
fn a_server_without_a_password_does_not_start() {
    assert_eq!(from(&[]).unwrap_err(), ConfigError::NoPassword);
}

#[test]
fn an_empty_password_is_no_password() {
    assert_eq!(
        from(&[("STONQS_PASSWORD", "")]).unwrap_err(),
        ConfigError::NoPassword
    );
}

#[test]
fn both_password_variables_at_once_is_refused() {
    let both = from(&[
        ("STONQS_PASSWORD", "hunter22"),
        ("STONQS_PASSWORD_HASH", "$argon2id$x"),
    ]);
    assert_eq!(both.unwrap_err(), ConfigError::TwoPasswords);
}

#[test]
fn defaults_listen_on_both_ports_over_data() {
    let config = from(&[("STONQS_PASSWORD", "hunter22")]).unwrap();
    assert_eq!(config.password, PasswordSource::Plain("hunter22".into()));
    assert_eq!(config.data_dir, PathBuf::from("/data"));
    assert_eq!(config.api_addr.to_string(), "0.0.0.0:8081");
    assert_eq!(
        config.web.map(|w| w.addr.to_string()),
        Some("0.0.0.0:8080".into())
    );
}

#[test]
fn the_web_port_can_be_switched_off() {
    let config = from(&[("STONQS_PASSWORD_HASH", "$argon2id$x"), ("STONQS_WEB", "false")]).unwrap();
    assert_eq!(config.password, PasswordSource::Hash("$argon2id$x".into()));
    assert!(config.web.is_none());
}

#[test]
fn addresses_and_folders_are_read_from_the_environment() {
    let config = from(&[
        ("STONQS_PASSWORD", "hunter22"),
        ("STONQS_DATA", "/srv/stonqs"),
        ("STONQS_API_ADDR", "127.0.0.1:9001"),
        ("STONQS_WEB_ADDR", "127.0.0.1:9000"),
        ("STONQS_WEB_ROOT", "/srv/web"),
    ])
    .unwrap();
    assert_eq!(config.data_dir, PathBuf::from("/srv/stonqs"));
    assert_eq!(config.api_addr.to_string(), "127.0.0.1:9001");
    let web = config.web.unwrap();
    assert_eq!(web.addr.to_string(), "127.0.0.1:9000");
    assert_eq!(web.root, PathBuf::from("/srv/web"));
}

#[test]
fn an_unreadable_address_names_its_variable() {
    let bad = from(&[("STONQS_PASSWORD", "hunter22"), ("STONQS_API_ADDR", "port 80")]);
    assert_eq!(bad.unwrap_err(), ConfigError::Address("STONQS_API_ADDR".into()));
}
