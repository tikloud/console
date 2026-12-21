//! Persisted provisioning states.

use crate::db::Signup;

/// Marker stored in a Keystone domain description so a retry only adopts a
/// domain created for this exact signup, never another tenant's same-named
/// domain.
pub fn domain_marker(signup: &Signup) -> String {
    format!("tikloud-signup:{}", signup.public_id)
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SignupState {
    Pending,
    DomainCreated,
    UserCreated,
    ProjectCreated,
    RolesAssigned,
    Active,
    Failed,
}

impl SignupState {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Pending => "pending",
            Self::DomainCreated => "domain_created",
            Self::UserCreated => "user_created",
            Self::ProjectCreated => "project_created",
            Self::RolesAssigned => "roles_assigned",
            Self::Active => "active",
            Self::Failed => "failed",
        }
    }

    pub fn parse(value: &str) -> Option<Self> {
        Some(match value {
            "pending" => Self::Pending,
            "domain_created" => Self::DomainCreated,
            "user_created" => Self::UserCreated,
            "project_created" => Self::ProjectCreated,
            "roles_assigned" => Self::RolesAssigned,
            "active" => Self::Active,
            "failed" => Self::Failed,
            _ => return None,
        })
    }

    /// Steps completed before the Keystone user exists require the user's
    /// password again if the original in-memory worker is gone.
    pub fn needs_password(self) -> bool {
        matches!(self, Self::Pending | Self::DomainCreated)
    }
}

pub const COMPENSATION_NONE: &str = "none";
pub const COMPENSATION_IN_PROGRESS: &str = "in_progress";
pub const COMPENSATION_COMPLETE: &str = "complete";

pub const DOMAIN_ROLE: &str = "manager";
pub const PROJECT_ROLE: &str = "member";
