use std::sync::Arc;
use std::time::Duration;

use secrecy::SecretString;

use crate::db::Signup;
use crate::provisioner::{
    COMPENSATION_COMPLETE, COMPENSATION_IN_PROGRESS, COMPENSATION_NONE, DOMAIN_ROLE, DomainRecord,
    PROJECT_ROLE, ProvisionError, Provisioner, SignupRepository, SignupState, domain_marker,
};
use crate::util::{default_project_name, unix_now};

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum AdvanceOutcome {
    Active,
    NeedsPassword,
    RetryLater,
    Failed,
    CleanupPending,
}

/// Drives a signup through Keystone provisioning. Each completed step and
/// external ID is persisted before moving on, so a later run resumes at the
/// first incomplete step instead of recreating resources.
pub struct ProvisioningService {
    repo: Arc<dyn SignupRepository>,
    provisioner: Arc<dyn Provisioner>,
    retry_base: Duration,
    max_background_attempts: u32,
}

impl ProvisioningService {
    pub fn new(repo: Arc<dyn SignupRepository>, provisioner: Arc<dyn Provisioner>) -> Self {
        Self {
            repo,
            provisioner,
            retry_base: Duration::from_millis(500),
            max_background_attempts: 6,
        }
    }

    #[cfg(test)]
    pub(crate) fn with_retry_base(mut self, retry_base: Duration) -> Self {
        self.retry_base = retry_base;
        self
    }

    fn state(signup: &Signup) -> SignupState {
        SignupState::parse(&signup.state).unwrap_or(SignupState::Failed)
    }

    async fn save(&self, signup: &mut Signup) -> anyhow::Result<()> {
        signup.updated_at = unix_now();
        self.repo.update_signup(signup).await
    }

    /// Run one pass. `password` is only required until the Keystone user has
    /// been created; pass `None` when resuming after that step.
    pub async fn advance(
        &self,
        id: i64,
        password: Option<&SecretString>,
    ) -> anyhow::Result<AdvanceOutcome> {
        let Some(mut signup) = self.repo.get_signup(id).await? else {
            return Ok(AdvanceOutcome::Failed);
        };

        if signup.state == SignupState::Failed.as_str() {
            if signup.compensation_state == COMPENSATION_COMPLETE {
                return Ok(AdvanceOutcome::Failed);
            }
            return self.compensate(&mut signup).await;
        }
        if signup.state == SignupState::Active.as_str() {
            return Ok(AdvanceOutcome::Active);
        }

        if Self::state(&signup) == SignupState::Pending {
            match self.ensure_domain(&mut signup).await {
                Ok(()) => {}
                Err(error) => return self.handle_step_failure(&mut signup, error).await,
            }
            if Self::state(&signup) == SignupState::DomainCreated {
                signup.needs_password = true;
                self.save(&mut signup).await?;
            }
        }

        if Self::state(&signup) == SignupState::DomainCreated {
            let Some(password) = password else {
                signup.needs_password = true;
                self.save(&mut signup).await?;
                return Ok(AdvanceOutcome::NeedsPassword);
            };
            match self.ensure_user(&mut signup, password).await {
                Ok(()) => {
                    signup.needs_password = false;
                }
                Err(error) => return self.handle_step_failure(&mut signup, error).await,
            }
            self.save(&mut signup).await?;
        }

        if Self::state(&signup) == SignupState::UserCreated {
            match self.ensure_project(&mut signup).await {
                Ok(()) => {}
                Err(error) => return self.handle_step_failure(&mut signup, error).await,
            }
            self.save(&mut signup).await?;
        }

        if Self::state(&signup) == SignupState::ProjectCreated {
            match self.ensure_roles(&mut signup).await {
                Ok(()) => {}
                Err(error) => return self.handle_step_failure(&mut signup, error).await,
            }
            self.save(&mut signup).await?;
        }

        if Self::state(&signup) == SignupState::RolesAssigned {
            if let Err(error) = self.repo.ensure_user_domain(&signup).await {
                return self
                    .handle_step_failure(
                        &mut signup,
                        ProvisionError::Transient(format!("mapping: {error}")),
                    )
                    .await;
            }
            signup.state = SignupState::Active.as_str().to_owned();
            signup.needs_password = false;
            signup.last_error_code = None;
            signup.next_attempt_at = None;
            self.save(&mut signup).await?;
            return Ok(AdvanceOutcome::Active);
        }

        Ok(AdvanceOutcome::Active)
    }

    async fn ensure_domain(&self, signup: &mut Signup) -> Result<(), ProvisionError> {
        if signup.domain_id.is_some() {
            signup.state = SignupState::DomainCreated.as_str().to_owned();
            return Ok(());
        }
        let name = signup.keystone_domain_name.clone();
        let marker = domain_marker(signup);
        if let Some(existing) = self.provisioner.find_domain(&name).await? {
            if !domain_is_owned_by(&existing, &marker) {
                // Names have no random suffix, so an existing same-named domain
                // may belong to another tenant. Never adopt it.
                return Err(ProvisionError::Conflict("domain_name_taken".into()));
            }
            signup.domain_id = Some(existing.id);
            signup.state = SignupState::DomainCreated.as_str().to_owned();
            return Ok(());
        }
        match self
            .provisioner
            .create_domain(&name, &signup.display_name, &marker)
            .await
        {
            Ok(id) => {
                signup.domain_id = Some(id);
                signup.state = SignupState::DomainCreated.as_str().to_owned();
                Ok(())
            }
            Err(ProvisionError::Conflict(message)) => {
                // A retry may race with an earlier successful create; adopt
                // only when the domain carries this signup's marker.
                if let Some(existing) = self.provisioner.find_domain(&name).await?
                    && domain_is_owned_by(&existing, &marker)
                {
                    signup.domain_id = Some(existing.id);
                    signup.state = SignupState::DomainCreated.as_str().to_owned();
                    Ok(())
                } else {
                    Err(ProvisionError::Conflict(message))
                }
            }
            Err(error) => Err(error),
        }
    }

    async fn ensure_user(
        &self,
        signup: &mut Signup,
        password: &SecretString,
    ) -> Result<(), ProvisionError> {
        if signup.keystone_user_id.is_some() {
            signup.state = SignupState::UserCreated.as_str().to_owned();
            return Ok(());
        }
        let domain_id = signup
            .domain_id
            .clone()
            .ok_or_else(|| ProvisionError::Fatal("missing_domain_id".into()))?;
        let username = signup.username.clone();
        if let Some(existing) = self.provisioner.find_user(&domain_id, &username).await? {
            signup.keystone_user_id = Some(existing);
            signup.state = SignupState::UserCreated.as_str().to_owned();
            return Ok(());
        }
        match self
            .provisioner
            .create_user(&domain_id, &username, password)
            .await
        {
            Ok(id) => {
                signup.keystone_user_id = Some(id);
                signup.state = SignupState::UserCreated.as_str().to_owned();
                Ok(())
            }
            Err(ProvisionError::Conflict(message)) => {
                if let Some(existing) = self.provisioner.find_user(&domain_id, &username).await? {
                    signup.keystone_user_id = Some(existing);
                    signup.state = SignupState::UserCreated.as_str().to_owned();
                    Ok(())
                } else {
                    Err(ProvisionError::Conflict(message))
                }
            }
            Err(error) => Err(error),
        }
    }

    async fn ensure_project(&self, signup: &mut Signup) -> Result<(), ProvisionError> {
        if signup.project_id.is_some() {
            signup.state = SignupState::ProjectCreated.as_str().to_owned();
            return Ok(());
        }
        let domain_id = signup
            .domain_id
            .clone()
            .ok_or_else(|| ProvisionError::Fatal("missing_domain_id".into()))?;
        // Derive the project from the same display name as the domain: for the
        // initial domain that is the email local part, for an additional domain
        // it is the user-entered domain display name.
        let project_name = default_project_name(&signup.display_name);
        if let Some(existing) = self
            .provisioner
            .find_project(&domain_id, &project_name)
            .await?
        {
            signup.project_id = Some(existing);
            signup.state = SignupState::ProjectCreated.as_str().to_owned();
            return Ok(());
        }
        match self
            .provisioner
            .create_project(&domain_id, &project_name)
            .await
        {
            Ok(id) => {
                signup.project_id = Some(id);
                signup.state = SignupState::ProjectCreated.as_str().to_owned();
                Ok(())
            }
            Err(ProvisionError::Conflict(message)) => {
                if let Some(existing) = self
                    .provisioner
                    .find_project(&domain_id, &project_name)
                    .await?
                {
                    signup.project_id = Some(existing);
                    signup.state = SignupState::ProjectCreated.as_str().to_owned();
                    Ok(())
                } else {
                    Err(ProvisionError::Conflict(message))
                }
            }
            Err(error) => Err(error),
        }
    }

    async fn ensure_roles(&self, signup: &mut Signup) -> Result<(), ProvisionError> {
        let domain_id = signup
            .domain_id
            .clone()
            .ok_or_else(|| ProvisionError::Fatal("missing_domain_id".into()))?;
        let user_id = signup
            .keystone_user_id
            .clone()
            .ok_or_else(|| ProvisionError::Fatal("missing_user_id".into()))?;
        let project_id = signup
            .project_id
            .clone()
            .ok_or_else(|| ProvisionError::Fatal("missing_project_id".into()))?;
        self.provisioner
            .assign_domain_role(&domain_id, &user_id, DOMAIN_ROLE)
            .await?;
        self.provisioner
            .assign_project_role(&project_id, &user_id, PROJECT_ROLE)
            .await?;
        signup.state = SignupState::RolesAssigned.as_str().to_owned();
        Ok(())
    }

    async fn handle_step_failure(
        &self,
        signup: &mut Signup,
        error: ProvisionError,
    ) -> anyhow::Result<AdvanceOutcome> {
        match error {
            ProvisionError::Transient(_) => {
                signup.attempts += 1;
                signup.last_error_code = Some("transient".to_owned());
                let backoff = self
                    .retry_base
                    .as_secs()
                    .saturating_mul(1u64 << signup.attempts.min(5))
                    .max(1);
                signup.next_attempt_at = Some(unix_now() + backoff as i64);
                self.save(signup).await?;
                Ok(AdvanceOutcome::RetryLater)
            }
            ProvisionError::Conflict(_)
            | ProvisionError::NotFound(_)
            | ProvisionError::Fatal(_) => {
                signup.attempts += 1;
                signup.last_error_code = Some(
                    match error {
                        ProvisionError::Conflict(_) => "conflict",
                        ProvisionError::NotFound(_) => "not_found",
                        _ => "fatal",
                    }
                    .to_owned(),
                );
                signup.state = SignupState::Failed.as_str().to_owned();
                signup.compensation_state = COMPENSATION_IN_PROGRESS.to_owned();
                self.save(signup).await?;
                self.compensate(signup).await
            }
        }
    }

    /// Compensate in reverse order. IDs are cleared only after Keystone confirms
    /// deletion, so a transient cleanup failure resumes safely later.
    async fn compensate(&self, signup: &mut Signup) -> anyhow::Result<AdvanceOutcome> {
        if let Some(project_id) = signup.project_id.clone() {
            if let Some(user_id) = signup.keystone_user_id.clone()
                && !self
                    .ignore_not_found(
                        self.provisioner
                            .remove_project_role(&project_id, &user_id, PROJECT_ROLE)
                            .await,
                    )
                    .await?
            {
                self.mark_cleanup_pending(signup).await?;
                return Ok(AdvanceOutcome::CleanupPending);
            }
            if !self
                .ignore_not_found(self.provisioner.delete_project(&project_id).await)
                .await?
            {
                self.mark_cleanup_pending(signup).await?;
                return Ok(AdvanceOutcome::CleanupPending);
            }
            signup.project_id = None;
            self.save(signup).await?;
        }

        if let Some(user_id) = signup.keystone_user_id.clone() {
            if let Some(domain_id) = signup.domain_id.clone()
                && !self
                    .ignore_not_found(
                        self.provisioner
                            .remove_domain_role(&domain_id, &user_id, DOMAIN_ROLE)
                            .await,
                    )
                    .await?
            {
                self.mark_cleanup_pending(signup).await?;
                return Ok(AdvanceOutcome::CleanupPending);
            }
            if !self
                .ignore_not_found(self.provisioner.delete_user(&user_id).await)
                .await?
            {
                self.mark_cleanup_pending(signup).await?;
                return Ok(AdvanceOutcome::CleanupPending);
            }
            signup.keystone_user_id = None;
            self.save(signup).await?;
        }

        if let Some(domain_id) = signup.domain_id.clone() {
            // Keystone requires a domain to be disabled before deletion.
            if !self
                .ignore_not_found(self.provisioner.disable_domain(&domain_id).await)
                .await?
            {
                self.mark_cleanup_pending(signup).await?;
                return Ok(AdvanceOutcome::CleanupPending);
            }
            if !self
                .ignore_not_found(self.provisioner.delete_domain(&domain_id).await)
                .await?
            {
                self.mark_cleanup_pending(signup).await?;
                return Ok(AdvanceOutcome::CleanupPending);
            }
            signup.domain_id = None;
            self.save(signup).await?;
        }

        signup.compensation_state = COMPENSATION_COMPLETE.to_owned();
        signup.needs_password = false;
        self.save(signup).await?;
        Ok(AdvanceOutcome::Failed)
    }

    /// Returns `true` on success or not-found, and `false` when cleanup must be
    /// retried later.
    async fn ignore_not_found(&self, result: Result<(), ProvisionError>) -> anyhow::Result<bool> {
        match result {
            Ok(()) | Err(ProvisionError::NotFound(_)) => Ok(true),
            Err(error) => {
                eprintln!("provisioning cleanup will retry: {}", error.code());
                Ok(false)
            }
        }
    }

    async fn mark_cleanup_pending(&self, signup: &mut Signup) -> anyhow::Result<()> {
        signup.last_error_code = Some("cleanup_pending".to_owned());
        self.save(signup).await
    }

    /// Background driver with bounded exponential retries for transient errors.
    pub async fn drive(self: Arc<Self>, id: i64, password: Option<SecretString>) {
        let password = password;
        for attempt in 0..self.max_background_attempts {
            match self.advance(id, password.as_ref()).await {
                Ok(AdvanceOutcome::Active)
                | Ok(AdvanceOutcome::NeedsPassword)
                | Ok(AdvanceOutcome::Failed) => return,
                Ok(AdvanceOutcome::RetryLater) | Ok(AdvanceOutcome::CleanupPending) => {
                    if attempt + 1 >= self.max_background_attempts {
                        eprintln!("provisioning paused after retries for signup {id}");
                        return;
                    }
                    let delay = self.retry_base.saturating_mul(1u32 << attempt.min(5));
                    tokio::time::sleep(delay).await;
                }
                Err(error) => {
                    eprintln!("provisioning error for signup {id}: {error}");
                    return;
                }
            }
        }
    }

    pub fn spawn_initial(self: &Arc<Self>, id: i64, password: SecretString) {
        let service = Arc::clone(self);
        tokio::spawn(async move {
            service.drive(id, Some(password)).await;
        });
    }

    pub fn spawn_resume(self: &Arc<Self>, id: i64, password: Option<SecretString>) {
        let service = Arc::clone(self);
        tokio::spawn(async move {
            service.drive(id, password).await;
        });
    }

    /// Called once at process start. Signups past the user step resume without
    /// credentials; earlier ones are marked as needing the password again.
    pub async fn recover(self: &Arc<Self>) -> anyhow::Result<()> {
        for mut signup in self.repo.list_signups().await? {
            if signup.state == SignupState::Active.as_str() {
                continue;
            }
            if signup.state == SignupState::Failed.as_str() {
                if signup.compensation_state != COMPENSATION_COMPLETE {
                    self.spawn_resume(signup.id, None);
                }
                continue;
            }
            match SignupState::parse(&signup.state) {
                Some(SignupState::UserCreated)
                | Some(SignupState::ProjectCreated)
                | Some(SignupState::RolesAssigned) => {
                    self.spawn_resume(signup.id, None);
                }
                _ => {
                    if !signup.needs_password {
                        signup.needs_password = true;
                        self.save(&mut signup).await?;
                    }
                }
            }
        }
        Ok(())
    }
}

impl ProvisionError {
    /// Safe short code only; never include provider messages or credentials.
    pub fn code(&self) -> &'static str {
        match self {
            ProvisionError::Conflict(_) => "conflict",
            ProvisionError::NotFound(_) => "not_found",
            ProvisionError::Transient(_) => "transient",
            ProvisionError::Fatal(_) => "fatal",
        }
    }
}

fn domain_is_owned_by(record: &DomainRecord, marker: &str) -> bool {
    record
        .description
        .as_deref()
        .is_some_and(|description| description.contains(marker))
}

/// Reopens a permanently failed, fully compensated signup for another attempt.
///
/// The signup row and its unique idempotency key are reused, so retrying a
/// default domain never creates a second reservation or domain.
pub fn reset_failed_signup_for_retry(signup: &mut Signup) -> bool {
    if signup.state != SignupState::Failed.as_str()
        || signup.compensation_state != COMPENSATION_COMPLETE
    {
        return false;
    }
    signup.state = SignupState::Pending.as_str().to_owned();
    signup.domain_id = None;
    signup.keystone_user_id = None;
    signup.project_id = None;
    signup.needs_password = true;
    signup.attempts = 0;
    signup.next_attempt_at = None;
    signup.last_error_code = None;
    signup.compensation_state = COMPENSATION_NONE.to_owned();
    true
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::HashMap;
    use std::sync::Mutex;
    use std::sync::atomic::{AtomicUsize, Ordering};

    use async_trait::async_trait;
    use secrecy::SecretString;

    use crate::db::Signup;
    use crate::provisioner::SignupRepository;

    #[derive(Default)]
    struct MemoryRepo {
        signups: Mutex<HashMap<i64, Signup>>,
        mappings: AtomicUsize,
    }

    #[async_trait]
    impl SignupRepository for MemoryRepo {
        async fn get_signup(&self, id: i64) -> anyhow::Result<Option<Signup>> {
            Ok(self.signups.lock().unwrap().get(&id).cloned())
        }

        async fn update_signup(&self, signup: &Signup) -> anyhow::Result<()> {
            self.signups
                .lock()
                .unwrap()
                .insert(signup.id, signup.clone());
            Ok(())
        }

        async fn list_signups(&self) -> anyhow::Result<Vec<Signup>> {
            Ok(self.signups.lock().unwrap().values().cloned().collect())
        }

        async fn ensure_user_domain(&self, _signup: &Signup) -> anyhow::Result<()> {
            self.mappings.fetch_add(1, Ordering::SeqCst);
            Ok(())
        }
    }

    #[derive(Default)]
    struct MockState {
        domains: Vec<(String, String, String)>,
        users: Vec<(String, String, String)>,
        projects: Vec<(String, String, String)>,
        domain_roles: Vec<(String, String, String)>,
        project_roles: Vec<(String, String, String)>,
        events: Vec<String>,
        next_id: usize,
        fail_project_once: bool,
        fail_roles_permanently: bool,
    }

    #[derive(Default)]
    struct MockProvisioner {
        state: Mutex<MockState>,
        create_project_calls: AtomicUsize,
    }

    impl MockProvisioner {
        fn id(&self, state: &mut MockState) -> String {
            state.next_id += 1;
            format!("id-{}", state.next_id)
        }

        fn snapshot(&self) -> (Vec<String>, usize, usize, usize, usize) {
            let state = self.state.lock().unwrap();
            (
                state.events.clone(),
                state.domains.len(),
                state.users.len(),
                state.projects.len(),
                state.project_roles.len(),
            )
        }
    }

    #[async_trait]
    impl Provisioner for MockProvisioner {
        async fn find_domain(&self, name: &str) -> Result<Option<DomainRecord>, ProvisionError> {
            let state = self.state.lock().unwrap();
            Ok(state
                .domains
                .iter()
                .find(|(domain_name, _, _)| domain_name == name)
                .map(|(_, id, description)| DomainRecord {
                    id: id.clone(),
                    description: Some(description.clone()),
                }))
        }

        async fn create_domain(
            &self,
            name: &str,
            display_name: &str,
            marker: &str,
        ) -> Result<String, ProvisionError> {
            let mut state = self.state.lock().unwrap();
            if state
                .domains
                .iter()
                .any(|(existing, _, _)| existing == name)
            {
                return Err(ProvisionError::Conflict("domain exists".into()));
            }
            let id = self.id(&mut state);
            state.domains.push((
                name.to_owned(),
                id.clone(),
                format!("{marker} | {display_name}"),
            ));
            state.events.push("create_domain".into());
            Ok(id)
        }

        async fn find_user(
            &self,
            domain_id: &str,
            username: &str,
        ) -> Result<Option<String>, ProvisionError> {
            let state = self.state.lock().unwrap();
            Ok(state
                .users
                .iter()
                .find(|(domain, name, _)| domain == domain_id && name == username)
                .map(|(_, _, id)| id.clone()))
        }

        async fn create_user(
            &self,
            domain_id: &str,
            username: &str,
            _password: &SecretString,
        ) -> Result<String, ProvisionError> {
            let mut state = self.state.lock().unwrap();
            let id = self.id(&mut state);
            state
                .users
                .push((domain_id.to_owned(), username.to_owned(), id.clone()));
            state.events.push("create_user".into());
            Ok(id)
        }

        async fn find_project(
            &self,
            domain_id: &str,
            name: &str,
        ) -> Result<Option<String>, ProvisionError> {
            let state = self.state.lock().unwrap();
            Ok(state
                .projects
                .iter()
                .find(|(domain, existing, _)| domain == domain_id && existing == name)
                .map(|(_, _, id)| id.clone()))
        }

        async fn create_project(
            &self,
            domain_id: &str,
            name: &str,
        ) -> Result<String, ProvisionError> {
            self.create_project_calls.fetch_add(1, Ordering::SeqCst);
            let mut state = self.state.lock().unwrap();
            if state.fail_project_once {
                state.fail_project_once = false;
                return Err(ProvisionError::Transient("temporary failure".into()));
            }
            let id = self.id(&mut state);
            state
                .projects
                .push((domain_id.to_owned(), name.to_owned(), id.clone()));
            state.events.push("create_project".into());
            Ok(id)
        }

        async fn assign_domain_role(
            &self,
            domain_id: &str,
            user_id: &str,
            role_name: &str,
        ) -> Result<(), ProvisionError> {
            let mut state = self.state.lock().unwrap();
            let key = (
                domain_id.to_owned(),
                user_id.to_owned(),
                role_name.to_owned(),
            );
            if !state.domain_roles.contains(&key) {
                state.domain_roles.push(key);
            }
            state.events.push("assign_domain_role".into());
            Ok(())
        }

        async fn assign_project_role(
            &self,
            project_id: &str,
            user_id: &str,
            role_name: &str,
        ) -> Result<(), ProvisionError> {
            let mut state = self.state.lock().unwrap();
            if state.fail_roles_permanently {
                state.events.push("assign_project_role_failed".into());
                return Err(ProvisionError::Fatal("permission denied".into()));
            }
            let key = (
                project_id.to_owned(),
                user_id.to_owned(),
                role_name.to_owned(),
            );
            if !state.project_roles.contains(&key) {
                state.project_roles.push(key);
            }
            state.events.push("assign_project_role".into());
            Ok(())
        }

        async fn remove_domain_role(
            &self,
            domain_id: &str,
            user_id: &str,
            role_name: &str,
        ) -> Result<(), ProvisionError> {
            let mut state = self.state.lock().unwrap();
            state
                .domain_roles
                .retain(|role| role != &(domain_id.into(), user_id.into(), role_name.into()));
            state.events.push("remove_domain_role".into());
            Ok(())
        }

        async fn remove_project_role(
            &self,
            project_id: &str,
            user_id: &str,
            role_name: &str,
        ) -> Result<(), ProvisionError> {
            let mut state = self.state.lock().unwrap();
            state
                .project_roles
                .retain(|role| role != &(project_id.into(), user_id.into(), role_name.into()));
            state.events.push("remove_project_role".into());
            Ok(())
        }

        async fn delete_project(&self, project_id: &str) -> Result<(), ProvisionError> {
            let mut state = self.state.lock().unwrap();
            state.projects.retain(|(_, _, id)| id != project_id);
            state.events.push("delete_project".into());
            Ok(())
        }

        async fn delete_user(&self, user_id: &str) -> Result<(), ProvisionError> {
            let mut state = self.state.lock().unwrap();
            state.users.retain(|(_, _, id)| id != user_id);
            state.events.push("delete_user".into());
            Ok(())
        }

        async fn disable_domain(&self, domain_id: &str) -> Result<(), ProvisionError> {
            let mut state = self.state.lock().unwrap();
            state.domains.retain(|(_, id, _)| id != domain_id);
            state.events.push("disable_domain".into());
            Ok(())
        }

        async fn delete_domain(&self, _domain_id: &str) -> Result<(), ProvisionError> {
            let mut state = self.state.lock().unwrap();
            state.events.push("delete_domain".into());
            Ok(())
        }
    }

    fn signup(id: i64) -> Signup {
        Signup {
            id,
            public_id: format!("public-{id}"),
            idempotency_key: format!("idem-{id}"),
            user_id: 7,
            username: "alice@example.org".into(),
            kind: "initial".into(),
            display_name: "Alice".into(),
            keystone_domain_name: format!("alice-abc{id}"),
            state: SignupState::Pending.as_str().into(),
            domain_id: None,
            keystone_user_id: None,
            project_id: None,
            needs_password: true,
            attempts: 0,
            next_attempt_at: None,
            last_error_code: None,
            compensation_state: COMPENSATION_NONE.into(),
            created_at: 0,
            updated_at: 0,
        }
    }

    fn secret() -> SecretString {
        SecretString::new("correct horse battery staple".to_owned().into_boxed_str())
    }

    #[tokio::test]
    async fn retry_after_midway_transient_failure_resumes_without_duplicates() {
        let repo = Arc::new(MemoryRepo::default());
        let provisioner = Arc::new(MockProvisioner::default());
        provisioner.state.lock().unwrap().fail_project_once = true;
        repo.signups.lock().unwrap().insert(1, signup(1));
        let service = ProvisioningService::new(repo.clone(), provisioner.clone())
            .with_retry_base(Duration::ZERO);

        let first = service.advance(1, Some(&secret())).await.unwrap();
        assert_eq!(first, AdvanceOutcome::RetryLater);
        let after_first = repo.get_signup(1).await.unwrap().unwrap();
        assert_eq!(after_first.state, SignupState::UserCreated.as_str());
        assert!(after_first.domain_id.is_some());
        assert!(after_first.keystone_user_id.is_some());
        assert!(after_first.project_id.is_none());

        // No password is needed after user_created; resume at the first incomplete step.
        let second = service.advance(1, None).await.unwrap();
        assert_eq!(second, AdvanceOutcome::Active);
        let final_row = repo.get_signup(1).await.unwrap().unwrap();
        assert_eq!(final_row.state, SignupState::Active.as_str());
        assert!(!final_row.needs_password);

        let (events, domains, users, projects, project_roles) = provisioner.snapshot();
        assert_eq!(domains, 1);
        assert_eq!(users, 1);
        assert_eq!(projects, 1);
        assert_eq!(project_roles, 1);
        assert_eq!(provisioner.state.lock().unwrap().projects[0].1, "alice");
        assert_eq!(
            events
                .iter()
                .filter(|event| *event == "create_domain")
                .count(),
            1
        );
        assert_eq!(
            events
                .iter()
                .filter(|event| *event == "create_user")
                .count(),
            1
        );
        assert_eq!(provisioner.create_project_calls.load(Ordering::SeqCst), 2);
        assert_eq!(repo.mappings.load(Ordering::SeqCst), 1);
    }

    #[tokio::test]
    async fn same_named_domain_without_matching_marker_is_never_adopted() {
        let repo = Arc::new(MemoryRepo::default());
        let provisioner = Arc::new(MockProvisioner::default());
        let row = signup(5);
        let name = row.keystone_domain_name.clone();
        provisioner.state.lock().unwrap().domains.push((
            name,
            "foreign-domain-id".into(),
            "another tenant".into(),
        ));
        repo.signups.lock().unwrap().insert(5, row);
        let service = ProvisioningService::new(repo.clone(), provisioner.clone())
            .with_retry_base(Duration::ZERO);

        let outcome = service.advance(5, Some(&secret())).await.unwrap();
        assert_eq!(outcome, AdvanceOutcome::Failed);
        let row = repo.get_signup(5).await.unwrap().unwrap();
        assert_eq!(row.state, SignupState::Failed.as_str());
        assert_eq!(row.last_error_code.as_deref(), Some("conflict"));
        assert!(row.domain_id.is_none());
        let (_, domains, users, projects, _) = provisioner.snapshot();
        assert_eq!((domains, users, projects), (1, 0, 0));
    }

    #[tokio::test]
    async fn permanent_failure_compensates_in_reverse_and_disables_before_delete() {
        let repo = Arc::new(MemoryRepo::default());
        let provisioner = Arc::new(MockProvisioner::default());
        provisioner.state.lock().unwrap().fail_roles_permanently = true;
        repo.signups.lock().unwrap().insert(2, signup(2));
        let service = ProvisioningService::new(repo.clone(), provisioner.clone())
            .with_retry_base(Duration::ZERO);

        let outcome = service.advance(2, Some(&secret())).await.unwrap();
        assert_eq!(outcome, AdvanceOutcome::Failed);
        let row = repo.get_signup(2).await.unwrap().unwrap();
        assert_eq!(row.state, SignupState::Failed.as_str());
        assert_eq!(row.compensation_state, COMPENSATION_COMPLETE);
        assert!(row.domain_id.is_none());
        assert!(row.keystone_user_id.is_none());
        assert!(row.project_id.is_none());

        let (events, domains, users, projects, _) = provisioner.snapshot();
        assert!(domains == 0 && users == 0 && projects == 0);
        let pos = |needle: &str| {
            events
                .iter()
                .position(|event| event == needle)
                .unwrap_or_else(|| panic!("missing event {needle}: {events:?}"))
        };
        let remove_project_role = pos("remove_project_role");
        let delete_project = pos("delete_project");
        let remove_domain_role = pos("remove_domain_role");
        let delete_user = pos("delete_user");
        let disable_domain = pos("disable_domain");
        let delete_domain = pos("delete_domain");
        assert!(remove_project_role < delete_project);
        assert!(delete_project < remove_domain_role);
        assert!(remove_domain_role < delete_user);
        assert!(delete_user < disable_domain);
        assert!(disable_domain < delete_domain);
    }

    #[tokio::test]
    async fn failed_signup_can_be_reset_for_retry_without_changing_its_reservation() {
        let repo = Arc::new(MemoryRepo::default());
        let provisioner = Arc::new(MockProvisioner::default());
        provisioner.state.lock().unwrap().fail_roles_permanently = true;
        repo.signups.lock().unwrap().insert(4, signup(4));
        let service = ProvisioningService::new(repo.clone(), provisioner.clone())
            .with_retry_base(Duration::ZERO);

        assert_eq!(
            service.advance(4, Some(&secret())).await.unwrap(),
            AdvanceOutcome::Failed
        );
        let mut row = repo.get_signup(4).await.unwrap().unwrap();
        let original_key = row.idempotency_key.clone();
        let original_public_id = row.public_id.clone();
        assert!(reset_failed_signup_for_retry(&mut row));
        assert_eq!(row.state, SignupState::Pending.as_str());
        assert_eq!(row.compensation_state, COMPENSATION_NONE);
        assert_eq!(row.idempotency_key, original_key);
        assert_eq!(row.public_id, original_public_id);
        repo.update_signup(&row).await.unwrap();

        provisioner.state.lock().unwrap().fail_roles_permanently = false;
        let resumed = service.advance(4, Some(&secret())).await.unwrap();
        assert_eq!(resumed, AdvanceOutcome::Active);
        let mut row = repo.get_signup(4).await.unwrap().unwrap();
        assert_eq!(row.state, SignupState::Active.as_str());
        assert_eq!(row.idempotency_key, original_key);
        let (_, domains, users, projects, project_roles) = provisioner.snapshot();
        assert_eq!((domains, users, projects, project_roles), (1, 1, 1, 1));
        assert!(!reset_failed_signup_for_retry(&mut row));
    }

    #[tokio::test]
    async fn missing_password_blocks_before_user_creation_and_can_resume() {
        let repo = Arc::new(MemoryRepo::default());
        let provisioner = Arc::new(MockProvisioner::default());
        repo.signups.lock().unwrap().insert(3, signup(3));
        let service = ProvisioningService::new(repo.clone(), provisioner.clone())
            .with_retry_base(Duration::ZERO);

        let blocked = service.advance(3, None).await.unwrap();
        assert_eq!(blocked, AdvanceOutcome::NeedsPassword);
        let row = repo.get_signup(3).await.unwrap().unwrap();
        assert_eq!(row.state, SignupState::DomainCreated.as_str());
        assert!(row.needs_password);
        assert!(row.keystone_user_id.is_none());
        assert_eq!(provisioner.snapshot().2, 0);

        let resumed = service.advance(3, Some(&secret())).await.unwrap();
        assert_eq!(resumed, AdvanceOutcome::Active);
        let row = repo.get_signup(3).await.unwrap().unwrap();
        assert_eq!(row.state, SignupState::Active.as_str());
        assert_eq!(provisioner.snapshot().2, 1);
    }
}
