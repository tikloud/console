use std::collections::{HashMap, VecDeque};
use std::sync::Mutex;

use topcoat::{
    context::Cx,
    cookie::{Cookie, Cookies, SameSite, cookies},
};

use crate::sessions::AuthSession;
use crate::util::{constant_time_eq, random_hex, unix_now};

pub const PRE_AUTH_CSRF_COOKIE: &str = "console_csrf";

/// Issues (or reuses) the pre-authentication CSRF token stored in a cookie.
/// Forms echo it in a hidden `_csrf` field and POST handlers compare both.
pub fn pre_auth_token(cx: &Cx, cookie_secure: bool) -> String {
    let jar = cookies(cx);
    if let Some(cookie) = jar.get(PRE_AUTH_CSRF_COOKIE)
        && !cookie.value().is_empty()
    {
        return cookie.value().to_owned();
    }
    let token = random_hex(32);
    jar.add(
        Cookie::build((PRE_AUTH_CSRF_COOKIE, token.clone()))
            .path("/")
            .http_only(true)
            .secure(cookie_secure)
            .same_site(SameSite::Lax)
            .build(),
    );
    token
}

pub fn verify_pre_auth(cx: &Cx, submitted: &str) -> bool {
    cookies(cx)
        .get(PRE_AUTH_CSRF_COOKIE)
        .is_some_and(|cookie| constant_time_eq(cookie.value(), submitted))
}

pub fn verify_session(session: &AuthSession, submitted: &str) -> bool {
    constant_time_eq(&session.csrf_token, submitted)
}

/// Per-key sliding-window limiter. It is intentionally process-local for this
/// single-process milestone.
pub struct RateLimiter {
    hits: Mutex<HashMap<String, VecDeque<i64>>>,
}

impl RateLimiter {
    pub fn new() -> Self {
        Self {
            hits: Mutex::new(HashMap::new()),
        }
    }

    /// Returns `true` when the action is allowed and records it.
    pub fn allow(&self, key: &str, limit: usize, window_secs: i64) -> bool {
        let now = unix_now();
        let cutoff = now - window_secs;
        let mut guard = self.hits.lock().unwrap_or_else(|p| p.into_inner());
        let entry = guard.entry(key.to_owned()).or_default();
        while entry.front().is_some_and(|timestamp| *timestamp <= cutoff) {
            entry.pop_front();
        }
        if entry.len() >= limit {
            return false;
        }
        entry.push_back(now);
        true
    }
}

impl Default for RateLimiter {
    fn default() -> Self {
        Self::new()
    }
}

/// Fields supplied by a sign-up/domain form to the bot check.
pub struct BotCheckFields {
    /// Hidden honeypot field; humans leave it empty.
    pub website: String,
    /// Provider token, unused by the development honeypot.
    pub provider_response: String,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, thiserror::Error)]
#[error("bot check rejected")]
pub struct BotRejected;

pub trait BotCheck: Send + Sync {
    fn verify(&self, fields: &BotCheckFields) -> Result<(), BotRejected>;
}

/// Development bot check: rejects a filled honeypot. Replace this with a real
/// provider (for example Turnstile) before exposing sign-up publicly.
pub struct HoneypotBotCheck {
    enabled: bool,
}

impl HoneypotBotCheck {
    pub fn new(enabled: bool) -> Self {
        Self { enabled }
    }
}

impl BotCheck for HoneypotBotCheck {
    fn verify(&self, fields: &BotCheckFields) -> Result<(), BotRejected> {
        if self.enabled && !fields.website.trim().is_empty() {
            return Err(BotRejected);
        }
        let _ = &fields.provider_response;
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn rate_limit_blocks_after_limit() {
        let limiter = RateLimiter::new();
        assert!(limiter.allow("alice", 2, 60));
        assert!(limiter.allow("alice", 2, 60));
        assert!(!limiter.allow("alice", 2, 60));
        assert!(limiter.allow("bob", 2, 60));
    }

    #[test]
    fn honeypot_rejects_filled_field() {
        let check = HoneypotBotCheck::new(true);
        assert!(
            check
                .verify(&BotCheckFields {
                    website: String::new(),
                    provider_response: String::new()
                })
                .is_ok()
        );
        assert!(
            check
                .verify(&BotCheckFields {
                    website: "https://spam.example".into(),
                    provider_response: String::new()
                })
                .is_err()
        );
    }
}
