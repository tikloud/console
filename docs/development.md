# Development

## Current state

This repository is documentation-only. There is no Cargo workspace, database
migration, generated client or CI workflow yet. The first implementation task
is the compatibility spike; the documents here are the design baseline it
validates.

## Planned workspace layout

```text
console/
├── crates/
│   ├── console/                 # binary + web layer
│   │   ├── src/
│   │   │   ├── main.rs
│   │   │   ├── app/             # Topcoat pages/layouts
│   │   │   ├── api/             # Axum /api/v1 and operational routes
│   │   │   ├── middleware/      # sessions, CSRF, request IDs, security headers
│   │   │   └── views/           # shared view models and components
│   │   └── assets/
│   └── console-core/            # framework-independent domain and persistence
│       ├── src/
│       │   ├── identity.rs
│       │   ├── clouds.rs
│       │   ├── vault.rs
│       │   ├── sessions.rs
│       │   ├── inventory.rs
│       │   ├── operations.rs
│       │   ├── sync.rs
│       │   ├── audit.rs
│       │   └── preferences.rs
│       └── migrations/
├── docs/
├── Cargo.toml
├── Cargo.lock
├── rust-toolchain.toml
└── Topcoat.toml                  # if required by the pinned Topcoat version
```

The exact files are illustrative. The dependency direction is not:
`console-core` must remain free of Topcoat and Axum types.

## Version policy

- Application releases use independent semantic versions, starting at
  `0.1.0` for the first executable release.
- Documentation records the supported OpenStack release (`2026.2` initially)
  and the pinned versions of the Rust clients.
- Topcoat is pre-1.0 and experimental. Pin an exact version in `Cargo.toml`,
  commit `Cargo.lock`, and treat major/minor Topcoat upgrades as deliberate
  migrations with UI regression checks.
- Axum, Tokio, Toasty and the OpenStack clients are pinned by lockfile.
  Dependabot may propose grouped patch/minor updates; major updates require
  review and tests.
- The OpenStack clients are consumed by their GitHub release tags (for example
  Nova `v34.1.0`), never by copying generated source into this repository.

## Compatibility spike

The spike is a throwaway or small proof-of-concept branch/binary that answers
concrete questions before production code starts. Exit criteria:

1. **Single process composition**
   - A Topcoat application and an Axum `/api/v1` + `/healthz` route surface run
     in one process with shared state.
   - A request ID, tracing layer, security-header layer and body limit apply to
     both page and API routes.
   - Record the chosen composition pattern and any Topcoat/Axum constraints.
2. **Session storage**
   - A Topcoat session survives across requests using a custom store backed by
     Toasty.
   - Session rotation, expiry and deletion work.
   - CSRF strategy is demonstrated for at least one HTML form and one JSON
     mutation.
3. **Toasty portability**
   - The same model definitions and migrations run against SQLite and
     PostgreSQL.
   - JSON payload storage, composite unique constraints, indexes and
     lease-style guarded updates behave correctly on both.
   - Migration locking/behaviour with two workers is understood.
4. **OpenStack client integration**
   - `openstack-keystone` login works against a mock Keystone server and
     supplies a `TokenProvider` consumed by Nova/Glance/Neutron/Cinder clients.
   - A cache refresh lists one resource type from a mock service and writes a
     projection through Toasty.
   - A mutation records an operation, handles an error with request ID and
     schedules a targeted refresh.
5. **Assets and UI**
   - Topcoat's asset pipeline and Tailwind setup build without a Node toolchain
     (or the required Node tooling is documented if unavoidable).
   - At least one interactive shard/signal pattern and one non-JavaScript form
     fallback are verified.
6. **Background work**
   - A Tokio worker claims a Toasty-backed run, handles graceful shutdown and
     is reclaimed after an abandoned lease.

The spike result is recorded in a short decision note under `docs/decisions/`
and reflected in these documents before implementation begins.

## Local development (planned)

Once code exists, a typical local loop is expected to be:

1. Configure the database URL and a development encryption key through
   environment variables.
2. Run migrations against a local SQLite file or a PostgreSQL container.
3. Start the single console binary, optionally against a mock OpenStack server
   or a development cloud.
4. Run `cargo test` for domain and web tests.

Exact commands and environment variable names will be added when the
application scaffold exists. Secrets must not be committed, including
development encryption keys or seeded cloud credentials.

## Testing strategy

### Domain unit tests

- Intent validation (which actions are allowed for which resource states).
- Scope isolation and cache query semantics.
- Encryption/decryption round trips, key version selection and AAD binding.
- Error classification from OpenStack status/body/request ID.
- Freshness and backoff calculations with a controllable clock.

### Persistence tests

- Run migrations from an empty database and from the previous schema version.
- CRUD and query tests for every Toasty model with SQLite.
- A smaller PostgreSQL suite running the same critical paths, including
  concurrency/lease tests.
- Tests that deleting/rebuilding a cloud's projections never touches another
  cloud or project.

### OpenStack adapter tests

- Use a mock HTTP server (for example `wiremock`) with captured/synthetic
  OpenStack responses for Keystone, Nova, Glance, Neutron and Cinder.
- Cover success, 4xx errors with request IDs, 429 with `Retry-After`, 5xx,
  malformed responses, timeouts and cancellation.
- Assert the exact `X-Auth-Token` header is sent by clients and never appears
  in logs or error objects.

### Web tests

- Call Axum API routes through a `tower::ServiceExt` request against an
  ephemeral database and mock OpenStack.
- Test Topcoat handlers/pages for status, rendered key content, form errors and
  redirects where the framework supports handler-level rendering tests.
- Check cookie attributes, CSRF rejection, session fixation/rotation and
  cross-cloud/cross-project isolation.
- Browser-driven end-to-end tests (for example Playwright) are optional for the
  first slice because of the additional runtime; if added, they cover login,
  one list refresh, one action flow and sign-out with a mock OpenStack.

### Live-cloud tests

Opt-in only, configured through environment secrets and a manual/scheduled
workflow. They run read-only smoke checks by default and destructive actions
only against disposable resources on a dedicated test project. Pull requests
never require live OpenStack credentials.

### Secret canary tests

Seed distinctive fake passwords/tokens and assert they never appear in
rendered HTML, API errors, tracing output or audit records.

## Continuous integration (planned, not created yet)

Once the scaffold exists, per pull request CI should run:

- `cargo fmt --all -- --check`
- `cargo clippy --locked --workspace --all-targets -- -D warnings`
- `cargo test --locked --workspace`
- persistence tests against SQLite and a PostgreSQL service container
- Topcoat formatting/asset checks once UI code exists
- `cargo doc --locked --workspace --no-deps`
- dependency/license/advisory checks such as `cargo-deny`
- documentation link checking for this repository's markdown

Branch protection should require the CI job and pull requests. Dependabot should
cover Cargo and GitHub Actions, grouped for minor/patch updates. Topcoat and
Toasty upgrades should run the UI and persistence suites and never auto-merge.

## Release process (planned)

- Tag releases as `vX.Y.Z` matching `Cargo.toml`.
- Build and publish a container image only after the application exists and a
  deployment design is reviewed.
- Release notes summarize console changes and the supported OpenStack release
  and client versions.
- Database migrations are included in the release and must be forward-compatible
  enough for rolling deployments, or the deployment guide must require a
  maintenance window.

## Documentation changes

Keep design documents synchronized with implementation decisions. When the
spike or implementation changes a decision:

1. update the relevant document in the same pull request as the code change;
2. add or update a decision record when the change alters a cross-cutting
   choice;
3. remove stale "planned" or "spike-dependent" labels once verified.

## Definition of ready for implementation

- Compatibility spike exit criteria are met and recorded.
- Pinned Topcoat/Axum/Toasty versions and composition pattern are known.
- Toasty migration strategy is validated on both target databases.
- The client facade methods needed for login, project switch and the first read
  views exist in released client tags.
- CI, Dependabot and branch-protection setup is approved for the new repository.
- Security review signs off on session, CSRF and vault design before real
  credentials are accepted.
