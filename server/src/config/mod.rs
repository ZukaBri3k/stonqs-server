//! What the server is told by its environment. Read once at start; nothing here is written back.

use std::net::SocketAddr;
use std::path::PathBuf;

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum PasswordSource {
    Plain(String),
    /// An Argon2id PHC string, for an owner who keeps the plain password out of the environment.
    Hash(String),
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Web {
    pub addr: SocketAddr,
    /// The web build of the frontend (`pnpm build:web`, `app/dist-web`).
    pub root: PathBuf,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Config {
    pub password: PasswordSource,
    /// The desktop's data-directory layout: `profiles.json` and `profiles/<id>/` (ADR-1007).
    pub data_dir: PathBuf,
    pub api_addr: SocketAddr,
    /// `None` when `STONQS_WEB=false`: the web port is not opened at all.
    pub web: Option<Web>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ConfigError {
    NoPassword,
    TwoPasswords,
    Address(String),
}

impl std::fmt::Display for ConfigError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            ConfigError::NoPassword => write!(f, "set STONQS_PASSWORD or STONQS_PASSWORD_HASH"),
            ConfigError::TwoPasswords => write!(f, "set STONQS_PASSWORD or STONQS_PASSWORD_HASH, not both"),
            ConfigError::Address(name) => write!(f, "{name} is not an address such as 0.0.0.0:8080"),
        }
    }
}

impl std::error::Error for ConfigError {}

impl Config {
    pub fn from_env() -> Result<Config, ConfigError> {
        Config::from_lookup(|name| std::env::var(name).ok())
    }

    pub fn from_lookup(get: impl Fn(&str) -> Option<String>) -> Result<Config, ConfigError> {
        let set = |name: &str| get(name).filter(|value| !value.is_empty());
        let password = match (set("STONQS_PASSWORD"), set("STONQS_PASSWORD_HASH")) {
            (Some(_), Some(_)) => return Err(ConfigError::TwoPasswords),
            (Some(plain), None) => PasswordSource::Plain(plain),
            (None, Some(hash)) => PasswordSource::Hash(hash),
            (None, None) => return Err(ConfigError::NoPassword),
        };
        let addr = |name: &str, default: &str| {
            set(name)
                .unwrap_or_else(|| default.into())
                .parse::<SocketAddr>()
                .map_err(|_| ConfigError::Address(name.into()))
        };
        let web = match set("STONQS_WEB").as_deref() {
            Some("false" | "0" | "no" | "off") => None,
            _ => Some(Web {
                addr: addr("STONQS_WEB_ADDR", "0.0.0.0:8080")?,
                root: set("STONQS_WEB_ROOT").map_or_else(|| PathBuf::from("/app/web"), PathBuf::from),
            }),
        };
        Ok(Config {
            password,
            data_dir: set("STONQS_DATA").map_or_else(|| PathBuf::from("/data"), PathBuf::from),
            api_addr: addr("STONQS_API_ADDR", "0.0.0.0:8081")?,
            web,
        })
    }
}

#[cfg(test)]
mod tests;
