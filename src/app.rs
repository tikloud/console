use std::sync::Arc;
use std::time::Duration;

use topcoat::{
    Result,
    asset::{AssetBundle, RouterBuilderAssetExt},
    context::{Cx, context},
    cookie::{Cookie, CookieLayer, Cookies, SameSite, cookies},
    router::{Router, RouterBuilder, Slot, error::RouterErrorExt, layout, response::Response},
    session::{self, SessionLifetime, SessionTokenStore},
    tailwind,
    view::{View, view},
};

use crate::auth::AuthProvider;
use crate::config::Config;
use crate::db::Database;
use crate::handlers;
use crate::mail::EmailSender;
use crate::provisioner::{Provisioner, ProvisioningService};
use crate::security::{BotCheck, RateLimiter};
use crate::sessions::{AuthSession, MemorySessionStore, SessionStore};
use crate::util::hex_encode;

const FLASH_COOKIE: &str = "console_flash";

#[derive(Clone)]
pub struct AppState {
    pub config: Arc<Config>,
    pub db: Database,
    pub auth: Arc<dyn AuthProvider>,
    pub provisioner: Arc<dyn Provisioner>,
    pub sessions: Arc<MemorySessionStore>,
    pub rate_limiter: Arc<RateLimiter>,
    pub mailer: Arc<dyn EmailSender>,
    pub bot_check: Arc<dyn BotCheck>,
    pub provisioning: Arc<ProvisioningService>,
}

impl AppState {
    pub async fn current_session(&self, cx: &Cx) -> Result<Option<AuthSession>> {
        let Some(hash) = session::token_hash(cx).await? else {
            return Ok(None);
        };
        Ok(self.sessions.get(&hex_hash(&hash)).await)
    }

    pub async fn require_session(&self, cx: &Cx) -> Result<AuthSession> {
        Ok(self.current_session(cx).await?.ok_or_redirect("/signin")?)
    }
}

pub fn state(cx: &Cx) -> AppState {
    context::<AppState>(cx).clone()
}

pub fn hex_hash(hash: &session::TokenHash) -> String {
    let bytes: Vec<u8> = hash.iter().copied().collect();
    hex_encode(&bytes)
}

pub fn set_flash(cx: &Cx, message: impl Into<String>, cookie_secure: bool) {
    cookies(cx).add(
        Cookie::build((FLASH_COOKIE, message.into()))
            .path("/")
            .http_only(true)
            .secure(cookie_secure)
            .same_site(SameSite::Lax)
            .build(),
    );
}

fn take_flash(cx: &Cx) -> Option<String> {
    let jar = cookies(cx);
    let flash = jar
        .get(FLASH_COOKIE)
        .map(|cookie| cookie.value().to_owned());
    if flash.is_some() {
        jar.remove(Cookie::build((FLASH_COOKIE, "")).path("/").build());
    }
    flash
}

pub fn router(state: AppState) -> RouterBuilder {
    let cookie_secure = state.config.session_cookie_secure;
    Router::builder()
        .with(state)
        .with(SessionLifetime(Duration::from_secs(12 * 3600)))
        .with(SessionTokenStore::new(
            crate::sessions::ConsoleCookieTokenStore::new(cookie_secure),
        ))
        .assets(AssetBundle::load().unwrap())
        .layer(CookieLayer::new())
        .layout(root)
        .route(handlers::home)
        .page(handlers::signin_page)
        .route(handlers::signin_submit)
        .page(handlers::signin_domain_page)
        .route(handlers::signin_domain_submit)
        .route(handlers::signout_submit)
        .page(handlers::proof_page)
        .page(handlers::signup_page)
        .route(handlers::signup_submit)
        .page(handlers::signup_sent_page)
        .page(handlers::verify_email)
        .route(handlers::signup_complete)
        .page(handlers::signup_status_page)
        .route(handlers::signup_resume)
        .page(handlers::domain_new_page)
        .route(handlers::domain_new_submit)
}

#[layout("/")]
async fn root(cx: &Cx, slot: Slot<'_>) -> Result<impl View> {
    let state = state(cx);
    let active = state.current_session(cx).await?;
    let flash = take_flash(cx);
    Ok(view! {
        <!DOCTYPE html>
        <html lang="en">
            <head>
                <meta charset="utf-8">
                <meta name="viewport" content="width=device-width, initial-scale=1">
                <title>"Ti Kloud Console"</title>
                <link rel="stylesheet" href=(tailwind::stylesheet!())>
            </head>
            <body class="min-h-screen bg-background text-foreground">
                <header class="border-b border-border bg-card">
                    <div class="mx-auto flex max-w-5xl items-center gap-4 px-6 py-4">
                        <a class="text-lg font-semibold tracking-tight" href="/">"Ti Kloud Console"</a>
                        <div class="flex-1"></div>
                        if let Some(active) = active {
                            <span class="text-sm text-muted-foreground">(&active.keystone.username)</span>
                            <a class="text-sm underline" href="/proof">"Proof page"</a>
                            <a class="text-sm underline" href="/domains/new">"New domain"</a>
                            <form method="post" action="/signout" class="inline">
                                <input type="hidden" name="_csrf" value=(active.csrf_token.clone())>
                                <button class="text-sm underline" type="submit">"Sign out"</button>
                            </form>
                        } else {
                            <a class="text-sm underline" href="/signin">"Sign in"</a>
                            <a class="text-sm underline" href="/signup">"Sign up"</a>
                        }
                    </div>
                </header>
                <main class="mx-auto max-w-5xl px-6 py-10">
                    if let Some(message) = flash {
                        <div class="mb-6 rounded-lg border border-destructive/40 bg-destructive/10 px-4 py-3 text-sm">
                            (message)
                        </div>
                    }
                    (slot)
                </main>
            </body>
        </html>
    })
}

/// Placeholder to keep the response type referenced while routes use redirects.
#[allow(dead_code)]
fn _response_marker(_: Response) {}
