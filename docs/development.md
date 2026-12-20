# Development

## Current state

Design documentation only. There is no Cargo workspace, Rust code, migration,
generated asset, CI workflow or deployment configuration. The first
implementation task is the compatibility spike; this document is the design
baseline it validates.

The Console is the Ti Kloud customer web application at `console.tikloud.org`,
not a generic OpenStack dashboard. Product context is in the
[global Ti Kloud documentation](https://github.com/tikloud/tikloud#documentation).

## Planned workspace layout

```text
console/
├── crates/
│   ├── console/                 # Console web binary and presentation
│   │   ├── src/
│   │   │   ├── main.rs
│   │   │   ├── app/             # Topcoat pages/layouts (account, orgs, projects)
│   │   │   ├── api/             # Axum /api/v1 Console BFF + health
│   │   │   ├── middleware/      # locale, session, CSRF, request IDs, headers
│   │   │   └── views/           # view models, localized labels/components
│   │   ├── assets/
│   │   └── i18n/                # fr/en message catalogs, email templates
│   └── console-core/            # domain + persistence + control-plane client
│       ├── src/
│       │   ├── accounts.rs
│       │   ├── sessions.rs
│       │   ├── organizations.rs
│       │   ├── projects.rs
│       │   ├── resources.rs
│       │   ├── operations.rs
│       │   ├── control_plane.rs
│       │   ├── audit.rs
│       │   └── preferences.rs
│       └── migrations/
├── docs/
├── Cargo.toml
├── Cargo.lock
├── rust-toolchain.toml
└── Topcoat.toml                  # if required by the pinned Topcoat version
```

`console-core` must not depend on Topcoat or Axum. The control-plane API client
is an adapter boundary; Console never imports OpenStack client crates for
browser-facing operations. If a first slice co-locates control-plane modules,
they live behind a separate API/service module and can be extracted later.

## Version policy

- Console application uses independent semantic versions starting at `0.1.0`
  for the first executable release.
- Supported OpenStack release (2026.2 initially) and client foundation versions
  are recorded for control-plane compatibility; Console versions do not mirror
  OpenStack service versions.
- Topcoat is pre-1.0 and experimental: pin an exact version, commit
  `Cargo.lock`, and treat Topcoat upgrades as deliberate UI migrations.
- Dependabot may propose grouped patch/minor updates; major Topcoat/Axum/Toasty
  upgrades require review and regression tests.
- The Console is deployed at `console.tikloud.org`; the landing page is a
  separate repository/product at `tikloud.org`.

## Compatibility spike

Before production code, build a small proof-of-concept proving the risky
assumptions:

1. **Single-process web composition:** pinned Topcoat pages plus Axum
   `/api/v1`/`/healthz` routes share state and middleware (request ID, tracing,
   security headers, body limits).
2. **Sessions and i18n:** a Ti Kloud-account-style session persisted through
   Toasty; locale selection (`fr` default, `en`), locale-preserving language
   switch and localized validation errors.
3. **CSRF:** at least one HTML form and one JSON BFF mutation reject missing/
   invalid tokens and cross-origin requests.
4. **Toasty portability:** account/session/org/project/operation models and
   migrations run on SQLite and PostgreSQL, including unique constraints,
   composite tenant indexes, JSON projections and lease-style updates.
5. **Control-plane boundary:** a typed API client adapter with service auth,
   request ID propagation, error mapping and idempotency key support tested
   against a mock server.
6. **Async operation flow:** submit a mock provisioning action, persist/read an
   operation, poll/refresh to terminal state and render its timeline.
7. **Assets:** Topcoat Tailwind/asset build path without an unavoidable Node
   runtime, or the required tooling documented if unavoidable.

The spike outcome is recorded in a decision note and reflected in these docs.

## Local development (planned)

Once code exists:

1. Configure database URL, encryption/signing keys, control-plane API base URL/
   service credentials and public base URL (`http://localhost:...` in dev).
2. Run Toasty migrations against SQLite (default) or a PostgreSQL container.
3. Start the single Console binary with a mock control-plane server.
4. Exercise sign-up (captured email/log transport in dev), organization/project
   flows and operation polling.
5. Run `cargo test` for domain/web tests.

Environment variables/secrets are documented when the scaffold exists; no real
customer/control-plane credentials in development or committed config.

## Testing strategy

### Domain unit tests

- Account sign-up/verification/password reset rules and rate limits.
- Organization membership/invitation/last-owner invariants.
- Project slug uniqueness/tenant isolation.
- Role permission matrix for organization/project actions.
- Control-plane error/request ID mapping and operation state transitions.
- Encryption/token hashing/AAD binding.

### Persistence tests

- Migrations from empty/previous schema on SQLite and PostgreSQL.
- CRUD/query tests for accounts, sessions, organizations, memberships,
  invitations, projects, memberships, projections, operations, audit.
- Tenant-isolation tests across organizations/projects.
- Lease/claim concurrency tests for jobs/operation polling.

### Web/API tests

- Axum BFF tests with `tower::ServiceExt` against ephemeral DB + mock control
  plane.
- Session cookie attributes, rotation, expiry, sign-out, CSRF/origin rejection.
- Role-aware access: viewer/developer/admin/owner and cross-tenant denial.
- Bilingual rendering: every customer-facing string has `fr` and `en`; language
  switch preserves route; localized emails; missing-key CI failure.
- Topcoat page/handler render tests where supported; optional browser smoke
  tests later (sign-up→org→project→operation using mock services).
- Security canary tests ensure passwords/tokens/secrets never appear in HTML,
  JSON errors, logs or audit.

### Control-plane contract tests

- Mock control-plane server covers success, validation errors, quota exceeded,
  401/403, 429/Retry-After, 5xx, timeout, idempotent duplicate and malformed
  responses.
- Error messages/request IDs are propagated safely without leaking provider
  internals.

### Live tests

Not part of pull-request CI. Any live cloud/control-plane smoke tests are
opt-in with dedicated disposable accounts, protected environment secrets and
read-only defaults. No customer data.

## Continuous integration (planned)

Once scaffold exists, per PR:

- `cargo fmt --all -- --check`
- `cargo clippy --locked --workspace --all-targets -- -D warnings`
- `cargo test --locked --workspace`
- SQLite + PostgreSQL persistence/web tests
- i18n message completeness checks (FR/EN keys, templates)
- Topcoat formatting/asset checks once UI exists
- `cargo doc --locked --workspace --no-deps`
- `cargo-deny` or equivalent advisory/license checks
- Markdown link checks for docs

Branch protection requires CI and PRs; Dependabot covers Cargo/Actions once
present. Topcoat/Toasty upgrades require UI/persistence tests and are never
auto-merged.

## Documentation maintenance

- Console design lives in this repository; product scope/global tenancy/security
  are summarized from `tikloud/tikloud`.
- Public product facts (catalog, pricing, availability, legal wording) must be
  updated in global docs first, then Console/landing copy.
- Customer-facing UI/emails/public copy are bilingual French/English;
  repository documentation is maintained in English.
- Update this documentation when the compatibility spike or implementation
  changes an assumption.

## Definition of ready for implementation

- Compatibility spike exit criteria met and recorded.
- Control-plane boundary/API contract and identity ownership decided.
- Launch PaaS resource type(s) approved for the first slice.
- Toasty migration strategy validated on SQLite/PostgreSQL.
- Security review of account/session/CSRF/role model and control-plane service
  auth completed.
- Bilingual content/i18n workflow and legal pages plan approved.
- CI/Dependabot/branch protection approved for the new code repository state.
