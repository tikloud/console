use std::path::PathBuf;
use std::time::Duration;

use secrecy::SecretString;

/// Runtime configuration. Secrets are kept in `SecretString`s and this type is
/// deliberately not `Debug`.
#[derive(Clone)]
pub struct Config {
    pub database_url: String,
    pub keystone_auth_url: String,
    pub openstack_region: Option<String>,
    pub public_base_url: String,
    pub session_idle_timeout: Duration,
    pub session_sweep_interval: Duration,
    pub session_cookie_secure: bool,
    pub domain_cap: usize,
    pub outbox_dir: PathBuf,
    pub bot_check_enabled: bool,
    pub provisioner: Option<ProvisionerConfig>,
}

#[derive(Clone)]
pub struct ProvisionerConfig {
    pub username: String,
    pub password: SecretString,
    pub user_domain_name: String,
    pub project_name: Option<String>,
    pub project_domain_name: String,
}

impl Config {
    pub fn from_env() -> Self {
        Self {
            database_url: env_or(
                "CONSOLE_DATABASE_URL",
                "postgres://console:console@127.0.0.1:5432/console",
            ),
            keystone_auth_url: env_or(
                "CONSOLE_KEYSTONE_AUTH_URL",
                "http://127.0.0.1:8080/identity",
            ),
            openstack_region: optional_env("CONSOLE_OPENSTACK_REGION"),
            public_base_url: env_or("CONSOLE_PUBLIC_BASE_URL", "http://127.0.0.1:3000")
                .trim_end_matches('/')
                .to_owned(),
            session_idle_timeout: Duration::from_secs(env_u64(
                "CONSOLE_SESSION_IDLE_SECONDS",
                30 * 60,
            )),
            session_sweep_interval: Duration::from_secs(env_u64(
                "CONSOLE_SESSION_SWEEP_SECONDS",
                60,
            )),
            session_cookie_secure: env_bool("CONSOLE_COOKIE_SECURE", true),
            domain_cap: env_u64("CONSOLE_DOMAIN_CAP", 5) as usize,
            outbox_dir: PathBuf::from(env_or("CONSOLE_DEV_OUTBOX", ".dev/outbox")),
            bot_check_enabled: env_bool("CONSOLE_BOT_CHECK", true),
            provisioner: provisioner_from_env(),
        }
    }
}

fn provisioner_from_env() -> Option<ProvisionerConfig> {
    let username = optional_env("CONSOLE_PROVISIONER_USERNAME")?;
    let password = optional_env("CONSOLE_PROVISIONER_PASSWORD")?;
    Some(ProvisionerConfig {
        username,
        password: SecretString::new(password.into_boxed_str()),
        user_domain_name: env_or("CONSOLE_PROVISIONER_USER_DOMAIN", "Default"),
        project_name: optional_env("CONSOLE_PROVISIONER_PROJECT"),
        project_domain_name: env_or("CONSOLE_PROVISIONER_PROJECT_DOMAIN", "Default"),
    })
}

fn env_or(key: &str, default: &str) -> String {
    std::env::var(key)
        .ok()
        .filter(|value| !value.trim().is_empty())
        .unwrap_or_else(|| default.to_owned())
}

fn optional_env(key: &str) -> Option<String> {
    std::env::var(key)
        .ok()
        .map(|value| value.trim().to_owned())
        .filter(|value| !value.is_empty())
}

fn env_bool(key: &str, default: bool) -> bool {
    match std::env::var(key).ok().as_deref().map(str::trim) {
        Some("1" | "true" | "TRUE" | "yes" | "on") => true,
        Some("0" | "false" | "FALSE" | "no" | "off") => false,
        _ => default,
    }
}

fn env_u64(key: &str, default: u64) -> u64 {
    std::env::var(key)
        .ok()
        .and_then(|value| value.trim().parse().ok())
        .unwrap_or(default)
}
