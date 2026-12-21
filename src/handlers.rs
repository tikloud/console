use secrecy::SecretString;
use serde::Deserialize;
use topcoat::{
    Result,
    context::Cx,
    cookie::{Cookie, Cookies, cookies},
    router::{
        content::Form,
        error::{SeeOther, not_found, see_other},
        page, parse_query_params, path_param, route,
    },
    session,
    view::{View, view},
};

use crate::app::{AppState, hex_hash, set_flash, state};
use crate::auth::{AuthError, SignInCredentials};
use crate::db::Signup;
use crate::provisioner::{
    COMPENSATION_COMPLETE, COMPENSATION_NONE, SignupState, reset_failed_signup_for_retry,
};
use crate::security::{BotCheckFields, pre_auth_token, verify_pre_auth, verify_session};
use crate::sessions::{AuthSession, SessionStore};
use crate::util::{
    default_domain_display_name, default_keystone_domain_name, default_project_name,
    email_looks_valid, keystone_domain_name, normalize_email, query_escape, random_hex, sha256_hex,
    unix_now,
};

path_param!(public_id: String else bad_request);
path_param!(token: String else bad_request);

const VERIFICATION_TTL_SECS: i64 = 24 * 3600;
const MIN_PASSWORD_LEN: usize = 12;

fn internal(error: impl std::fmt::Display) -> topcoat::Error {
    eprintln!("console internal error: {error}");
    topcoat::Error::msg("Internal server error")
}

fn cookie_secure(state: &AppState) -> bool {
    state.config.session_cookie_secure
}

fn csrf_for_page(cx: &Cx, state: &AppState) -> String {
    pre_auth_token(cx, cookie_secure(state))
}

fn check_bot(
    cx: &Cx,
    state: &AppState,
    website: &str,
    redirect_to: &str,
) -> Result<Option<SeeOther>> {
    let fields = BotCheckFields {
        website: website.to_owned(),
        provider_response: String::new(),
    };
    if state.bot_check.verify(&fields).is_err() {
        set_flash(
            cx,
            "We could not verify this request. Please try again.",
            cookie_secure(state),
        );
        return Ok(Some(see_other(redirect_to)));
    }
    Ok(None)
}

#[route(GET "/")]
pub async fn home(cx: &Cx) -> Result<SeeOther> {
    let state = state(cx);
    if state.current_session(cx).await?.is_some() {
        Ok(see_other("/proof"))
    } else {
        Ok(see_other("/signin"))
    }
}

// ---------------------------------------------------------------------------
// Sign-in / sign-out
// ---------------------------------------------------------------------------

#[derive(Default, Deserialize)]
struct SigninQuery {
    username: Option<String>,
    domain: Option<String>,
    project: Option<String>,
    project_domain: Option<String>,
}

#[derive(Deserialize)]
struct DefaultSigninForm {
    _csrf: String,
    username: String,
    password: String,
    #[serde(default)]
    project: String,
}

#[derive(Deserialize)]
struct DomainSigninForm {
    _csrf: String,
    username: String,
    password: String,
    user_domain: String,
    #[serde(default)]
    project: String,
    #[serde(default)]
    project_domain: String,
}

#[page("/signin")]
pub async fn signin_page(cx: &Cx) -> Result<impl View> {
    let state = state(cx);
    let query = parse_query_params::<SigninQuery>(cx).unwrap_or_default();
    let csrf = csrf_for_page(cx, &state);
    let username = query.username.unwrap_or_default();
    let project = query.project.unwrap_or_default();
    Ok(view! {
        <div class="mx-auto max-w-lg rounded-xl border border-border bg-card p-8 shadow-sm">
            <h1 class="text-2xl font-semibold">"Sign in to your default domain"</h1>
            <p class="mt-1 text-sm text-muted-foreground">
                "Enter the email address and password for your account. We resolve your default Keystone domain automatically, so you do not need to type its generated name."
            </p>
            <form method="post" action="/signin" class="mt-6 flex flex-col gap-4">
                <input type="hidden" name="_csrf" value=(csrf)>
                <label class="flex flex-col gap-1 text-sm font-medium">
                    "Email address"
                    <input class="rounded-md border border-border bg-background px-3 py-2" type="email" name="username" autocomplete="username" value=(username) required="">
                </label>
                <label class="flex flex-col gap-1 text-sm font-medium">
                    "Password"
                    <input class="rounded-md border border-border bg-background px-3 py-2" type="password" name="password" autocomplete="current-password" required="">
                </label>
                <label class="flex flex-col gap-1 text-sm font-medium">
                    "Project in your default domain (optional)"
                    <input class="rounded-md border border-border bg-background px-3 py-2" type="text" name="project" value=(project)>
                </label>
                <p class="text-xs text-muted-foreground">
                    "Leave project empty to receive an unscoped token and choose a project afterwards."
                </p>
                <button class="rounded-md bg-primary px-4 py-2 font-medium text-primary-foreground" type="submit">"Sign in"</button>
            </form>
            <p class="mt-4 text-sm text-muted-foreground">
                "Need to sign in to an additional domain? " <a class="underline" href="/signin/domain">"Sign in with a domain"</a>
            </p>
            <p class="mt-2 text-sm text-muted-foreground">
                "No account yet? " <a class="underline" href="/signup">"Sign up"</a>
            </p>
        </div>
    })
}

#[page("/signin/domain")]
pub async fn signin_domain_page(cx: &Cx) -> Result<impl View> {
    let state = state(cx);
    let query = parse_query_params::<SigninQuery>(cx).unwrap_or_default();
    let csrf = csrf_for_page(cx, &state);
    let username = query.username.unwrap_or_default();
    let domain = query.domain.unwrap_or_default();
    let project = query.project.unwrap_or_default();
    let project_domain = query.project_domain.unwrap_or_default();
    Ok(view! {
        <div class="mx-auto max-w-lg rounded-xl border border-border bg-card p-8 shadow-sm">
            <h1 class="text-2xl font-semibold">"Sign in with a Keystone domain"</h1>
            <p class="mt-1 text-sm text-muted-foreground">
                "Use this form for an additional domain or when you know the exact Keystone domain name. Usernames are unique only within a domain, so the domain is required."
            </p>
            <form method="post" action="/signin/domain" class="mt-6 flex flex-col gap-4">
                <input type="hidden" name="_csrf" value=(csrf)>
                <label class="flex flex-col gap-1 text-sm font-medium">
                    "Username (email)"
                    <input class="rounded-md border border-border bg-background px-3 py-2" type="text" name="username" autocomplete="username" value=(username) required="">
                </label>
                <label class="flex flex-col gap-1 text-sm font-medium">
                    "Password"
                    <input class="rounded-md border border-border bg-background px-3 py-2" type="password" name="password" autocomplete="current-password" required="">
                </label>
                <label class="flex flex-col gap-1 text-sm font-medium">
                    "User domain (name or ID)"
                    <input class="rounded-md border border-border bg-background px-3 py-2" type="text" name="user_domain" autocomplete="organization" value=(domain) required="">
                </label>
                <div class="grid grid-cols-1 gap-4 sm:grid-cols-2">
                    <label class="flex flex-col gap-1 text-sm font-medium">
                        "Project (optional)"
                        <input class="rounded-md border border-border bg-background px-3 py-2" type="text" name="project" value=(project)>
                    </label>
                    <label class="flex flex-col gap-1 text-sm font-medium">
                        "Project domain (defaults to user domain)"
                        <input class="rounded-md border border-border bg-background px-3 py-2" type="text" name="project_domain" value=(project_domain)>
                    </label>
                </div>
                <p class="text-xs text-muted-foreground">
                    "Leave project empty to receive an unscoped token and choose a project afterwards."
                </p>
                <button class="rounded-md bg-primary px-4 py-2 font-medium text-primary-foreground" type="submit">"Sign in with domain"</button>
            </form>
            <p class="mt-4 text-sm text-muted-foreground">
                "Want your default domain instead? " <a class="underline" href="/signin">"Sign in with email only"</a>
            </p>
        </div>
    })
}

async fn finish_signin(
    cx: &Cx,
    state: &AppState,
    credentials: SignInCredentials,
    form_path: &str,
) -> Result<SeeOther> {
    match state.auth.sign_in(credentials).await {
        Ok(keystone) => {
            let topcoat_session = session::start(cx).await?;
            let key = hex_hash(&topcoat_session.token_hash);
            let now = unix_now();
            let auth_session = AuthSession {
                keystone,
                csrf_token: random_hex(32),
                created_at: now,
                last_seen: now,
            };
            state.sessions.insert(key, auth_session).await;
            Ok(see_other("/proof"))
        }
        Err(AuthError::InvalidCredentials) => {
            // Generic on purpose: never reveal which field, email or lookup failed.
            set_flash(cx, "Invalid credentials.", cookie_secure(state));
            Ok(see_other(form_path))
        }
        Err(AuthError::Transient) => {
            set_flash(
                cx,
                "Authentication is temporarily unavailable. Please try again.",
                cookie_secure(state),
            );
            Ok(see_other(form_path))
        }
        Err(AuthError::Fatal) => {
            set_flash(
                cx,
                "Sign-in failed. Please try again.",
                cookie_secure(state),
            );
            Ok(see_other(form_path))
        }
    }
}

#[route(POST "/signin")]
pub async fn signin_submit(cx: &Cx, Form(form): Form<DefaultSigninForm>) -> Result<SeeOther> {
    let state = state(cx);
    if !verify_pre_auth(cx, &form._csrf) {
        set_flash(
            cx,
            "Your form expired. Please try again.",
            cookie_secure(&state),
        );
        return Ok(see_other("/signin"));
    }
    let email = normalize_email(&form.username);
    if !state
        .rate_limiter
        .allow(&format!("signin-default:{email}"), 10, 300)
    {
        set_flash(
            cx,
            "Too many sign-in attempts. Try again later.",
            cookie_secure(&state),
        );
        return Ok(see_other("/signin"));
    }
    if !email_looks_valid(&email) {
        set_flash(cx, "Invalid credentials.", cookie_secure(&state));
        return Ok(see_other("/signin"));
    }
    let Some(default_domain) = state
        .db
        .default_domain_for_email(&email)
        .await
        .map_err(internal)?
    else {
        // Unknown emails and accounts without an active default domain look identical.
        set_flash(cx, "Invalid credentials.", cookie_secure(&state));
        return Ok(see_other("/signin"));
    };
    let project = Some(form.project.trim().to_owned()).filter(|value| !value.is_empty());
    let project_domain = project
        .as_ref()
        .map(|_| default_domain.keystone_domain_name.clone());
    let credentials = SignInCredentials {
        username: email,
        password: SecretString::new(form.password.into_boxed_str()),
        user_domain: default_domain.keystone_domain_name,
        project,
        project_domain,
    };
    finish_signin(cx, &state, credentials, "/signin").await
}

#[route(POST "/signin/domain")]
pub async fn signin_domain_submit(cx: &Cx, Form(form): Form<DomainSigninForm>) -> Result<SeeOther> {
    let state = state(cx);
    if !verify_pre_auth(cx, &form._csrf) {
        set_flash(
            cx,
            "Your form expired. Please try again.",
            cookie_secure(&state),
        );
        return Ok(see_other("/signin/domain"));
    }
    let username = form.username.trim().to_owned();
    let domain = form.user_domain.trim().to_owned();
    if !state.rate_limiter.allow(
        &format!(
            "signin-domain:{}@{}",
            normalize_email(&username),
            domain.to_ascii_lowercase()
        ),
        10,
        300,
    ) {
        set_flash(
            cx,
            "Too many sign-in attempts. Try again later.",
            cookie_secure(&state),
        );
        return Ok(see_other("/signin/domain"));
    }
    let project = Some(form.project.trim().to_owned()).filter(|value| !value.is_empty());
    let project_domain =
        Some(form.project_domain.trim().to_owned()).filter(|value| !value.is_empty());
    let credentials = SignInCredentials {
        username,
        password: SecretString::new(form.password.into_boxed_str()),
        user_domain: domain,
        project,
        project_domain,
    };
    finish_signin(cx, &state, credentials, "/signin/domain").await
}

#[derive(Deserialize)]
struct LogoutForm {
    _csrf: String,
}

#[route(POST "/signout")]
pub async fn signout_submit(cx: &Cx, Form(form): Form<LogoutForm>) -> Result<SeeOther> {
    let state = state(cx);
    let Some(active) = state.current_session(cx).await? else {
        let _ = session::stop(cx).await?;
        return Ok(see_other("/signin"));
    };
    if !verify_session(&active, &form._csrf) {
        set_flash(
            cx,
            "Your form expired. Please try again.",
            cookie_secure(&state),
        );
        return Ok(see_other("/proof"));
    }
    let key = session::token_hash(cx).await?.map(|hash| hex_hash(&hash));
    if let Some(key) = key {
        state.sessions.remove(&key).await;
    }
    // Best effort: local logout must succeed even when Keystone is unavailable.
    let _ = state.auth.revoke(&active.keystone.token).await;
    let _ = session::stop(cx).await?;
    cookies(cx).remove(Cookie::build(("console_csrf", "")).path("/").build());
    set_flash(cx, "You have been signed out.", cookie_secure(&state));
    Ok(see_other("/signin"))
}

// ---------------------------------------------------------------------------
// Protected proof page
// ---------------------------------------------------------------------------

#[page("/proof")]
pub async fn proof_page(cx: &Cx) -> Result<impl View> {
    let state = state(cx);
    let active = state.require_session(cx).await?;
    let s = &active.keystone;
    let unscoped_projects = if s.is_unscoped() {
        Some(state.auth.list_projects(s).await)
    } else {
        None
    };
    let default_domain = state
        .db
        .default_domain_for_email(&s.username)
        .await
        .map_err(internal)?;
    let using_default_domain = default_domain.as_ref().is_some_and(|domain| {
        s.user_domain_name.as_deref() == Some(domain.keystone_domain_name.as_str())
            || s.user_domain_id.as_deref() == Some(domain.keystone_domain_id.as_str())
    });
    let user_domain = s
        .user_domain_name
        .clone()
        .or_else(|| s.user_domain_id.clone())
        .unwrap_or_else(|| "unknown".into());
    let user_domain_display = match (&s.user_domain_name, &s.user_domain_id) {
        (Some(name), Some(id)) => format!("{name} ({id})"),
        (Some(name), None) => name.clone(),
        (None, Some(id)) => id.clone(),
        (None, None) => "unknown".into(),
    };
    let scope_display = match (&s.project_name, &s.project_id) {
        (Some(name), Some(id)) => format!("Project {name} ({id})"),
        (None, Some(id)) => format!("Project ID {id}"),
        _ => "Unscoped token — no project selected".into(),
    };
    let project_domain = s
        .project_domain_name
        .clone()
        .or_else(|| s.project_domain_id.clone());
    let expires = s.expires_at.format("%Y-%m-%d %H:%M:%S UTC").to_string();
    let csrf = active.csrf_token.clone();
    let session_started = chrono::DateTime::from_timestamp(active.created_at, 0)
        .map(|dt| dt.format("%Y-%m-%d %H:%M:%S UTC").to_string())
        .unwrap_or_else(|| "unknown".into());
    let username = s.username.clone();
    let user_id = s.user_id.clone();
    let roles = s.roles.clone();
    let catalog_len = s.catalog.len();
    Ok(view! {
        <div class="flex flex-col gap-6">
            <div>
                <h1 class="text-2xl font-semibold">"Protected proof page"</h1>
                <p class="mt-1 text-sm text-muted-foreground">
                    "This page is only visible with a valid server-side session. The Keystone token stays on the server."
                </p>
            </div>
            <section class="grid grid-cols-1 gap-4 sm:grid-cols-2">
                <div class="rounded-xl border border-border bg-card p-5">
                    <div class="text-xs uppercase tracking-wide text-muted-foreground">"Signed-in user"</div>
                    <div class="mt-1 font-medium">(&username)</div>
                    <div class="text-xs text-muted-foreground">"User ID: " (&user_id)</div>
                </div>
                <div class="rounded-xl border border-border bg-card p-5">
                    <div class="text-xs uppercase tracking-wide text-muted-foreground">"User domain"</div>
                    <div class="mt-1 font-medium">(user_domain_display)</div>
                </div>
                <div class="rounded-xl border border-border bg-card p-5">
                    <div class="text-xs uppercase tracking-wide text-muted-foreground">"Project / domain scope"</div>
                    <div class="mt-1 font-medium">(scope_display)</div>
                    if let Some(domain) = project_domain {
                        <div class="text-xs text-muted-foreground">"Project domain: " (domain)</div>
                    }
                </div>
                <div class="rounded-xl border border-border bg-card p-5">
                    <div class="text-xs uppercase tracking-wide text-muted-foreground">"Token expiry"</div>
                    <div class="mt-1 font-medium">(expires)</div>
                    <div class="text-xs text-muted-foreground">"Session started: " (session_started)</div>
                    <div class="text-xs text-muted-foreground">"The session ends at this time; there is no silent refresh."</div>
                </div>
            </section>
            <section class="rounded-xl border border-border bg-card p-5">
                <div class="text-xs uppercase tracking-wide text-muted-foreground">"Roles from the Keystone token"</div>
                <div class="mt-3 flex flex-wrap gap-2">
                    if roles.is_empty() {
                        <span class="text-sm text-muted-foreground">"No roles in this token."</span>
                    } else {
                        for role in &roles {
                            <span class="rounded-full border border-border px-3 py-1 text-sm">(role)</span>
                        }
                    }
                </div>
                <div class="mt-3 text-xs text-muted-foreground">
                    "Catalog services: " (catalog_len)
                </div>
            </section>
            if let Some(projects) = unscoped_projects {
                <section class="rounded-xl border border-border bg-card p-5">
                    <h2 class="text-lg font-semibold">"Choose a project"</h2>
                    <p class="mt-1 text-sm text-muted-foreground">
                        "This token is unscoped. Picking a project requires signing in again because the password was not kept."
                    </p>
                    match projects {
                        Ok(projects) if !projects.is_empty() => {
                            <ul class="mt-4 flex flex-col gap-2">
                                for project in projects {
                                    <li class="flex items-center justify-between gap-4 rounded-lg border border-border px-4 py-3">
                                        <span>
                                            <span class="font-medium">(&project.name)</span>
                                            <span class="ml-2 font-mono text-xs text-muted-foreground">(&project.id)</span>
                                            if let Some(domain_id) = &project.domain_id {
                                                <span class="ml-2 text-xs text-muted-foreground">(domain_id)</span>
                                            }
                                        </span>
                                        <a
                                            class="text-sm underline"
                                            href=(if using_default_domain {
                                                format!(
                                                    "/signin?username={}&project={}",
                                                    query_escape(&username),
                                                    query_escape(&project.name),
                                                )
                                            } else {
                                                format!(
                                                    "/signin/domain?username={}&domain={}&project={}&project_domain={}",
                                                    query_escape(&username),
                                                    query_escape(&user_domain),
                                                    query_escape(&project.name),
                                                    query_escape(&user_domain),
                                                )
                                            })
                                        >"Use this project"</a>
                                    </li>
                                }
                            </ul>
                        }
                        Ok(_) => <p class="mt-3 text-sm text-muted-foreground">"No projects are available to this user."</p>,
                        Err(_) => <p class="mt-3 text-sm text-destructive">"Projects could not be loaded from Keystone right now."</p>,
                    }
                </section>
            }
            <section class="flex items-center gap-4">
                <a class="rounded-md border border-border px-4 py-2 text-sm font-medium" href="/domains/new">"Create another domain"</a>
                <form method="post" action="/signout" class="inline">
                    <input type="hidden" name="_csrf" value=(csrf)>
                    <button class="rounded-md bg-primary px-4 py-2 text-sm font-medium text-primary-foreground" type="submit">"Sign out"</button>
                </form>
            </section>
        </div>
    })
}

// ---------------------------------------------------------------------------
// Sign-up: request verification email, verify, complete
// ---------------------------------------------------------------------------

#[derive(Deserialize)]
struct SignupForm {
    _csrf: String,
    email: String,
    #[serde(default)]
    website: String,
}

#[page("/signup")]
pub async fn signup_page(cx: &Cx) -> Result<impl View> {
    let state = state(cx);
    let csrf = csrf_for_page(cx, &state);
    Ok(view! {
        <div class="mx-auto max-w-lg rounded-xl border border-border bg-card p-8 shadow-sm">
            <h1 class="text-2xl font-semibold">"Create your Ti Kloud account"</h1>
            <p class="mt-1 text-sm text-muted-foreground">
                "We first verify your email address. After verification you choose a password and we create your default domain, user, first project and roles asynchronously. The default domain name is derived from your email address."
            </p>
            <form method="post" action="/signup" class="mt-6 flex flex-col gap-4">
                <input type="hidden" name="_csrf" value=(csrf)>
                <div class="hidden" aria-hidden="true">
                    <label>"Website" <input type="text" name="website" tabindex="-1" autocomplete="off"></label>
                </div>
                <label class="flex flex-col gap-1 text-sm font-medium">
                    "Email address"
                    <input class="rounded-md border border-border bg-background px-3 py-2" type="email" name="email" autocomplete="email" required="">
                </label>
                <p class="text-xs text-muted-foreground">
                    "For example, alice@example.org gets the Keystone domain alice (no random suffix), plus a default project named alice. You can create additional named domains after signing in."
                </p>
                <button class="rounded-md bg-primary px-4 py-2 font-medium text-primary-foreground" type="submit">"Send verification email"</button>
            </form>
            <p class="mt-4 text-sm text-muted-foreground">
                "Already have an account? " <a class="underline" href="/signin">"Sign in"</a>
            </p>
        </div>
    })
}

#[route(POST "/signup")]
pub async fn signup_submit(cx: &Cx, Form(form): Form<SignupForm>) -> Result<SeeOther> {
    let state = state(cx);
    if !verify_pre_auth(cx, &form._csrf) {
        set_flash(
            cx,
            "Your form expired. Please try again.",
            cookie_secure(&state),
        );
        return Ok(see_other("/signup"));
    }
    if let Some(response) = check_bot(cx, &state, &form.website, "/signup")? {
        return Ok(response);
    }
    let email = normalize_email(&form.email);
    if !email_looks_valid(&email) {
        set_flash(cx, "Enter a valid email address.", cookie_secure(&state));
        return Ok(see_other("/signup"));
    }
    let display_name = default_domain_display_name(&email);
    if !state
        .rate_limiter
        .allow(&format!("signup:{email}"), 5, 3600)
    {
        set_flash(
            cx,
            "Too many sign-up attempts. Please try again later.",
            cookie_secure(&state),
        );
        return Ok(see_other("/signup"));
    }
    let raw_token = random_hex(32);
    let token_hash = sha256_hex(&raw_token);
    let idempotency_key = format!("signup:{}", random_hex(16));
    let now = unix_now();
    state
        .db
        .create_verification(
            &email,
            &display_name,
            &token_hash,
            &idempotency_key,
            now + VERIFICATION_TTL_SECS,
        )
        .await
        .map_err(internal)?;
    let link = format!(
        "{}/verify-email/{}",
        state.config.public_base_url, raw_token
    );
    if state
        .mailer
        .send_verification(&email, &display_name, &link)
        .await
        .is_err()
    {
        set_flash(
            cx,
            "The verification email could not be sent. Please try again.",
            cookie_secure(&state),
        );
        return Ok(see_other("/signup"));
    }
    Ok(see_other("/signup/sent"))
}

#[page("/signup/sent")]
pub async fn signup_sent_page(cx: &Cx) -> Result<impl View> {
    Ok(view! {
        <div class="mx-auto max-w-lg rounded-xl border border-border bg-card p-8 shadow-sm">
            <h1 class="text-2xl font-semibold">"Check your inbox"</h1>
            <p class="mt-2 text-sm text-muted-foreground">
                "We sent a verification link to your email address. Open it within 24 hours to choose your password and start provisioning. No Keystone resources are created before verification."
            </p>
            <a class="mt-6 inline-block underline" href="/signin">"Back to sign in"</a>
        </div>
    })
}

#[page("/verify-email/{token}")]
pub async fn verify_email(cx: &Cx) -> Result<impl View> {
    let state = state(cx);
    let raw_token = token(cx)?.clone();
    let hash = sha256_hex(&raw_token);
    let mut verification = state
        .db
        .verification_by_token_hash(&hash)
        .await
        .map_err(internal)?;
    let now = unix_now();
    let mut error: Option<&'static str> = None;
    let mut ready = false;
    match verification.as_mut() {
        None => error = Some("This verification link is not valid."),
        Some(row) if row.consumed_at.is_some() => {
            error = Some(
                "This verification link has already been used. Sign in with your domain instead.",
            )
        }
        Some(row) if row.expires_at <= now => {
            error = Some("This verification link has expired. Please sign up again.")
        }
        Some(row) => {
            if row.verified_at.is_none() {
                row.verified_at = Some(now);
                state.db.update_verification(row).await.map_err(internal)?;
            }
            ready = true;
        }
    }
    let csrf = csrf_for_page(cx, &state);
    let email = verification
        .as_ref()
        .map(|row| row.email.clone())
        .unwrap_or_default();
    let display_name = verification
        .as_ref()
        .map(|row| row.display_name.clone())
        .unwrap_or_default();
    Ok(view! {
        <div class="mx-auto max-w-lg rounded-xl border border-border bg-card p-8 shadow-sm">
            if let Some(message) = error {
                <h1 class="text-2xl font-semibold">"Verification unavailable"</h1>
                <p class="mt-2 text-sm text-muted-foreground">(message)</p>
                <a class="mt-6 inline-block underline" href="/signup">"Sign up again"</a>
            } else if ready {
                <h1 class="text-2xl font-semibold">"Verify email and choose password"</h1>
                <p class="mt-1 text-sm text-muted-foreground">
                    "Your email is verified. Choose the password for the Keystone user that will be created in your new domain."
                </p>
                <dl class="mt-4 grid grid-cols-[auto_1fr] gap-x-4 gap-y-1 text-sm">
                    <dt class="text-muted-foreground">"Email / username"</dt><dd>(email)</dd>
                    <dt class="text-muted-foreground">"Default domain (from email)"</dt><dd>(display_name)</dd>
                </dl>
                <form method="post" action="/signup/complete" class="mt-6 flex flex-col gap-4">
                    <input type="hidden" name="_csrf" value=(csrf)>
                    <input type="hidden" name="token" value=(raw_token)>
                    <div class="hidden" aria-hidden="true">
                        <label>"Website" <input type="text" name="website" tabindex="-1" autocomplete="off"></label>
                    </div>
                    <label class="flex flex-col gap-1 text-sm font-medium">
                        "Password (minimum 12 characters)"
                        <input class="rounded-md border border-border bg-background px-3 py-2" type="password" name="password" minlength="12" autocomplete="new-password" required="">
                    </label>
                    <label class="flex flex-col gap-1 text-sm font-medium">
                        "Confirm password"
                        <input class="rounded-md border border-border bg-background px-3 py-2" type="password" name="password_confirm" minlength="12" autocomplete="new-password" required="">
                    </label>
                    <p class="text-xs text-muted-foreground">
                        "The password is sent to Keystone and never stored by the console. If provisioning is interrupted before your user is created, you will be asked to enter it again."
                    </p>
                    <button class="rounded-md bg-primary px-4 py-2 font-medium text-primary-foreground" type="submit">"Create my domain"</button>
                </form>
            }
        </div>
    })
}

#[derive(Deserialize)]
struct CompleteSignupForm {
    _csrf: String,
    token: String,
    password: String,
    password_confirm: String,
    #[serde(default)]
    website: String,
}

fn default_domain_idempotency_key(user_id: i64) -> String {
    format!("default-domain:{user_id}")
}

fn validate_new_password(password: &str, confirm: &str) -> Result<(), &'static str> {
    if password.chars().count() < MIN_PASSWORD_LEN {
        return Err("Password must be at least 12 characters.");
    }
    if password.chars().count() > 256 {
        return Err("Password is too long.");
    }
    if password != confirm {
        return Err("Passwords do not match.");
    }
    Ok(())
}

#[route(POST "/signup/complete")]
pub async fn signup_complete(cx: &Cx, Form(form): Form<CompleteSignupForm>) -> Result<SeeOther> {
    let state = state(cx);
    if !verify_pre_auth(cx, &form._csrf) {
        set_flash(
            cx,
            "Your form expired. Please try again.",
            cookie_secure(&state),
        );
        return Ok(see_other("/signup"));
    }
    let back_to_form = format!("/verify-email/{}", form.token);
    if let Some(response) = check_bot(cx, &state, &form.website, &back_to_form)? {
        return Ok(response);
    }
    let hash = sha256_hex(&form.token);
    let Some(mut verification) = state
        .db
        .verification_by_token_hash(&hash)
        .await
        .map_err(internal)?
    else {
        set_flash(
            cx,
            "This verification link is not valid.",
            cookie_secure(&state),
        );
        return Ok(see_other("/signup"));
    };
    if verification.consumed_at.is_some() {
        if let Some(user) = state
            .db
            .user_by_email(&verification.email)
            .await
            .map_err(internal)?
            && let Some(existing) = state
                .db
                .signup_by_idempotency_key(&default_domain_idempotency_key(user.id))
                .await
                .map_err(internal)?
        {
            return Ok(see_other(format!("/signup/status/{}", existing.public_id)));
        }
        if let Some(existing) = state
            .db
            .signup_by_idempotency_key(&verification.idempotency_key)
            .await
            .map_err(internal)?
        {
            return Ok(see_other(format!("/signup/status/{}", existing.public_id)));
        }
        set_flash(
            cx,
            "This verification link has already been used.",
            cookie_secure(&state),
        );
        return Ok(see_other("/signin"));
    }
    let now = unix_now();
    if verification.verified_at.is_none() || verification.expires_at <= now {
        set_flash(
            cx,
            "Please verify your email again before continuing.",
            cookie_secure(&state),
        );
        return Ok(see_other("/signup"));
    }
    if let Err(message) = validate_new_password(&form.password, &form.password_confirm) {
        set_flash(cx, message, cookie_secure(&state));
        return Ok(see_other(back_to_form));
    }
    if !state
        .rate_limiter
        .allow(&format!("complete:{}", verification.id), 5, 3600)
    {
        set_flash(
            cx,
            "Too many attempts. Please try again later.",
            cookie_secure(&state),
        );
        return Ok(see_other("/signin"));
    }

    // Email verification is complete. Reserve exactly one default domain per account.
    let user = state
        .db
        .find_or_create_user(&verification.email)
        .await
        .map_err(internal)?;
    let default_key = default_domain_idempotency_key(user.id);
    if let Some(existing) = state
        .db
        .signup_by_idempotency_key(&default_key)
        .await
        .map_err(internal)?
    {
        verification.consumed_at = Some(unix_now());
        if let Err(error) = state.db.update_verification(&verification).await {
            eprintln!("verification consume update failed for existing default signup: {error}");
        }
        set_flash(
            cx,
            "This account already has a default domain. Continue with the existing setup or sign in.",
            cookie_secure(&state),
        );
        return Ok(see_other(format!("/signup/status/{}", existing.public_id)));
    }

    // The Keystone name is derived from the email local part and has no suffix.
    let candidate = default_keystone_domain_name(&verification.email);
    match state.provisioner.find_domain(&candidate).await {
        Ok(None) => {}
        Ok(Some(_)) => {
            set_flash(
                cx,
                format!(
                    "The default domain name \"{candidate}\" is already in use. Please sign up with a different email address."
                ),
                cookie_secure(&state),
            );
            return Ok(see_other("/signup"));
        }
        Err(error) => {
            eprintln!("provisioning availability check failed: {error}");
            set_flash(
                cx,
                "The provisioning service is unavailable. Please try again shortly.",
                cookie_secure(&state),
            );
            return Ok(see_other(back_to_form));
        }
    }
    let keystone_domain_name = candidate;

    let now = unix_now();
    let display_name = default_domain_display_name(&verification.email);
    let signup = Signup {
        id: 0,
        public_id: random_hex(16),
        idempotency_key: default_key.clone(),
        user_id: user.id,
        username: verification.email.clone(),
        kind: "initial".into(),
        display_name,
        keystone_domain_name,
        state: SignupState::Pending.as_str().to_owned(),
        domain_id: None,
        keystone_user_id: None,
        project_id: None,
        needs_password: true,
        attempts: 0,
        next_attempt_at: None,
        last_error_code: None,
        compensation_state: COMPENSATION_NONE.into(),
        created_at: now,
        updated_at: now,
    };
    let signup = match state.db.create_signup(&signup).await {
        Ok(signup) => signup,
        Err(error) => {
            // Unique idempotency key: a concurrent/retried completion won.
            if let Some(existing) = state
                .db
                .signup_by_idempotency_key(&default_key)
                .await
                .map_err(internal)?
            {
                verification.consumed_at = Some(unix_now());
                if let Err(error) = state.db.update_verification(&verification).await {
                    eprintln!(
                        "verification consume update failed for raced default signup: {error}"
                    );
                }
                return Ok(see_other(format!("/signup/status/{}", existing.public_id)));
            }
            return Err(internal(error));
        }
    };
    verification.consumed_at = Some(now);
    if let Err(error) = state.db.update_verification(&verification).await {
        eprintln!("verification consume update failed after signup creation: {error}");
    }
    let password = SecretString::new(form.password.into_boxed_str());
    state.provisioning.spawn_initial(signup.id, password);
    Ok(see_other(format!("/signup/status/{}", signup.public_id)))
}

// ---------------------------------------------------------------------------
// Sign-up progress and password re-entry
// ---------------------------------------------------------------------------

fn step_done(state: &str, step: &str) -> bool {
    let rank = |value: &str| match value {
        "pending" => 0,
        "domain_created" => 1,
        "user_created" => 2,
        "project_created" => 3,
        "roles_assigned" => 4,
        "active" => 5,
        _ => -1,
    };
    rank(state) >= rank(step) && rank(state) >= 0
}

#[page("/signup/status/{public_id}")]
pub async fn signup_status_page(cx: &Cx) -> Result<impl View> {
    let state = state(cx);
    let id = public_id(cx)?.clone();
    let Some(signup) = state.db.signup_by_public_id(&id).await.map_err(internal)? else {
        return Err(not_found().into());
    };
    let csrf = csrf_for_page(cx, &state);
    let current_state = SignupState::parse(&signup.state).unwrap_or(SignupState::Failed);
    let steps = [
        ("Domain created", "domain_created", "pending"),
        ("User created", "user_created", "domain_created"),
        ("First project created", "project_created", "user_created"),
        (
            "Roles assigned (manager, member)",
            "roles_assigned",
            "project_created",
        ),
        ("Account active", "active", "roles_assigned"),
    ];
    let is_active = current_state == SignupState::Active;
    let is_failed = current_state == SignupState::Failed;
    let needs_password = signup.needs_password && current_state.needs_password();
    let domain_name = signup.keystone_domain_name.clone();
    let default_project = default_project_name(&signup.display_name);
    let signin_href = if signup.kind == "initial" {
        format!(
            "/signin?username={}&project={}",
            query_escape(&signup.username),
            query_escape(&default_project),
        )
    } else {
        format!(
            "/signin/domain?username={}&domain={}&project={}&project_domain={}",
            query_escape(&signup.username),
            query_escape(&domain_name),
            query_escape(&default_project),
            query_escape(&domain_name),
        )
    };
    let status_key = format!("status:{}", signup.public_id);
    let failed_cleanup_done = signup.compensation_state == COMPENSATION_COMPLETE;
    Ok(view! {
        <div class="mx-auto max-w-2xl rounded-xl border border-border bg-card p-8 shadow-sm">
            <h1 class="text-2xl font-semibold">"Setting up your domain"</h1>
            <p class="mt-1 text-sm text-muted-foreground">
                "Provisioning runs in the background. This page reads the current state from PostgreSQL."
            </p>
            <div class="mt-6 rounded-lg border border-border p-4">
                <div class="text-xs uppercase tracking-wide text-muted-foreground">"Domain display name"</div>
                <div class="font-medium">(&signup.display_name)</div>
                <div class="mt-3 text-xs uppercase tracking-wide text-muted-foreground">"Keystone domain name"</div>
                <div class="font-mono text-base">(&domain_name)</div>
                <div class="mt-3 text-xs uppercase tracking-wide text-muted-foreground">"Default project"</div>
                <div class="font-mono text-base">(&default_project)</div>
                if is_active {
                    <div class="mt-3 rounded-md bg-primary/10 px-3 py-2 text-sm">
                        "Save this exact domain name. You need it, together with your email as username, to sign in."
                    </div>
                }
            </div>
            if is_failed {
                <div class="mt-6 rounded-lg border border-destructive/40 bg-destructive/10 p-4 text-sm">
                    <div class="font-semibold">"Provisioning failed"</div>
                    if failed_cleanup_done {
                        <p class="mt-1">"Created resources were rolled back in reverse order and the domain was disabled before deletion."</p>
                    } else {
                        <p class="mt-1">"Rollback is still in progress and will be retried."</p>
                    }
                </div>
            } else {
                <ol class="mt-6 flex flex-col gap-2">
                    for (label, step, _prev) in steps.iter() {
                        <li class="flex items-center gap-3 text-sm">
                            if step_done(&signup.state, step) {
                                <span class="inline-flex h-5 w-5 items-center justify-center rounded-full bg-primary text-xs text-primary-foreground">"✓"</span>
                                <span>(*label)</span>
                            } else {
                                <span class="inline-flex h-5 w-5 items-center justify-center rounded-full border border-border text-xs">"·"</span>
                                <span class="text-muted-foreground">(*label)</span>
                            }
                        </li>
                    }
                </ol>
            }
            if is_active {
                <div class="mt-6 flex flex-wrap items-center gap-4">
                    <a class="rounded-md bg-primary px-4 py-2 text-sm font-medium text-primary-foreground" href=(signin_href)>"Sign in to the new domain"</a>
                    <a class="text-sm underline" href=(format!("/signup/status/{}", signup.public_id))>"Refresh status"</a>
                </div>
            } else if is_failed {
                <div class="mt-6 flex items-center gap-4">
                    <a class="text-sm underline" href=(format!("/signup/status/{}", signup.public_id))>"Refresh status"</a>
                </div>
                if failed_cleanup_done {
                    <form method="post" action=(format!("/signup/status/{}/resume", signup.public_id)) class="mt-4 flex flex-col gap-3 rounded-lg border border-border p-4">
                        <input type="hidden" name="_csrf" value=(csrf)>
                        <input type="hidden" name="website" value="">
                        <h2 class="font-semibold">"Retry provisioning"</h2>
                        <p class="text-sm text-muted-foreground">
                            "This reuses the existing reserved sign-up and its domain name. Enter the password for the Keystone user to try again without creating a second domain."
                        </p>
                        <label class="flex flex-col gap-1 text-sm font-medium">
                            "Password"
                            <input class="rounded-md border border-border bg-background px-3 py-2" type="password" name="password" minlength="12" autocomplete="current-password" required="">
                        </label>
                        <button class="rounded-md bg-primary px-4 py-2 text-sm font-medium text-primary-foreground" type="submit">"Retry provisioning"</button>
                    </form>
                }
            } else if needs_password {
                <form method="post" action=(format!("/signup/status/{}/resume", signup.public_id)) class="mt-6 flex flex-col gap-3 rounded-lg border border-border p-4">
                    <input type="hidden" name="_csrf" value=(csrf)>
                    <input type="hidden" name="website" value="">
                    <h2 class="font-semibold">"Continue provisioning"</h2>
                    <p class="text-sm text-muted-foreground">
                        "The worker was interrupted before creating your Keystone user, so the password is no longer in memory. Enter it again to resume at the first incomplete step without duplicating resources."
                    </p>
                    <label class="flex flex-col gap-1 text-sm font-medium">
                        "Password"
                        <input class="rounded-md border border-border bg-background px-3 py-2" type="password" name="password" minlength="12" autocomplete="current-password" required="">
                    </label>
                    <button class="rounded-md bg-primary px-4 py-2 text-sm font-medium text-primary-foreground" type="submit">"Resume provisioning"</button>
                </form>
            } else {
                <div class="mt-6 flex items-center gap-4">
                    <a class="text-sm underline" href=(format!("/signup/status/{}", signup.public_id))>"Refresh status"</a>
                    <span class="text-xs text-muted-foreground">"Refresh to see the next state."</span>
                </div>
            }
            if is_active {
                <p class="mt-4 text-xs text-muted-foreground">
                    "Provisioning state: " (&signup.state) " · domain, user, project and roles are active."
                </p>
            }
            if !is_active && !is_failed {
                <p class="mt-4 text-xs text-muted-foreground">"Current state: " (&signup.state)</p>
            }
            <span class="hidden">(status_key)</span>
        </div>
    })
}

#[derive(Deserialize)]
struct SignupResumeForm {
    _csrf: String,
    password: String,
    #[serde(default)]
    website: String,
}

#[route(POST "/signup/status/{public_id}/resume")]
pub async fn signup_resume(cx: &Cx, Form(form): Form<SignupResumeForm>) -> Result<SeeOther> {
    let state = state(cx);
    let id = public_id(cx)?.clone();
    let status_url = format!("/signup/status/{id}");
    if !verify_pre_auth(cx, &form._csrf) {
        set_flash(
            cx,
            "Your form expired. Please try again.",
            cookie_secure(&state),
        );
        return Ok(see_other(status_url));
    }
    if let Some(response) = check_bot(cx, &state, &form.website, &status_url)? {
        return Ok(response);
    }
    let Some(mut signup) = state.db.signup_by_public_id(&id).await.map_err(internal)? else {
        return Err(not_found().into());
    };
    let current_state = SignupState::parse(&signup.state).unwrap_or(SignupState::Failed);
    let password_resume = current_state.needs_password() && signup.needs_password;
    let failed_retry =
        current_state == SignupState::Failed && signup.compensation_state == COMPENSATION_COMPLETE;
    if !password_resume && !failed_retry {
        let message = if current_state == SignupState::Failed {
            "Rollback is still in progress. Refresh this page and try again once it completes."
        } else {
            "This sign-up does not need a password right now."
        };
        set_flash(cx, message, cookie_secure(&state));
        return Ok(see_other(status_url));
    }
    if !state
        .rate_limiter
        .allow(&format!("resume:{}", signup.public_id), 5, 600)
    {
        set_flash(
            cx,
            "Too many attempts. Please try again later.",
            cookie_secure(&state),
        );
        return Ok(see_other(status_url));
    }
    if let Err(message) = validate_new_password(&form.password, &form.password) {
        set_flash(cx, message, cookie_secure(&state));
        return Ok(see_other(status_url));
    }
    if failed_retry {
        if !reset_failed_signup_for_retry(&mut signup) {
            set_flash(
                cx,
                "This sign-up cannot be retried right now.",
                cookie_secure(&state),
            );
            return Ok(see_other(status_url));
        }
        state.db.update_signup(&signup).await.map_err(internal)?;
    }
    let password = SecretString::new(form.password.into_boxed_str());
    state.provisioning.spawn_resume(signup.id, Some(password));
    set_flash(cx, "Provisioning resumed.", cookie_secure(&state));
    Ok(see_other(status_url))
}

// ---------------------------------------------------------------------------
// Signed-in "create another domain"
// ---------------------------------------------------------------------------

#[derive(Deserialize)]
struct DomainNewForm {
    _csrf: String,
    display_name: String,
    password: String,
    password_confirm: String,
    #[serde(default)]
    website: String,
}

#[page("/domains/new")]
pub async fn domain_new_page(cx: &Cx) -> Result<impl View> {
    let state = state(cx);
    let active = state.require_session(cx).await?;
    let csrf = active.csrf_token.clone();
    Ok(view! {
        <div class="mx-auto max-w-lg rounded-xl border border-border bg-card p-8 shadow-sm">
            <h1 class="text-2xl font-semibold">"Create another domain"</h1>
            <p class="mt-1 text-sm text-muted-foreground">
                "A domain is a separate billing and resource boundary with its own Keystone user and first project. Your email stays your username. The first project name is derived from the domain display name, for example Second Domain becomes second-domain."
            </p>
            <form method="post" action="/domains/new" class="mt-6 flex flex-col gap-4">
                <input type="hidden" name="_csrf" value=(csrf)>
                <div class="hidden" aria-hidden="true">
                    <label>"Website" <input type="text" name="website" tabindex="-1" autocomplete="off"></label>
                </div>
                <label class="flex flex-col gap-1 text-sm font-medium">
                    "New domain display name"
                    <input class="rounded-md border border-border bg-background px-3 py-2" type="text" name="display_name" minlength="2" maxlength="80" required="">
                </label>
                <label class="flex flex-col gap-1 text-sm font-medium">
                    "Password for the Keystone user in this domain"
                    <input class="rounded-md border border-border bg-background px-3 py-2" type="password" name="password" minlength="12" autocomplete="new-password" required="">
                </label>
                <label class="flex flex-col gap-1 text-sm font-medium">
                    "Confirm password"
                    <input class="rounded-md border border-border bg-background px-3 py-2" type="password" name="password_confirm" minlength="12" autocomplete="new-password" required="">
                </label>
                <p class="text-xs text-muted-foreground">
                    "Your current password is not kept, so it cannot be reused automatically. The new domain gets its own Keystone user with the password you enter here."
                </p>
                <button class="rounded-md bg-primary px-4 py-2 font-medium text-primary-foreground" type="submit">"Create domain"</button>
            </form>
        </div>
    })
}

#[route(POST "/domains/new")]
pub async fn domain_new_submit(cx: &Cx, Form(form): Form<DomainNewForm>) -> Result<SeeOther> {
    let state = state(cx);
    let active = state.require_session(cx).await?;
    if !verify_session(&active, &form._csrf) {
        set_flash(
            cx,
            "Your form expired. Please try again.",
            cookie_secure(&state),
        );
        return Ok(see_other("/domains/new"));
    }
    if let Some(response) = check_bot(cx, &state, &form.website, "/domains/new")? {
        return Ok(response);
    }
    let display_name = form.display_name.trim().to_owned();
    if !(2..=80).contains(&display_name.chars().count()) {
        set_flash(
            cx,
            "Enter a domain display name between 2 and 80 characters.",
            cookie_secure(&state),
        );
        return Ok(see_other("/domains/new"));
    }
    if let Err(message) = validate_new_password(&form.password, &form.password_confirm) {
        set_flash(cx, message, cookie_secure(&state));
        return Ok(see_other("/domains/new"));
    }
    if !state
        .rate_limiter
        .allow(&format!("new-domain:{}", active.keystone.user_id), 5, 3600)
    {
        set_flash(
            cx,
            "Too many domain creation attempts. Please try again later.",
            cookie_secure(&state),
        );
        return Ok(see_other("/domains/new"));
    }
    let Some(user) = state
        .db
        .user_by_email(&normalize_email(&active.keystone.username))
        .await
        .map_err(internal)?
    else {
        set_flash(
            cx,
            "No Ti Kloud account is linked to this Keystone user.",
            cookie_secure(&state),
        );
        return Ok(see_other("/proof"));
    };
    let usage = state.db.domain_usage(user.id).await.map_err(internal)?;
    if usage >= state.config.domain_cap {
        set_flash(
            cx,
            "Domain limit reached for this account.",
            cookie_secure(&state),
        );
        return Ok(see_other("/domains/new"));
    }
    // The Keystone name is the display-name slug without any random suffix.
    let candidate = keystone_domain_name(&display_name);
    match state.provisioner.find_domain(&candidate).await {
        Ok(None) => {}
        Ok(Some(_)) => {
            set_flash(
                cx,
                format!(
                    "The domain name \"{candidate}\" is already in use. Choose a different display name."
                ),
                cookie_secure(&state),
            );
            return Ok(see_other("/domains/new"));
        }
        Err(error) => {
            eprintln!("provisioning availability check failed: {error}");
            set_flash(
                cx,
                "The provisioning service is unavailable. Please try again shortly.",
                cookie_secure(&state),
            );
            return Ok(see_other("/domains/new"));
        }
    }
    let keystone_domain_name = candidate;
    let now = unix_now();
    let signup = Signup {
        id: 0,
        public_id: random_hex(16),
        idempotency_key: format!("additional:{}", random_hex(16)),
        user_id: user.id,
        username: user.email.clone(),
        kind: "additional".into(),
        display_name,
        keystone_domain_name,
        state: SignupState::Pending.as_str().to_owned(),
        domain_id: None,
        keystone_user_id: None,
        project_id: None,
        needs_password: true,
        attempts: 0,
        next_attempt_at: None,
        last_error_code: None,
        compensation_state: COMPENSATION_NONE.into(),
        created_at: now,
        updated_at: now,
    };
    let signup = state.db.create_signup(&signup).await.map_err(internal)?;
    let password = SecretString::new(form.password.into_boxed_str());
    state.provisioning.spawn_initial(signup.id, password);
    Ok(see_other(format!("/signup/status/{}", signup.public_id)))
}
