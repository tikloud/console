//! Keystone password authentication using the tikloud Rust client.
//!
//! Passwords are used for the single `POST /v3/auth/tokens` request and then
//! dropped. The resulting Keystone token lives only in the server-side
//! in-memory session and never reaches the browser.

use std::sync::Arc;
use std::time::Duration;

use async_trait::async_trait;
use chrono::{DateTime, Utc};
use openstack_core::{CatalogService, Session, SessionConfig, StaticTokenProvider};
use openstack_keystone::Client;
use openstack_keystone::apis::auth_api::{
    self, AuthSlashTokensDeleteParams, AuthSlashTokensGetParams,
};
use openstack_keystone::apis::configuration::Configuration;
use openstack_keystone::auth::{KeystoneAuth, PasswordAuth};
use secrecy::{ExposeSecret, SecretString};
use serde::Deserialize;

use crate::util::is_domain_id;

#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
pub enum AuthError {
    #[error("invalid credentials")]
    InvalidCredentials,
    #[error("authentication service unavailable")]
    Transient,
    #[error("authentication failed")]
    Fatal,
}

/// Credentials for one sign-in request. Not `Debug`.
pub struct SignInCredentials {
    pub username: String,
    pub password: SecretString,
    pub user_domain: String,
    pub project: Option<String>,
    pub project_domain: Option<String>,
}

#[derive(Clone)]
pub struct AuthSessionData {
    pub token: SecretString,
    pub expires_at: DateTime<Utc>,
    pub catalog: Vec<CatalogService>,
    pub user_id: String,
    pub username: String,
    pub user_domain_id: Option<String>,
    pub user_domain_name: Option<String>,
    pub project_id: Option<String>,
    pub project_name: Option<String>,
    pub project_domain_id: Option<String>,
    pub project_domain_name: Option<String>,
    pub roles: Vec<String>,
}

impl AuthSessionData {
    pub fn is_unscoped(&self) -> bool {
        self.project_id.is_none()
    }
}

#[derive(Debug, Clone)]
pub struct ProjectSummary {
    pub id: String,
    pub name: String,
    pub domain_id: Option<String>,
}

#[async_trait]
pub trait AuthProvider: Send + Sync {
    async fn sign_in(&self, credentials: SignInCredentials) -> Result<AuthSessionData, AuthError>;
    async fn list_projects(
        &self,
        session: &AuthSessionData,
    ) -> Result<Vec<ProjectSummary>, AuthError>;
    async fn revoke(&self, token: &SecretString) -> Result<(), AuthError>;
}

pub struct KeystoneAuthProvider {
    auth_url: String,
    identity_base_url: String,
    region: Option<String>,
    http: reqwest::Client,
}

impl KeystoneAuthProvider {
    pub fn new(auth_url: impl Into<String>, region: Option<String>) -> Self {
        let auth_url = auth_url.into().trim_end_matches('/').to_owned();
        let identity_base_url = auth_url
            .strip_suffix("/v3")
            .unwrap_or(&auth_url)
            .trim_end_matches('/')
            .to_owned();
        let http = reqwest::Client::builder()
            .timeout(Duration::from_secs(15))
            .user_agent(concat!("tikloud-console/", env!("CARGO_PKG_VERSION")))
            .build()
            .unwrap_or_else(|_| reqwest::Client::new());
        Self {
            auth_url,
            identity_base_url,
            region,
            http,
        }
    }

    async fn configuration_for(&self, token: &SecretString) -> Result<Configuration, AuthError> {
        let provider = Arc::new(StaticTokenProvider::from_value(
            token.expose_secret().to_owned(),
        ));
        let session = Session::new(provider)
            .map_err(|_| AuthError::Fatal)?
            .with_endpoint("identity", &self.auth_url)
            .map_err(|_| AuthError::Fatal)?;
        Client::new(session)
            .configuration()
            .await
            .map_err(|_| AuthError::Fatal)
    }
}

#[async_trait]
impl AuthProvider for KeystoneAuthProvider {
    async fn sign_in(&self, credentials: SignInCredentials) -> Result<AuthSessionData, AuthError> {
        let username = credentials.username.trim().to_owned();
        let user_domain = credentials.user_domain.trim().to_owned();
        if username.is_empty()
            || credentials.password.expose_secret().is_empty()
            || user_domain.is_empty()
        {
            return Err(AuthError::InvalidCredentials);
        }

        let mut password =
            PasswordAuth::new(&username, credentials.password.expose_secret().to_owned());
        password = if is_domain_id(&user_domain) {
            password.user_domain_id(user_domain.clone())
        } else {
            password.user_domain_name(user_domain.clone())
        };
        password = match credentials
            .project
            .as_deref()
            .map(str::trim)
            .filter(|value| !value.is_empty())
        {
            Some(project) => {
                let project_domain = credentials
                    .project_domain
                    .as_deref()
                    .map(str::trim)
                    .filter(|value| !value.is_empty())
                    .unwrap_or(&user_domain)
                    .to_owned();
                password.project(project.to_owned(), project_domain)
            }
            None => password.unscoped(),
        };

        let authenticator =
            KeystoneAuth::password(&self.auth_url, password).map_err(|_| AuthError::Fatal)?;
        let config = SessionConfig {
            region: self.region.clone(),
            timeout: Some(Duration::from_secs(15)),
            ..SessionConfig::default()
        };
        let session =
            Session::with_config(Arc::new(authenticator), config).map_err(|_| AuthError::Fatal)?;
        let access = session.token().await.map_err(|error| classify(&error))?;
        let token = SecretString::new(access.expose_secret().to_owned().into_boxed_str());

        // The tikloud Keystone client exposes token/expiry/catalog. The proof
        // page also needs the user, scope and role claims from the token body,
        // so validate the newly issued token through the same client.
        let configuration = self.configuration_for(&token).await?;
        let validated = auth_api::auth_slash_tokens_get(
            &configuration,
            AuthSlashTokensGetParams {
                x_subject_token: token.expose_secret().to_owned(),
            },
        )
        .await
        .map_err(classify_keystone_error)?;
        let details = validated.token.ok_or(AuthError::Fatal)?;
        let user = details.user.ok_or(AuthError::Fatal)?;

        let roles = details
            .roles
            .unwrap_or_default()
            .into_iter()
            .filter_map(|role| role.name)
            .collect::<Vec<_>>();
        let project = details.project;
        let user_domain = user.domain;

        Ok(AuthSessionData {
            token,
            expires_at: access.expires_at,
            catalog: access.catalog.clone(),
            user_id: user.id.map(|id| id.to_string()).ok_or(AuthError::Fatal)?,
            username: user.name.unwrap_or(username),
            user_domain_id: user_domain.as_ref().and_then(|domain| domain.id.clone()),
            user_domain_name: user_domain.as_ref().and_then(|domain| domain.name.clone()),
            project_id: project.as_ref().and_then(|project| project.id.clone()),
            project_name: project.as_ref().and_then(|project| project.name.clone()),
            project_domain_id: project
                .as_ref()
                .and_then(|project| project.domain.as_ref())
                .and_then(|domain| domain.id.clone()),
            project_domain_name: project
                .as_ref()
                .and_then(|project| project.domain.as_ref())
                .and_then(|domain| domain.name.clone()),
            roles,
        })
    }

    async fn list_projects(
        &self,
        session: &AuthSessionData,
    ) -> Result<Vec<ProjectSummary>, AuthError> {
        // The generated `auth_slash_projects_get` model in the pinned client
        // expects string enums for `enabled`/`is_domain`, while Keystone sends
        // JSON booleans. Read this endpoint with a tolerant local DTO instead.
        #[derive(Deserialize)]
        struct ProjectsResponse {
            #[serde(default)]
            projects: Vec<ProjectDto>,
        }
        #[derive(Deserialize)]
        struct ProjectDto {
            id: String,
            name: String,
            #[serde(default)]
            domain_id: Option<String>,
            #[serde(default)]
            enabled: Option<bool>,
        }
        let url = format!("{}/v3/auth/projects", self.identity_base_url);
        let response = self
            .http
            .get(url)
            .header("X-Auth-Token", session.token.expose_secret())
            .header("Accept", "application/json")
            .send()
            .await
            .map_err(|_| AuthError::Transient)?;
        let status = response.status();
        if !status.is_success() {
            return Err(match status.as_u16() {
                400 | 401 | 403 | 404 => AuthError::InvalidCredentials,
                408 | 429 | 500..=599 => AuthError::Transient,
                _ => AuthError::Fatal,
            });
        }
        let payload: ProjectsResponse = response.json().await.map_err(|_| AuthError::Fatal)?;
        Ok(payload
            .projects
            .into_iter()
            .filter(|project| project.enabled.unwrap_or(true))
            .map(|project| ProjectSummary {
                id: project.id,
                name: project.name,
                domain_id: project.domain_id,
            })
            .collect())
    }

    async fn revoke(&self, token: &SecretString) -> Result<(), AuthError> {
        let configuration = self.configuration_for(token).await?;
        auth_api::auth_slash_tokens_delete(
            &configuration,
            AuthSlashTokensDeleteParams {
                x_subject_token: token.expose_secret().to_owned(),
            },
        )
        .await
        .map_err(classify_keystone_error)
    }
}

fn classify(error: &openstack_core::Error) -> AuthError {
    match error {
        openstack_core::Error::Api(api) => match api.status.as_u16() {
            400 | 401 | 403 | 404 => AuthError::InvalidCredentials,
            408 | 429 | 500..=599 => AuthError::Transient,
            _ => AuthError::Fatal,
        },
        openstack_core::Error::Http(_) => AuthError::Transient,
        _ => AuthError::Fatal,
    }
}

fn classify_keystone_error<T>(error: openstack_keystone::apis::Error<T>) -> AuthError {
    match error {
        openstack_keystone::apis::Error::ResponseError(content) => match content.status.as_u16() {
            400 | 401 | 403 | 404 => AuthError::InvalidCredentials,
            408 | 429 | 500..=599 => AuthError::Transient,
            _ => AuthError::Fatal,
        },
        openstack_keystone::apis::Error::Reqwest(_) => AuthError::Transient,
        _ => AuthError::Fatal,
    }
}
