# ADR 0001: Ti Kloud Console architecture

- **Status:** Proposed — supersedes earlier combined Topcoat/Axum BFF design
- **Date:** 2026-12-20

## Context

Ti Kloud is a managed PaaS cloud provider based in La Réunion. The Console at
`console.tikloud.org` is the web application where customers manage their
organizations, members, projects and PaaS resources. Customers authenticate
with Ti Kloud accounts, not Keystone credentials.

The organization's stack split is:

- **Topcoat** for customer-facing web applications;
- **Axum** for REST API services;
- **Toasty** for persistence in the API services;
- **Tokio** underneath;
- Rust OpenStack clients used by API/control-plane services.

Earlier Console design combined Topcoat and Axum in one process with a Console
BFF and Toasty models owned by the web app. That blurred boundaries and
duplicated domain authority.

## Decision

1. **Separate web app and REST API services.**
   - Console repo (`tikloud/console`) is a **Topcoat** web application: pages,
     forms, assets, browser sessions, CSRF, localization and a server-side typed
     REST API client.
   - Ti Kloud REST API services (separate repository/name TBD) use **Axum** and
     **Toasty** to own accounts, organizations, projects, quotas, resources,
     operations, usage, audit, provisioning and OpenStack service credentials.
2. **Topcoat does not own domain persistence or call OpenStack.** No Toasty
   models/migrations/domain DB in the web app. Browser-session storage is
   Topcoat-side only (signed/encrypted cookie or minimal store decided in the
   spike). OpenStack access stays in Axum workers/services via Rust clients.
3. **Server-side Topcoat→Axum calls.** Topcoat authenticates with service
   credentials (mTLS/signed service credential) and forwards explicit actor/
   organization/project context. Axum revalidates roles/tenancy authoritatively.
   Browsers do not receive API bearer tokens, service credentials, Keystone
   tokens or OpenStack credentials.
4. **Ti Kloud accounts owned by Axum identity API.** Account records, password
   hashes, email verification, password reset tokens, memberships and roles live
   in Axum/Toasty. Topcoat presents login/forms and manages the opaque browser
   session. Keystone remains internal OpenStack identity infrastructure.
5. **Tenancy model.** Account → organization membership → project → PaaS
   resources, quotas, operations, audit/usage. Billing is a later phase.
6. **Bilingual customer UI/emails/public copy.** French default, English
   available; repository documentation is English-only.
7. **Landing page is separate.** If Rust-hosted it uses Topcoat, not an Axum
   REST API; it is outside this console repository.
8. **Compatibility spikes first.** Separate Topcoat web-app spike and Axum/Toasty
   API spike validate sessions/CSRF/i18n/API contract and persistence/workers.

## Consequences

### Positive

- Clear separation: Topcoat is replaceable UI; Axum services own platform logic
  and can serve future public automation API.
- No domain duplication in the web app; Toasty/PostgreSQL has one authority.
- Service credentials/OpenStack access stay behind API/worker boundaries.
- Independent deployment/scaling and versioning of web app/API.
- Bilingual server-rendered Topcoat UX with a typed API contract.

### Negative and risks

- Two deployables/repositories and an explicit API contract to design/version.
- Login/session assertion protocol between Topcoat and Axum must be designed
  carefully (revocation, timeout, replay).
- Topcoat is pre-1.0/experimental; browser-session storage choice must be
  security-reviewed.
- More network hops/service-auth configuration; local development needs a mock
  API or running API service.
- Bilingual UI/email content requires continued review; repository docs remain
  English.

### Mitigations

- Contract-first API/OpenAPI + mock server for Topcoat development.
- Security review of session/CSRF/CSRF/service-auth/login assertion before real
  credentials.
- Axum integration/tenant-isolation tests; secret canary tests.
- Compatibility spikes before production code; pin Topcoat/Axum/Toasty versions.

## Alternatives considered

- **Topcoat + Axum BFF in one process/repo:** rejected; mixes web framework with
  REST API service concerns and duplicates domain persistence ownership.
- **Generic Horizon-style OpenStack dashboard:** rejected; exposes OpenStack
  vocabulary/credentials instead of Ti Kloud organizations/projects/PaaS.
- **Topcoat directly reading/writing Toasty/PostgreSQL:** rejected; bypasses API
  authorization/business rules and couples UI schema to database.
- **Browser SPA calling Axum directly with bearer tokens:** rejected for first
  architecture; increases token/XSS exposure and duplicates auth/session work.
  A future public API/CLI is supported via API tokens separately.

## Follow-up decisions

- Axum REST API repository name/structure, deployment and API contract/OpenAPI.
- Topcoat browser-session storage and login-assertion protocol.
- Identity implementation inside Axum (owned accounts vs external IdP adapter).
- Organization-to-OpenStack project/service-credential mapping.
- Launch PaaS catalog/provisioning service.
- Hosting/DNS/domain, email provider, billing (later).
