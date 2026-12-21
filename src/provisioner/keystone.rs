use std::sync::Arc;
use std::time::Duration;

use async_trait::async_trait;
use openstack_core::TokenProvider;
use openstack_keystone::auth::{KeystoneAuth, PasswordAuth};
use reqwest::{Method, StatusCode};
use secrecy::{ExposeSecret, SecretString};
use serde_json::{Value, json};

use crate::config::ProvisionerConfig;
use crate::provisioner::{DomainRecord, ProvisionError, Provisioner};

/// Keystone admin provisioner.
///
/// Admin credentials are held only by `KeystoneAuth` and refreshed in memory.
/// The token is attached to outbound requests and is never logged or exposed.
pub struct KeystoneProvisioner {
    base_url: String,
    http: reqwest::Client,
    admin_auth: Arc<KeystoneAuth>,
}

impl KeystoneProvisioner {
    pub fn new(auth_url: &str, config: &ProvisionerConfig) -> Result<Self, ProvisionError> {
        let auth_url = auth_url.trim_end_matches('/').to_owned();
        let base_url = auth_url
            .strip_suffix("/v3")
            .unwrap_or(&auth_url)
            .trim_end_matches('/')
            .to_owned();
        let mut credentials = PasswordAuth::new(
            config.username.clone(),
            config.password.expose_secret().to_owned(),
        )
        .user_domain_name(config.user_domain_name.clone());
        credentials = match &config.project_name {
            Some(project) => {
                credentials.project(project.clone(), config.project_domain_name.clone())
            }
            None => credentials.unscoped(),
        };
        let admin_auth = KeystoneAuth::password(&auth_url, credentials)
            .map_err(|_| ProvisionError::Fatal("invalid_provisioner_auth_config".into()))?;
        let http = reqwest::Client::builder()
            .timeout(Duration::from_secs(15))
            .user_agent(concat!("tikloud-console/", env!("CARGO_PKG_VERSION")))
            .build()
            .map_err(|_| ProvisionError::Fatal("http_client_unavailable".into()))?;
        Ok(Self {
            base_url,
            http,
            admin_auth: Arc::new(admin_auth),
        })
    }

    async fn admin_token(&self) -> Result<String, ProvisionError> {
        self.admin_auth
            .token()
            .await
            .map(|token| token.expose_secret().to_owned())
            .map_err(|error| classify_client_error(&error))
    }

    async fn send(
        &self,
        method: Method,
        path: &str,
        body: Option<&Value>,
        query: &[(&str, &str)],
    ) -> Result<Option<Value>, ProvisionError> {
        let token = self.admin_token().await?;
        let url = format!("{}{}", self.base_url, path);
        let mut request = self
            .http
            .request(method.clone(), &url)
            .header("X-Auth-Token", &token)
            .header("Accept", "application/json");
        if let Some(body) = body {
            request = request.json(body);
        }
        if !query.is_empty() {
            request = request.query(query);
        }
        let response = request
            .send()
            .await
            .map_err(|_| ProvisionError::Transient("keystone_unreachable".into()))?;
        let status = response.status();
        let bytes = response
            .bytes()
            .await
            .map_err(|_| ProvisionError::Transient("keystone_response_interrupted".into()))?;
        if status.is_success() {
            if bytes.is_empty() {
                return Ok(None);
            }
            return serde_json::from_slice(&bytes)
                .map(Some)
                .map_err(|_| ProvisionError::Fatal("keystone_invalid_json".into()));
        }
        if status == StatusCode::UNAUTHORIZED {
            self.admin_auth.invalidate(&token).await;
            return Err(ProvisionError::Transient("admin_token_rejected".into()));
        }
        let operation = format!("{method} {path}");
        eprintln!("keystone provisioner operation failed: {operation} -> {status}");
        Err(map_status(status, &operation))
    }

    async fn role_id(&self, name: &str) -> Result<String, ProvisionError> {
        let response = self
            .send(Method::GET, "/v3/roles", None, &[("name", name)])
            .await?;
        let role_id = response
            .as_ref()
            .and_then(|value| value.get("roles"))
            .and_then(Value::as_array)
            .and_then(|roles| roles.first())
            .and_then(|role| role.get("id"))
            .and_then(Value::as_str)
            .map(str::to_owned);
        role_id.ok_or_else(|| ProvisionError::Fatal(format!("keystone_role_missing:{name}")))
    }

    async fn find_named(
        &self,
        path: &str,
        collection: &str,
        query: &[(&str, &str)],
    ) -> Result<Option<String>, ProvisionError> {
        let response = self.send(Method::GET, path, None, query).await?;
        Ok(response
            .as_ref()
            .and_then(|value| value.get(collection))
            .and_then(Value::as_array)
            .and_then(|items| items.first())
            .and_then(|item| item.get("id"))
            .and_then(Value::as_str)
            .map(str::to_owned))
    }

    async fn delete_idempotent(&self, path: &str) -> Result<(), ProvisionError> {
        match self.send(Method::DELETE, path, None, &[]).await {
            Ok(_) | Err(ProvisionError::NotFound(_)) => Ok(()),
            Err(error) => Err(error),
        }
    }
}

fn map_status(status: StatusCode, operation: &str) -> ProvisionError {
    match status {
        StatusCode::CONFLICT => ProvisionError::Conflict(format!("{operation} returned conflict")),
        StatusCode::NOT_FOUND => ProvisionError::NotFound(format!("{operation} not found")),
        StatusCode::TOO_MANY_REQUESTS => {
            ProvisionError::Transient(format!("{operation} rate limited"))
        }
        code if code.is_server_error() => {
            ProvisionError::Transient(format!("{operation} returned {code}"))
        }
        code => ProvisionError::Fatal(format!("{operation} returned {code}")),
    }
}

fn classify_client_error(error: &openstack_core::Error) -> ProvisionError {
    match error {
        openstack_core::Error::Api(api)
            if api.status.as_u16() == 401 || api.status.as_u16() == 403 =>
        {
            ProvisionError::Fatal("admin_authentication_rejected".into())
        }
        openstack_core::Error::Api(api)
            if api.status.is_server_error() || api.status.as_u16() == 429 =>
        {
            ProvisionError::Transient("keystone_authentication_unavailable".into())
        }
        openstack_core::Error::Http(_) => ProvisionError::Transient("keystone_unreachable".into()),
        _ => ProvisionError::Fatal("keystone_authentication_failed".into()),
    }
}

#[async_trait]
impl Provisioner for KeystoneProvisioner {
    async fn find_domain(&self, name: &str) -> Result<Option<DomainRecord>, ProvisionError> {
        let response = self
            .send(Method::GET, "/v3/domains", None, &[("name", name)])
            .await?;
        let Some(domain) = response
            .as_ref()
            .and_then(|value| value.get("domains"))
            .and_then(Value::as_array)
            .and_then(|domains| domains.first())
        else {
            return Ok(None);
        };
        let Some(id) = domain.get("id").and_then(Value::as_str) else {
            return Ok(None);
        };
        Ok(Some(DomainRecord {
            id: id.to_owned(),
            description: domain
                .get("description")
                .and_then(Value::as_str)
                .map(str::to_owned),
        }))
    }

    async fn create_domain(
        &self,
        name: &str,
        display_name: &str,
        marker: &str,
    ) -> Result<String, ProvisionError> {
        let body = json!({
            "domain": {
                "name": name,
                "description": format!("{marker} | {display_name}"),
                "enabled": true
            }
        });
        let response = self
            .send(Method::POST, "/v3/domains", Some(&body), &[])
            .await?;
        extract_id(&response, "domain", "domain")
    }

    async fn find_user(
        &self,
        domain_id: &str,
        username: &str,
    ) -> Result<Option<String>, ProvisionError> {
        self.find_named(
            "/v3/users",
            "users",
            &[("domain_id", domain_id), ("name", username)],
        )
        .await
    }

    async fn create_user(
        &self,
        domain_id: &str,
        username: &str,
        password: &SecretString,
    ) -> Result<String, ProvisionError> {
        let body = json!({
            "user": {
                "name": username,
                "domain_id": domain_id,
                "password": password.expose_secret(),
                "enabled": true
            }
        });
        let response = self
            .send(Method::POST, "/v3/users", Some(&body), &[])
            .await?;
        // The request body contained the password; errors never include it.
        extract_id(&response, "user", "user")
    }

    async fn find_project(
        &self,
        domain_id: &str,
        name: &str,
    ) -> Result<Option<String>, ProvisionError> {
        self.find_named(
            "/v3/projects",
            "projects",
            &[("domain_id", domain_id), ("name", name)],
        )
        .await
    }

    async fn create_project(&self, domain_id: &str, name: &str) -> Result<String, ProvisionError> {
        let body = json!({
            "project": {
                "name": name,
                "domain_id": domain_id,
                "enabled": true
            }
        });
        let response = self
            .send(Method::POST, "/v3/projects", Some(&body), &[])
            .await?;
        extract_id(&response, "project", "project")
    }

    async fn assign_domain_role(
        &self,
        domain_id: &str,
        user_id: &str,
        role_name: &str,
    ) -> Result<(), ProvisionError> {
        let role_id = self.role_id(role_name).await?;
        let path = format!("/v3/domains/{domain_id}/users/{user_id}/roles/{role_id}");
        match self.send(Method::PUT, &path, None, &[]).await {
            Ok(_) | Err(ProvisionError::Conflict(_)) => Ok(()),
            Err(error) => Err(error),
        }
    }

    async fn assign_project_role(
        &self,
        project_id: &str,
        user_id: &str,
        role_name: &str,
    ) -> Result<(), ProvisionError> {
        let role_id = self.role_id(role_name).await?;
        let path = format!("/v3/projects/{project_id}/users/{user_id}/roles/{role_id}");
        match self.send(Method::PUT, &path, None, &[]).await {
            Ok(_) | Err(ProvisionError::Conflict(_)) => Ok(()),
            Err(error) => Err(error),
        }
    }

    async fn remove_domain_role(
        &self,
        domain_id: &str,
        user_id: &str,
        role_name: &str,
    ) -> Result<(), ProvisionError> {
        let role_id = self.role_id(role_name).await?;
        self.delete_idempotent(&format!(
            "/v3/domains/{domain_id}/users/{user_id}/roles/{role_id}"
        ))
        .await
    }

    async fn remove_project_role(
        &self,
        project_id: &str,
        user_id: &str,
        role_name: &str,
    ) -> Result<(), ProvisionError> {
        let role_id = self.role_id(role_name).await?;
        self.delete_idempotent(&format!(
            "/v3/projects/{project_id}/users/{user_id}/roles/{role_id}"
        ))
        .await
    }

    async fn delete_project(&self, project_id: &str) -> Result<(), ProvisionError> {
        self.delete_idempotent(&format!("/v3/projects/{project_id}"))
            .await
    }

    async fn delete_user(&self, user_id: &str) -> Result<(), ProvisionError> {
        self.delete_idempotent(&format!("/v3/users/{user_id}"))
            .await
    }

    async fn disable_domain(&self, domain_id: &str) -> Result<(), ProvisionError> {
        let body = json!({ "domain": { "enabled": false } });
        match self
            .send(
                Method::PATCH,
                &format!("/v3/domains/{domain_id}"),
                Some(&body),
                &[],
            )
            .await
        {
            Ok(_) | Err(ProvisionError::NotFound(_)) => Ok(()),
            Err(error) => Err(error),
        }
    }

    async fn delete_domain(&self, domain_id: &str) -> Result<(), ProvisionError> {
        self.delete_idempotent(&format!("/v3/domains/{domain_id}"))
            .await
    }
}

fn extract_id(response: &Option<Value>, key: &str, label: &str) -> Result<String, ProvisionError> {
    response
        .as_ref()
        .and_then(|value| value.get(key))
        .and_then(|value| value.get("id"))
        .and_then(Value::as_str)
        .map(str::to_owned)
        .ok_or_else(|| ProvisionError::Fatal(format!("keystone_missing_{label}_id")))
}
