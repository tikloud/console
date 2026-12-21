//! Toasty models and the PostgreSQL-backed repository.
//!
//! Only identity mapping and provisioning state live here. Passwords and
//! Keystone tokens are never stored in these tables.

use anyhow::Context;
use toasty::Db;

use crate::util::{normalize_email, unix_now};

/// The active initial domain of a PaaS user, resolved server-side for sign-in
/// when the user does not specify a Keystone domain.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DefaultDomain {
    pub keystone_domain_name: String,
    pub keystone_domain_id: String,
}

#[derive(Debug, Clone, toasty::Model)]
pub struct PaasUser {
    #[key]
    #[auto]
    pub id: i64,
    #[unique]
    pub email: String,
    pub created_at: i64,
}

#[derive(Debug, Clone, toasty::Model)]
pub struct EmailVerification {
    #[key]
    #[auto]
    pub id: i64,
    pub email: String,
    pub display_name: String,
    #[unique]
    pub token_hash: String,
    #[unique]
    pub idempotency_key: String,
    pub expires_at: i64,
    pub verified_at: Option<i64>,
    pub consumed_at: Option<i64>,
    pub created_at: i64,
}

#[derive(Debug, Clone, toasty::Model)]
pub struct Signup {
    #[key]
    #[auto]
    pub id: i64,
    #[unique]
    pub public_id: String,
    #[unique]
    pub idempotency_key: String,
    #[index]
    pub user_id: i64,
    /// The normalized email used as the Keystone username in each domain.
    pub username: String,
    pub kind: String,
    pub display_name: String,
    #[unique]
    pub keystone_domain_name: String,
    pub state: String,
    pub domain_id: Option<String>,
    pub keystone_user_id: Option<String>,
    pub project_id: Option<String>,
    pub needs_password: bool,
    pub attempts: i64,
    pub next_attempt_at: Option<i64>,
    pub last_error_code: Option<String>,
    /// `none`, `in_progress`, or `complete`.
    pub compensation_state: String,
    pub created_at: i64,
    pub updated_at: i64,
}

#[derive(Debug, Clone, toasty::Model)]
pub struct UserDomain {
    #[key]
    #[auto]
    pub id: i64,
    #[index]
    pub user_id: i64,
    #[unique]
    pub signup_id: i64,
    #[unique]
    pub keystone_domain_id: String,
    pub keystone_domain_name: String,
    pub keystone_user_id: String,
    pub first_project_id: String,
    pub created_at: i64,
}

#[derive(Clone)]
pub struct Database {
    db: Db,
}

impl Database {
    pub async fn connect(url: &str) -> anyhow::Result<Self> {
        let db = Db::builder()
            .models(toasty::models!(crate::*))
            .connect(url)
            .await
            .context("connect to PostgreSQL with Toasty")?;
        Ok(Self { db })
    }

    /// Development bootstrap: creates/updates the four milestone tables from
    /// the Toasty models. Replace with checked-in migrations for deployment.
    pub async fn ensure_schema(&self) -> anyhow::Result<()> {
        let mut probe = self.db.clone();
        if Signup::all().exec(&mut probe).await.is_ok() {
            return Ok(());
        }
        let db = self.db.clone();
        db.push_schema()
            .await
            .context("apply Toasty schema to PostgreSQL")?;
        Ok(())
    }

    pub async fn create_verification(
        &self,
        email: &str,
        display_name: &str,
        token_hash: &str,
        idempotency_key: &str,
        expires_at: i64,
    ) -> anyhow::Result<EmailVerification> {
        let mut db = self.db.clone();
        let row = toasty::create!(EmailVerification {
            email: email.to_owned(),
            display_name: display_name.to_owned(),
            token_hash: token_hash.to_owned(),
            idempotency_key: idempotency_key.to_owned(),
            expires_at,
            verified_at: None,
            consumed_at: None,
            created_at: unix_now(),
        })
        .exec(&mut db)
        .await?;
        Ok(row)
    }

    pub async fn verification_by_token_hash(
        &self,
        token_hash: &str,
    ) -> anyhow::Result<Option<EmailVerification>> {
        let mut db = self.db.clone();
        let rows = EmailVerification::all()
            .filter(
                EmailVerification::fields()
                    .token_hash()
                    .eq(token_hash.to_owned()),
            )
            .exec(&mut db)
            .await?;
        Ok(rows.into_iter().next())
    }

    pub async fn update_verification(
        &self,
        verification: &EmailVerification,
    ) -> anyhow::Result<()> {
        let mut db = self.db.clone();
        let mut row = verification.clone();
        toasty::update!(row {
            verified_at: row.verified_at,
            consumed_at: row.consumed_at,
        })
        .exec(&mut db)
        .await?;
        Ok(())
    }

    pub async fn user_by_email(&self, email: &str) -> anyhow::Result<Option<PaasUser>> {
        let mut db = self.db.clone();
        let rows = PaasUser::all()
            .filter(PaasUser::fields().email().eq(email.to_owned()))
            .exec(&mut db)
            .await?;
        Ok(rows.into_iter().next())
    }

    pub async fn find_or_create_user(&self, email: &str) -> anyhow::Result<PaasUser> {
        if let Some(user) = self.user_by_email(email).await? {
            return Ok(user);
        }
        let mut db = self.db.clone();
        match toasty::create!(PaasUser {
            email: email.to_owned(),
            created_at: unix_now(),
        })
        .exec(&mut db)
        .await
        {
            Ok(user) => Ok(user),
            Err(error) => {
                // A concurrent completion may have inserted the same email.
                if let Some(user) = self.user_by_email(email).await? {
                    Ok(user)
                } else {
                    Err(error.into())
                }
            }
        }
    }

    pub async fn create_signup(&self, signup: &Signup) -> anyhow::Result<Signup> {
        let mut db = self.db.clone();
        let row = toasty::create!(Signup {
            public_id: signup.public_id.clone(),
            idempotency_key: signup.idempotency_key.clone(),
            user_id: signup.user_id,
            username: signup.username.clone(),
            kind: signup.kind.clone(),
            display_name: signup.display_name.clone(),
            keystone_domain_name: signup.keystone_domain_name.clone(),
            state: signup.state.clone(),
            domain_id: None,
            keystone_user_id: None,
            project_id: None,
            needs_password: signup.needs_password,
            attempts: 0,
            next_attempt_at: None,
            last_error_code: None,
            compensation_state: "none".to_owned(),
            created_at: signup.created_at,
            updated_at: signup.updated_at,
        })
        .exec(&mut db)
        .await?;
        Ok(row)
    }

    pub async fn signup_by_id(&self, id: i64) -> anyhow::Result<Option<Signup>> {
        let mut db = self.db.clone();
        let rows = Signup::all()
            .filter(Signup::fields().id().eq(id))
            .exec(&mut db)
            .await?;
        Ok(rows.into_iter().next())
    }

    pub async fn signup_by_public_id(&self, public_id: &str) -> anyhow::Result<Option<Signup>> {
        let mut db = self.db.clone();
        let rows = Signup::all()
            .filter(Signup::fields().public_id().eq(public_id.to_owned()))
            .exec(&mut db)
            .await?;
        Ok(rows.into_iter().next())
    }

    pub async fn signup_by_idempotency_key(
        &self,
        idempotency_key: &str,
    ) -> anyhow::Result<Option<Signup>> {
        let mut db = self.db.clone();
        let rows = Signup::all()
            .filter(
                Signup::fields()
                    .idempotency_key()
                    .eq(idempotency_key.to_owned()),
            )
            .exec(&mut db)
            .await?;
        Ok(rows.into_iter().next())
    }

    pub async fn signups_for_user(&self, user_id: i64) -> anyhow::Result<Vec<Signup>> {
        let mut db = self.db.clone();
        let rows = Signup::all()
            .filter(Signup::fields().user_id().eq(user_id))
            .exec(&mut db)
            .await?;
        Ok(rows)
    }

    pub async fn all_signups(&self) -> anyhow::Result<Vec<Signup>> {
        let mut db = self.db.clone();
        Ok(Signup::all().exec(&mut db).await?)
    }

    pub async fn update_signup(&self, signup: &Signup) -> anyhow::Result<()> {
        let mut db = self.db.clone();
        let mut row = signup.clone();
        toasty::update!(row {
            state: row.state.clone(),
            domain_id: row.domain_id.clone(),
            keystone_user_id: row.keystone_user_id.clone(),
            project_id: row.project_id.clone(),
            needs_password: row.needs_password,
            attempts: row.attempts,
            next_attempt_at: row.next_attempt_at,
            last_error_code: row.last_error_code.clone(),
            compensation_state: row.compensation_state.clone(),
            updated_at: row.updated_at,
        })
        .exec(&mut db)
        .await?;
        Ok(())
    }

    pub async fn user_domains(&self, user_id: i64) -> anyhow::Result<Vec<UserDomain>> {
        let mut db = self.db.clone();
        let rows = UserDomain::all()
            .filter(UserDomain::fields().user_id().eq(user_id))
            .exec(&mut db)
            .await?;
        Ok(rows)
    }

    pub async fn domain_by_signup(&self, signup_id: i64) -> anyhow::Result<Option<UserDomain>> {
        let mut db = self.db.clone();
        let rows = UserDomain::all()
            .filter(UserDomain::fields().signup_id().eq(signup_id))
            .exec(&mut db)
            .await?;
        Ok(rows.into_iter().next())
    }

    pub async fn domain_by_keystone_id(
        &self,
        keystone_domain_id: &str,
    ) -> anyhow::Result<Option<UserDomain>> {
        let mut db = self.db.clone();
        let rows = UserDomain::all()
            .filter(
                UserDomain::fields()
                    .keystone_domain_id()
                    .eq(keystone_domain_id.to_owned()),
            )
            .exec(&mut db)
            .await?;
        Ok(rows.into_iter().next())
    }

    pub async fn ensure_user_domain(&self, signup: &Signup) -> anyhow::Result<UserDomain> {
        if let Some(domain) = self.domain_by_signup(signup.id).await? {
            return Ok(domain);
        }
        let (Some(domain_id), Some(user_id), Some(project_id)) = (
            signup.domain_id.clone(),
            signup.keystone_user_id.clone(),
            signup.project_id.clone(),
        ) else {
            anyhow::bail!("cannot create user_domain mapping before provisioning IDs exist");
        };
        let mut db = self.db.clone();
        match toasty::create!(UserDomain {
            user_id: signup.user_id,
            signup_id: signup.id,
            keystone_domain_id: domain_id.clone(),
            keystone_domain_name: signup.keystone_domain_name.clone(),
            keystone_user_id: user_id,
            first_project_id: project_id,
            created_at: unix_now(),
        })
        .exec(&mut db)
        .await
        {
            Ok(domain) => Ok(domain),
            Err(error) => {
                if let Some(domain) = self.domain_by_keystone_id(&domain_id).await? {
                    Ok(domain)
                } else {
                    Err(error.into())
                }
            }
        }
    }

    /// Resolve the active initial domain for an email address. Additional
    /// domains, pending/failed signups and unknown emails yield `None`.
    pub async fn default_domain_for_email(
        &self,
        email: &str,
    ) -> anyhow::Result<Option<DefaultDomain>> {
        let email = normalize_email(email);
        let Some(user) = self.user_by_email(&email).await? else {
            return Ok(None);
        };
        let signups = self.signups_for_user(user.id).await?;
        let Some(signup) = pick_default_signup(&signups, user.id) else {
            return Ok(None);
        };
        let Some(mapping) = self.domain_by_signup(signup.id).await? else {
            return Ok(None);
        };
        Ok(Some(DefaultDomain {
            keystone_domain_name: mapping.keystone_domain_name,
            keystone_domain_id: mapping.keystone_domain_id,
        }))
    }

    /// Domains already created plus in-flight signups that could still create one.
    pub async fn domain_usage(&self, user_id: i64) -> anyhow::Result<usize> {
        let owned = self.user_domains(user_id).await?.len();
        let pending = self
            .signups_for_user(user_id)
            .await?
            .into_iter()
            .filter(|signup| {
                !matches!(signup.state.as_str(), "active" | "failed")
                    && signup.compensation_state == "none"
            })
            .count();
        Ok(owned + pending)
    }
}

/// Pick the active initial signup. Prefer the explicit default-domain
/// reservation when legacy initial signups also exist, then the earliest row.
fn pick_default_signup(signups: &[Signup], user_id: i64) -> Option<&Signup> {
    let default_key = format!("default-domain:{user_id}");
    signups
        .iter()
        .filter(|signup| signup.kind == "initial" && signup.state == "active")
        .min_by_key(|signup| (signup.idempotency_key != default_key, signup.id))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn signup(id: i64, kind: &str, state: &str, idempotency_key: &str) -> Signup {
        Signup {
            id,
            public_id: format!("public-{id}"),
            idempotency_key: idempotency_key.to_owned(),
            user_id: 7,
            username: "alice@example.org".into(),
            kind: kind.into(),
            display_name: "alice".into(),
            keystone_domain_name: format!("alice-{id}"),
            state: state.into(),
            domain_id: None,
            keystone_user_id: None,
            project_id: None,
            needs_password: false,
            attempts: 0,
            next_attempt_at: None,
            last_error_code: None,
            compensation_state: "none".into(),
            created_at: 0,
            updated_at: 0,
        }
    }

    #[test]
    fn picks_only_an_active_initial_signup() {
        let rows = vec![
            signup(1, "additional", "active", "additional:1"),
            signup(2, "initial", "failed", "default-domain:7"),
            signup(3, "initial", "pending", "old-pending"),
            signup(4, "initial", "active", "default-domain:7"),
            signup(5, "initial", "active", "signup:legacy"),
        ];
        let picked = pick_default_signup(&rows, 7).unwrap();
        assert_eq!(picked.id, 4);
        assert_eq!(picked.idempotency_key, "default-domain:7");
    }

    #[test]
    fn supports_legacy_active_initial_signup_and_ignores_others() {
        let rows = vec![
            signup(1, "additional", "active", "additional:1"),
            signup(2, "initial", "active", "signup:legacy"),
        ];
        assert_eq!(pick_default_signup(&rows, 7).unwrap().id, 2);
        let non_active = vec![signup(3, "initial", "failed", "default-domain:7")];
        assert!(pick_default_signup(&non_active, 7).is_none());
    }
}
