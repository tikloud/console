pub mod keystone;
mod state;
pub mod worker;

use async_trait::async_trait;
use secrecy::SecretString;

use crate::db::Signup;

pub use keystone::KeystoneProvisioner;
pub use state::{
    COMPENSATION_COMPLETE, COMPENSATION_IN_PROGRESS, COMPENSATION_NONE, DOMAIN_ROLE, PROJECT_ROLE,
    SignupState, domain_marker,
};
pub use worker::{ProvisioningService, reset_failed_signup_for_retry};

/// Typed provisioning failures. `Transient` is retryable; the other variants
/// are permanent for the current signup and trigger reverse compensation.
#[derive(Debug, Clone, thiserror::Error)]
pub enum ProvisionError {
    #[error("conflict: {0}")]
    Conflict(String),
    #[error("not found: {0}")]
    NotFound(String),
    #[error("transient provisioning failure: {0}")]
    Transient(String),
    #[error("fatal provisioning failure: {0}")]
    Fatal(String),
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DomainRecord {
    pub id: String,
    pub description: Option<String>,
}

/// Keystone administration used only by the provisioning worker.
///
/// The admin identity lives inside the implementation and never appears in a
/// session, HTTP response, database row, or log line.
#[async_trait]
pub trait Provisioner: Send + Sync {
    async fn find_domain(&self, name: &str) -> Result<Option<DomainRecord>, ProvisionError>;
    async fn create_domain(
        &self,
        name: &str,
        display_name: &str,
        marker: &str,
    ) -> Result<String, ProvisionError>;
    async fn find_user(
        &self,
        domain_id: &str,
        username: &str,
    ) -> Result<Option<String>, ProvisionError>;
    async fn create_user(
        &self,
        domain_id: &str,
        username: &str,
        password: &SecretString,
    ) -> Result<String, ProvisionError>;
    async fn find_project(
        &self,
        domain_id: &str,
        name: &str,
    ) -> Result<Option<String>, ProvisionError>;
    async fn create_project(&self, domain_id: &str, name: &str) -> Result<String, ProvisionError>;
    async fn assign_domain_role(
        &self,
        domain_id: &str,
        user_id: &str,
        role_name: &str,
    ) -> Result<(), ProvisionError>;
    async fn assign_project_role(
        &self,
        project_id: &str,
        user_id: &str,
        role_name: &str,
    ) -> Result<(), ProvisionError>;
    async fn remove_domain_role(
        &self,
        domain_id: &str,
        user_id: &str,
        role_name: &str,
    ) -> Result<(), ProvisionError>;
    async fn remove_project_role(
        &self,
        project_id: &str,
        user_id: &str,
        role_name: &str,
    ) -> Result<(), ProvisionError>;
    async fn delete_project(&self, project_id: &str) -> Result<(), ProvisionError>;
    async fn delete_user(&self, user_id: &str) -> Result<(), ProvisionError>;
    async fn disable_domain(&self, domain_id: &str) -> Result<(), ProvisionError>;
    async fn delete_domain(&self, domain_id: &str) -> Result<(), ProvisionError>;
}

/// Persistence operations needed by the provisioning worker. Implemented by
/// the Toasty/PostgreSQL database and by an in-memory test double.
#[async_trait]
pub trait SignupRepository: Send + Sync {
    async fn get_signup(&self, id: i64) -> anyhow::Result<Option<Signup>>;
    async fn update_signup(&self, signup: &Signup) -> anyhow::Result<()>;
    async fn list_signups(&self) -> anyhow::Result<Vec<Signup>>;
    async fn ensure_user_domain(&self, signup: &Signup) -> anyhow::Result<()>;
}

#[async_trait]
impl SignupRepository for crate::db::Database {
    async fn get_signup(&self, id: i64) -> anyhow::Result<Option<Signup>> {
        self.signup_by_id(id).await
    }

    async fn update_signup(&self, signup: &Signup) -> anyhow::Result<()> {
        crate::db::Database::update_signup(self, signup).await
    }

    async fn list_signups(&self) -> anyhow::Result<Vec<Signup>> {
        self.all_signups().await
    }

    async fn ensure_user_domain(&self, signup: &Signup) -> anyhow::Result<()> {
        self.ensure_user_domain(signup).await.map(|_| ())
    }
}

/// A provisioner used when no admin credentials are configured. Sign-in still
/// works, but sign-up and domain creation report a clear unavailable state.
pub struct DisabledProvisioner;

#[async_trait]
impl Provisioner for DisabledProvisioner {
    async fn find_domain(&self, _: &str) -> Result<Option<DomainRecord>, ProvisionError> {
        Err(ProvisionError::Fatal("provisioner_unavailable".into()))
    }
    async fn create_domain(&self, _: &str, _: &str, _: &str) -> Result<String, ProvisionError> {
        Err(ProvisionError::Fatal("provisioner_unavailable".into()))
    }
    async fn find_user(&self, _: &str, _: &str) -> Result<Option<String>, ProvisionError> {
        Err(ProvisionError::Fatal("provisioner_unavailable".into()))
    }
    async fn create_user(
        &self,
        _: &str,
        _: &str,
        _: &SecretString,
    ) -> Result<String, ProvisionError> {
        Err(ProvisionError::Fatal("provisioner_unavailable".into()))
    }
    async fn find_project(&self, _: &str, _: &str) -> Result<Option<String>, ProvisionError> {
        Err(ProvisionError::Fatal("provisioner_unavailable".into()))
    }
    async fn create_project(&self, _: &str, _: &str) -> Result<String, ProvisionError> {
        Err(ProvisionError::Fatal("provisioner_unavailable".into()))
    }
    async fn assign_domain_role(&self, _: &str, _: &str, _: &str) -> Result<(), ProvisionError> {
        Err(ProvisionError::Fatal("provisioner_unavailable".into()))
    }
    async fn assign_project_role(&self, _: &str, _: &str, _: &str) -> Result<(), ProvisionError> {
        Err(ProvisionError::Fatal("provisioner_unavailable".into()))
    }
    async fn remove_domain_role(&self, _: &str, _: &str, _: &str) -> Result<(), ProvisionError> {
        Err(ProvisionError::Fatal("provisioner_unavailable".into()))
    }
    async fn remove_project_role(&self, _: &str, _: &str, _: &str) -> Result<(), ProvisionError> {
        Err(ProvisionError::Fatal("provisioner_unavailable".into()))
    }
    async fn delete_project(&self, _: &str) -> Result<(), ProvisionError> {
        Err(ProvisionError::Fatal("provisioner_unavailable".into()))
    }
    async fn delete_user(&self, _: &str) -> Result<(), ProvisionError> {
        Err(ProvisionError::Fatal("provisioner_unavailable".into()))
    }
    async fn disable_domain(&self, _: &str) -> Result<(), ProvisionError> {
        Err(ProvisionError::Fatal("provisioner_unavailable".into()))
    }
    async fn delete_domain(&self, _: &str) -> Result<(), ProvisionError> {
        Err(ProvisionError::Fatal("provisioner_unavailable".into()))
    }
}
