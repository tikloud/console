mod app;
mod auth;
mod config;
mod db;
mod handlers;
mod mail;
mod provisioner;
mod security;
mod sessions;
mod util;

use std::sync::Arc;

use crate::app::AppState;
use crate::auth::KeystoneAuthProvider;
use crate::config::Config;
use crate::db::Database;
use crate::mail::DevFileEmailSender;
use crate::provisioner::{
    DisabledProvisioner, KeystoneProvisioner, Provisioner, ProvisioningService,
};
use crate::security::{BotCheck, HoneypotBotCheck, RateLimiter};
use crate::sessions::{MemorySessionStore, spawn_sweeper};

#[tokio::main]
async fn main() {
    dotenvy::from_filename(".env.local").ok();
    dotenvy::dotenv().ok();

    let config = Config::from_env();
    let db = match Database::connect(&config.database_url).await {
        Ok(db) => db,
        Err(error) => {
            eprintln!("failed to connect to PostgreSQL: {error}");
            std::process::exit(1);
        }
    };

    if let Err(error) = db.ensure_schema().await {
        eprintln!("failed to initialize PostgreSQL schema: {error:#}");
        std::process::exit(1);
    }

    let auth = Arc::new(KeystoneAuthProvider::new(
        config.keystone_auth_url.clone(),
        config.openstack_region.clone(),
    ));
    let provisioner: Arc<dyn Provisioner> = match &config.provisioner {
        Some(provisioner_config) => {
            match KeystoneProvisioner::new(&config.keystone_auth_url, provisioner_config) {
                Ok(provisioner) => Arc::new(provisioner),
                Err(error) => {
                    eprintln!("invalid provisioning configuration: {}", error.code());
                    std::process::exit(1);
                }
            }
        }
        None => {
            eprintln!(
                "provisioner admin credentials are not configured; sign-up will be unavailable"
            );
            Arc::new(DisabledProvisioner)
        }
    };

    let repo = Arc::new(db.clone());
    let provisioning = Arc::new(ProvisioningService::new(repo, Arc::clone(&provisioner)));
    let sessions = Arc::new(MemorySessionStore::new(config.session_idle_timeout));
    spawn_sweeper(Arc::clone(&sessions), config.session_sweep_interval);

    let state = AppState {
        config: Arc::new(config.clone()),
        db,
        auth,
        provisioner,
        sessions,
        rate_limiter: Arc::new(RateLimiter::new()),
        mailer: Arc::new(DevFileEmailSender::new(config.outbox_dir.clone())),
        bot_check: Arc::new(HoneypotBotCheck::new(config.bot_check_enabled)) as Arc<dyn BotCheck>,
        provisioning,
    };

    // Resume durable provisioning state left by an earlier process.
    if let Err(error) = state.provisioning.recover().await {
        eprintln!("provisioning recovery failed: {error}");
    }

    let router = app::router(state).build();
    if let Err(error) = topcoat::start(router).await {
        eprintln!("server error: {error}");
        std::process::exit(1);
    }
}
