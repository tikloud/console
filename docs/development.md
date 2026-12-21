# Development

> **Milestone 1 implementation note.** The repository now contains the Topcoat
> application at its root (`Cargo.toml`, `src/`, `build.rs`, `styles.css`).
> It implements Keystone sign-up/provisioning and password sign-in directly,
> with Toasty/PostgreSQL for sign-up and mapping state and an in-memory session
> store. Run instructions and current limits are in the root `README.md`.
> The workspace layout below remains the target when the Axum API split is
> introduced.

## Current state

Milestone 1 authentication scaffolding exists. There is not yet an Axum REST
API repository, checked-in migration set, CI workflow, Dependabot or deployment
configuration. The Topcoat app currently talks to Keystone through the tikloud
Rust client; moving that integration behind the Axum API remains the next
architectural step.

The Console is the Ti Kloud customer Topcoat web application at
`console.tikloud.org`, not a generic OpenStack dashboard. Product context is in
the [global Ti Kloud documentation](https://github.com/tikloud/tikloud#documentation).

## Architecture ownership

- **Console repo (this):** Topcoat web app, pages/components/forms/assets,
  browser session/CSRF, i18n, server-side typed REST API client. No domain
  tables, no Toasty models, no OpenStack clients.
- **Ti Kloud REST API services repo (TBD):** Axum services, Toasty models and
  migrations, PostgreSQL, identity/tenancy/quotas/resources/operations/usage/
  audit, background provisioning workers, encrypted OpenStack service
  credentials, Rust OpenStack clients. The API is also the basis for a future
  public automation API.

## Planned Console workspace layout

```text
console/
├── crates/
│   ├── console-web/             # Topcoat binary/web app
│   │   ├── src/
│   │   │   ├── main.rs
│   │   │   ├── app/             # Topcoat pages/layouts (account, orgs, projects)
│   │   │   ├── middleware/      # sessions, CSRF/Origin, locale, request IDs, headers
│   │   │   ├── views/           # view models, localized labels/components
│   │   │   └── api_client/      # typed client for Axum REST API
│   │   ├── assets/
│   │   └── i18n/                # fr/en UI message catalogs
│   └── api-contract/            # optional generated/shared DTO/client bindings
├── docs/
├── Cargo.toml
├── Cargo.lock
├── rust-toolchain.toml
└── Topcoat.toml                 # if required by pinned Topcoat version
```

The exact files are illustrative. Console must not depend on `openstack-*`
crates, Toasty/API database models, or provisioning workers. The REST API
repository has its own workspace/CI/deployment (Axum + Toasty + PostgreSQL).

## Version policy

- Console Topcoat application uses independent semantic versions starting at
  `0.1.0` for the first executable release.
- Supported OpenStack release (2026.2 initially) and client foundation versions
  are recorded for API/control-plane compatibility; Console versions do not
  mirror OpenStack service versions.
- Axum REST API services are versioned independently (API/repo TBD); its
  `/api/v1` contract is versioned for Topcoat and future public clients.
- Topcoat is pre-1.0/experimental: pin an exact version, commit `Cargo.lock`, and
  treat Topcoat upgrades as deliberate UI migrations. Axum/Toasty upgrades belong
  to API repo dependency management.
- Dependabot may propose grouped patch/minor updates; major Topcoat upgrades
  require review and UI regression tests.

## Compatibility spikes

### A. Topcoat web app (this repo)

1. Topcoat rendering/routing/assets/Tailwind without an unavoidable Node
   runtime (or required tooling documented).
2. Browser session storage: signed/encrypted cookie vs minimal Topcoat session
   store; rotation, expiry, CSRF synchronizer tokens, Origin checks.
3. French/English locale selection (French default), language switch preserving
   route/section, localized validation/error rendering, `<html lang>` switching.
4. Server-side REST API client with mTLS/signed service auth, actor/tenant
   context propagation, timeout/retry/idempotency-key mapping against mock Axum
   API.
5. Sign-in flow with Axum identity mock: login assertion/session exchange,
   logout/revocation, 401 handling.
6. Page/form flows (sign-up→org→project→operation) with mock API, including
   CSRF rejection and role-aware UI states.
7. Deployable `console.tikloud.org` web process with `/healthz`/`/readyz`
   (web/session health only).

### B. Axum REST API services (separate repo, TBD)

- Axum routing/middleware/service auth, Toasty migrations on SQLite/PostgreSQL,
  identity/password hashing/verification/reset/invitation tokens, org/project
  tenancy and role enforcement, operations/provisioning workers, OpenStack
  client integration and encrypted service-credential vault.
- API contract/OpenAPI and typed client generation.

The spike outcomes are recorded in decision notes and reflected in docs.

## Local development (planned)

Once code exists:

1. Configure Topcoat public origin, session keys/storage, REST API base URL and
   service-auth credentials/mTLS certs.
2. Start the mock Axum API (contract tests) or a local API service.
3. Run the Console Topcoat binary locally; exercise sign-up/login/org/project
   flows, language switch, CSRF and operation polling.
4. Run `cargo test` for web/domain-client tests.

No real customer/API/OpenStack credentials in development or committed config.

## Testing strategy

### Console Topcoat tests

- Page/component/form render tests (French and English) where Topcoat supports
  handler/view testing.
- Browser session cookie attributes, rotation, expiry, sign-out and CSRF/Origin
  rejection.
- i18n completeness: every customer-facing key exists in FR and EN; language
  switch preserves route/section; emails/links point to console.tikloud.org.
- Role-aware UI states from mock API DTOs (viewer/developer/admin/owner,
  last-owner guard, cross-tenant 403/404 rendering).
- REST API client contract tests against a mock Axum API: timeouts, retries for
  idempotent reads, 401/403/404/409/422/429/5xx mapping, idempotency keys,
  request/tenant context propagation.
- Secret canary tests ensure passwords/cookies/CSRF/invitation tokens/API
  service credentials never appear in HTML/logs/errors.
- Optional browser smoke tests (Playwright or equivalent) once UI exists.

### API-side tests (separate repo)

Axum endpoint tests, Toasty SQLite/PostgreSQL migrations, tenant-isolation,
password hashing/token expiry, organization/invitation invariants, operation
workers/lease recovery, OpenStack adapters with mock servers, quota/usage.
Console PR CI does not run the API database unless a pinned test double/contract
package is used.

### Live tests

Not part of pull-request CI. Opt-in only with dedicated disposable accounts,
protected secrets, no customer data.

## Continuous integration (planned)

Once scaffold exists, per PR:

- `cargo fmt --all -- --check`
- `cargo clippy --locked --workspace --all-targets -- -D warnings`
- `cargo test --locked --workspace`
- i18n key/template completeness checks (FR/EN)
- Topcoat formatting/asset checks
- `cargo doc --locked --workspace --no-deps`
- `cargo-deny`/advisory checks
- Markdown link checks
- API contract tests against the pinned mock/API version

Branch protection requires CI and PRs; Dependabot covers Cargo/Actions once
present. Topcoat upgrades require UI regression checks and are never auto-merged.

## Documentation maintenance

- Console design docs live in this repository; global product/tenancy/security
  are summarized from `tikloud/tikloud`.
- Public product facts (catalog, pricing, availability, legal wording) update in
  global docs first, then Console copy.
- Customer-facing UI/emails/public copy are planned bilingual French/English;
  repository documentation is maintained in English. Do not add French design
  docs unless explicitly requested.
- Update this documentation when the spikes/implementation change assumptions.

## Definition of ready for implementation

- Topcoat web-app spike criteria met and recorded.
- Axum REST API contract/versioning and service-auth/login-assertion protocol
  agreed with the API team/repo.
- Topcoat browser-session storage choice approved with security review.
- First launch PaaS resource type(s)/UI flows approved.
- Bilingual UI/email content workflow approved.
- CI/Dependabot/branch protection approved for code.
