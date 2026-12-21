use std::borrow::Cow;
use std::collections::HashMap;
use std::sync::{Arc, RwLock};
use std::time::Duration;

use async_trait::async_trait;
use topcoat::{
    context::Cx,
    cookie::{Cookie, Cookies, SameSite, cookies},
    session::{Token, TokenStore, TokenStoreFuture},
};

use crate::auth::AuthSessionData;
use crate::util::unix_now;

#[derive(Clone)]
pub struct AuthSession {
    pub keystone: AuthSessionData,
    pub csrf_token: String,
    pub created_at: i64,
    pub last_seen: i64,
}

#[async_trait]
pub trait SessionStore: Send + Sync {
    async fn insert(&self, key: String, session: AuthSession);
    async fn get(&self, key: &str) -> Option<AuthSession>;
    async fn remove(&self, key: &str) -> Option<AuthSession>;
    async fn sweep(&self) -> usize;
}

/// In-memory, single-process session storage. Sessions are lost on restart by
/// design; persistence is a later milestone.
pub struct MemorySessionStore {
    sessions: RwLock<HashMap<String, AuthSession>>,
    idle_timeout_secs: i64,
}

impl MemorySessionStore {
    pub fn new(idle_timeout: Duration) -> Self {
        Self {
            sessions: RwLock::new(HashMap::new()),
            idle_timeout_secs: idle_timeout.as_secs().max(1) as i64,
        }
    }

    fn expired(&self, session: &AuthSession, now: i64) -> bool {
        now >= session.keystone.expires_at.timestamp()
            || now.saturating_sub(session.last_seen) > self.idle_timeout_secs
    }

    pub fn get_at(&self, key: &str, now: i64) -> Option<AuthSession> {
        let mut guard = self.sessions.write().unwrap_or_else(|p| p.into_inner());
        let expired = guard
            .get(key)
            .is_some_and(|session| self.expired(session, now));
        if expired {
            guard.remove(key);
            return None;
        }
        let session = guard.get_mut(key)?;
        session.last_seen = now;
        Some(session.clone())
    }

    pub fn sweep_at(&self, now: i64) -> usize {
        let mut guard = self.sessions.write().unwrap_or_else(|p| p.into_inner());
        let before = guard.len();
        guard.retain(|_, session| !self.expired(session, now));
        before - guard.len()
    }

    #[cfg(test)]
    pub fn len(&self) -> usize {
        self.sessions
            .read()
            .unwrap_or_else(|p| p.into_inner())
            .len()
    }

    #[cfg(test)]
    pub fn is_empty(&self) -> bool {
        self.len() == 0
    }
}

#[async_trait]
impl SessionStore for MemorySessionStore {
    async fn insert(&self, key: String, session: AuthSession) {
        self.sessions
            .write()
            .unwrap_or_else(|p| p.into_inner())
            .insert(key, session);
    }

    async fn get(&self, key: &str) -> Option<AuthSession> {
        self.get_at(key, unix_now())
    }

    async fn remove(&self, key: &str) -> Option<AuthSession> {
        self.sessions
            .write()
            .unwrap_or_else(|p| p.into_inner())
            .remove(key)
    }

    async fn sweep(&self) -> usize {
        self.sweep_at(unix_now())
    }
}

/// Periodically removes token-expired and idle-expired sessions.
pub fn spawn_sweeper(store: Arc<MemorySessionStore>, every: Duration) {
    tokio::spawn(async move {
        let mut ticker = tokio::time::interval(every.max(Duration::from_secs(1)));
        ticker.set_missed_tick_behavior(tokio::time::MissedTickBehavior::Delay);
        loop {
            ticker.tick().await;
            let removed = store.sweep().await;
            if removed > 0 {
                eprintln!("session sweep removed {removed} expired session(s)");
            }
        }
    });
}

/// Session cookie transport. Production uses a `__Host-` cookie with `Secure`;
/// local HTTP development uses the same attributes minus `Secure` and the
/// prefix so the cookie can be stored on `http://127.0.0.1`.
pub struct ConsoleCookieTokenStore {
    name: Cow<'static, str>,
    secure: bool,
}

impl ConsoleCookieTokenStore {
    pub fn new(secure: bool) -> Self {
        Self {
            name: if secure {
                Cow::Borrowed("__Host-console_session")
            } else {
                Cow::Borrowed("console_session")
            },
            secure,
        }
    }

    fn base_cookie(&self, value: String) -> Cookie<'static> {
        Cookie::build((self.name.clone().into_owned(), value))
            .path("/")
            .http_only(true)
            .secure(self.secure)
            .same_site(SameSite::Lax)
            .build()
    }
}

impl TokenStore for ConsoleCookieTokenStore {
    fn read<'a>(&'a self, cx: &'a Cx) -> TokenStoreFuture<'a, Option<Token>> {
        Box::pin(async move {
            let Some(cookie) = cookies(cx).get(&self.name) else {
                return Ok(None);
            };
            Ok(Token::decode(cookie.value_trimmed()).ok())
        })
    }

    fn write<'a>(
        &'a self,
        cx: &'a Cx,
        token: Token,
        max_age: Duration,
    ) -> TokenStoreFuture<'a, ()> {
        Box::pin(async move {
            let max_age = topcoat::cookie::time::Duration::try_from(max_age)?;
            let mut cookie = self.base_cookie(token.encode());
            cookie.set_max_age(max_age);
            cookies(cx).add(cookie);
            Ok(())
        })
    }

    fn delete<'a>(&'a self, cx: &'a Cx) -> TokenStoreFuture<'a, ()> {
        Box::pin(async move {
            cookies(cx).remove(self.base_cookie(String::new()));
            Ok(())
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use chrono::{Duration as ChronoDuration, Utc};
    use openstack_core::AccessToken;
    use secrecy::SecretString;

    fn session(expires_in_secs: i64, last_seen: i64) -> AuthSession {
        let expires_at = Utc::now() + ChronoDuration::seconds(expires_in_secs);
        let token = AccessToken::new("secret-token", expires_at, Vec::new());
        AuthSession {
            keystone: AuthSessionData {
                token: SecretString::new(token.expose_secret().to_owned().into_boxed_str()),
                expires_at,
                catalog: Vec::new(),
                user_id: "user-1".into(),
                username: "alice@example.org".into(),
                user_domain_id: Some("domain-1".into()),
                user_domain_name: Some("acme".into()),
                project_id: Some("project-1".into()),
                project_name: Some("default".into()),
                project_domain_id: Some("domain-1".into()),
                project_domain_name: Some("acme".into()),
                roles: vec!["member".into()],
            },
            csrf_token: "csrf".into(),
            created_at: last_seen,
            last_seen,
        }
    }

    #[tokio::test]
    async fn idle_session_is_removed_on_get() {
        let store = MemorySessionStore::new(Duration::from_secs(60));
        let now = unix_now();
        store.insert("k".into(), session(3600, now - 61)).await;
        assert!(store.get_at("k", now).is_none());
        assert!(store.is_empty());
    }

    #[tokio::test]
    async fn keystone_token_expiry_ends_session_even_if_recently_used() {
        let store = MemorySessionStore::new(Duration::from_secs(3600));
        let now = unix_now();
        store.insert("k".into(), session(-1, now)).await;
        assert!(store.get_at("k", now).is_none());
    }

    #[tokio::test]
    async fn sweep_removes_expired_and_keeps_active() {
        let store = MemorySessionStore::new(Duration::from_secs(60));
        let now = unix_now();
        store.insert("old".into(), session(3600, now - 120)).await;
        store.insert("expired".into(), session(-5, now)).await;
        store.insert("live".into(), session(3600, now)).await;
        assert_eq!(store.sweep_at(now), 2);
        assert!(store.get_at("live", now).is_some());
    }
}
