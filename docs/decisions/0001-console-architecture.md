# ADR 0001: Ti Kloud Console architecture

- **Status:** Proposed — supersedes the earlier generic OpenStack console design
- **Date:** 2026-12-20

## Context

Ti Kloud is a managed PaaS cloud provider based in La Réunion. The Console at
`console.tikloud.org` is the web application where customers manage their
organizations, members, projects and PaaS resources. Customers authenticate
with Ti Kloud accounts, not OpenStack/Keystone credentials.

The Console is not a Horizon clone. It must expose a customer-level product
while the underlying platform uses OpenStack through the Rust client
foundation. Product direction, tenancy and bilingual scope are recorded in
[`tikloud/tikloud`](https://github.com/tikloud/tikloud#documentation).

## Decision

1. **Separate customer product from infrastructure.** The Console calls a
   Ti Kloud control-plane/platform API. Only the control plane holds OpenStack
   service credentials and uses `openstack-core`/service clients. Browsers never
   receive OpenStack tokens or credentials.
2. **Ti Kloud accounts as the identity.** Sign-up/login/verification/password
   reset/sessions belong to Ti Kloud. Keystone is internal infrastructure.
   Organization SSO and MFA are later extensions.
3. **Organization/project tenancy.** Model account → organization membership →
   project → PaaS resources, with quotas, operations, audit and usage. Billing
   is a later phase.
4. **One Rust process with a framework-independent domain layer.**
   - `console` web crate: Topcoat pages/components/assets + Axum `/api/v1`
     Console BFF and operational endpoints.
   - `console-core` domain crate: accounts/sessions, organizations, projects,
     resources, operations, control-plane client, preferences, audit. No
     Topcoat/Axum dependency.
   - Toasty persistence (PostgreSQL production; SQLite dev/tests).
   - Tokio tasks for email jobs, operation polling/refresh and cleanup.
5. **Bilingual customer experience.** French default with English available;
   UI, emails and public/customer-facing content designed for both languages;
   repository documentation is maintained in English.
6. **Control-plane boundary explicit.** Repo/deployment split is decided during
   implementation; a first slice may co-locate control-plane modules behind a
   dedicated API boundary, but UI never talks to OpenStack directly.
7. **Billing deferred.** Design data space for usage/plans/invoices without
   exposing payment or fake billing UI before a dedicated phase.
8. **Compatibility spike first.** Validate Topcoat/Axum composition, Toasty
   portability, sessions/CSRF/i18n, control-plane client and operation flow
   before committing production code.

## Consequences

### Positive

- Customer UX matches Ti Kloud's managed PaaS product rather than OpenStack
  internals.
- Ti Kloud accounts and control-plane authorization allow organization/project
  tenancy and future SSO without exposing Keystone.
- OpenStack service credentials stay in a restricted control-plane/vault
  boundary.
- Bilingual design and server-rendered Topcoat pages provide a consistent,
  accessible experience.
- Domain layer remains testable and independent of web framework churn.

### Negative and risks

- Requires a control plane/platform API in addition to Console—more scope than
  a thin OpenStack dashboard.
- Identity ownership (Console vs external IdP vs control plane) must be decided;
  dual writes between Console and control-plane databases are a risk to avoid.
- Topcoat is pre-1.0/experimental and must be isolated/pinned.
- Bilingual content doubles review work; incomplete translations are a product
  defect.
- Billing/legal/data-residency/compliance commitments require dedicated work
  before launch.

### Mitigations

- Compatibility spike and documented control-plane API contract before UI
  feature build-out.
- One authoritative owner per entity; projections only where safe.
- Tenant-isolation and secret-canary tests; security review before real
  credentials.
- Product catalog/claims reviewed in both languages and recorded globally before
  publication.

## Alternatives considered

- **Generic Horizon-style OpenStack dashboard:** rejected; forces OpenStack
  vocabulary/credentials on customers and does not model Ti Kloud
  organizations/projects/PaaS.
- **Direct browser-to-OpenStack with user Keystone tokens:** rejected; conflicts
  with Ti Kloud accounts, token exposure and PaaS abstraction.
- **Monolithic Console talking directly to OpenStack:** rejected for the target
  architecture; control plane may start co-located but must remain a service
  boundary so provisioning/credentials are not spread into UI code.
- **Separate SPA + JSON API:** rejected for the first slice; Topcoat
  server-rendered UI keeps one Rust toolchain and avoids duplicating state/auth.

## Follow-up decisions

- Control-plane repository/deployment boundary and API contract.
- Identity implementation (owned accounts vs OIDC provider) and account/org/
  project ownership split.
- Launch PaaS catalog and first resource type(s).
- Organization-to-OpenStack project/service-credential mapping.
- Landing/Ti Kloud domain ownership, hosting and email provider.
- Billing architecture (later phase).
