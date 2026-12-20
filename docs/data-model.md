# Data model

## Status

Logical data model planned for the Console's Toasty persistence layer. This is
not a migration or final schema; types, constraints/indexes and ownership must
be validated in the compatibility spike on SQLite and PostgreSQL. The split
between Console database and Ti Kloud control-plane database is an open
decisions—each entity must have one authoritative owner to avoid dual writes.

The web layer never accesses the database directly.

## Ownership boundary

| Entity | Likely authority | Console role |
|---|---|---|
| Account identity, password hash, session | Console/identity service | Authoritative for Console login unless external IdP is chosen |
| Organization, membership, invitation, project | Control plane or Console identity/tenancy service (decision open) | May cache/project for navigation; sensitive changes go through authority |
| Project quotas, PaaS resources, operations, usage | Control plane | Cache/list status; submit actions through control-plane API |
| Locale/default organization preference | Console | Authoritative local preference |
| Console audit events | Console/control plane | Append-only; cross-reference IDs |
| OpenStack service credentials | Control plane/vault only | Never stored in Console DB |
| Billing plans/invoices/payment data | Billing service (later) | Not present initially |

The models below describe what Console needs locally and/or in a first
co-located control-plane module. If an entity is owned by the control plane,
Console stores at most a disposable projection keyed by stable IDs.

## Identifiers and tenancy

- Console IDs are opaque UUID/ULID-style strings, never derived from names.
- Every organization-scoped row carries `organization_id`; project-scoped rows
  also carry `project_id`.
- Slugs are display/routing conveniences, unique within organization (projects)
  or globally (organizations) where used; authorization uses IDs.
- Queries require explicit tenant scope; no “find by slug without organization”
  API in normal domain code.
- All timestamps UTC in storage; rendered in `Indian/Reunion` (UTC+4) or user
  locale with clear labeling.

## Models

### `account`

| Field | Notes |
|---|---|
| `id` | Primary key |
| `email` | Unique, normalized (case-insensitive comparison), verified flag/timestamp |
| `password_hash` | Adaptive hash (planned Argon2id) and parameters; nullable if external IdP |
| `display_name` | User-chosen name |
| `locale` | `fr` (default) or `en` |
| `timezone` | Optional override; default `Indian/Reunion` |
| `status` | Active, locked, disabled, pending deletion |
| `mfa_enabled` / `email_verified_at` | Security state (MFA later) |
| `created_at`, `updated_at`, `last_login_at` | Timestamps |

Related: `account_email_verification`, `password_reset_token`, `session`,
`organization_membership`, `user_preference`.

### `session`

| Field | Notes |
|---|---|
| `id` | Record ID |
| `session_hash` | SHA-256 of cookie value, unique; raw ID never stored |
| `account_id` | Owner |
| `active_organization_id`, `active_project_id` | Last selected context, nullable |
| `csrf_hash` | CSRF token reference/hash |
| `created_at`, `last_seen_at` | Timing |
| `idle_expires_at`, `absolute_expires_at` | Expiry |
| `revoked_at`, `revoke_reason` | Rotation/logout/admin revocation |
| `ip_hash`/`user_agent_summary` | Optional security context, privacy-reviewed |

Indexes: unique `session_hash`, lookup by account/expiry.

### `organization`

| Field | Notes |
|---|---|
| `id` | Primary key |
| `name`, `slug` | Display/routing identifiers |
| `status` | Active, suspended, pending deletion |
| `default_locale` | `fr` or `en` for new members/emails |
| `created_by_account_id` | Creator |
| `created_at`, `updated_at` | Timestamps |

### `organization_membership`

| Field | Notes |
|---|---|
| `id` | Primary key |
| `organization_id`, `account_id` | Unique pair |
| `role` | `owner`, `admin`, `member`; `billing` reserved for later |
| `status` | Active, suspended |
| `invited_by_account_id`, `joined_at` | Provenance |
| Constraints | Organization must retain at least one active owner (enforced transactionally/control plane) |

### `invitation`

| Field | Notes |
|---|---|
| `id` | Primary key |
| `organization_id` | Target organization |
| `email` | Invitee email (normalized) |
| `role` | Proposed organization role |
| `project_grants` | Optional list of project IDs + project role |
| `token_hash` | Single-use token hash |
| `expires_at`, `accepted_at`, `revoked_at` | Lifecycle |
| `invited_by_account_id` | Actor |
| `created_at` | Timestamp |

Unique/pending-invite constraints and resend behavior decided in implementation.

### `project`

| Field | Notes |
|---|---|
| `id` | Primary key |
| `organization_id` | Owner organization |
| `name`, `slug` | Unique slug within organization |
| `description` | Optional |
| `status` | Active, provisioning, suspended, deleting, deleted |
| `control_plane_project_id` | External/authority ID if separately owned |
| `quota_summary` | Optional cached view; control plane authoritative |
| `created_by_account_id` | Creator |
| `created_at`, `updated_at`, `deleted_at` | Timestamps |

### `project_membership`

| Field | Notes |
|---|---|
| `id` | Primary key |
| `organization_id`, `project_id`, `account_id` | Unique access grant |
| `role` | Proposed `maintainer`, `developer`, `viewer` |
| `created_at`, `updated_at` | Timestamps |

Only accounts that are organization members can hold project memberships.
Organization role semantics for implicit project access are an open decision.

### `resource_projection`

Project-scoped view of a managed PaaS resource owned by the control plane.

| Field | Notes |
|---|---|
| `id` | Console/projection ID (or control-plane resource ID) |
| `control_plane_id` | Authoritative resource ID |
| `organization_id`, `project_id` | Tenant scope |
| `kind` | `application`, `database`, future managed service types |
| `name`, `slug` | Display identifiers |
| `status` | Normalized status + raw/label mapping for UI |
| `payload` | Sanitized projection needed for list/detail (never connection secrets in browser cache if restricted) |
| `payload_version` | Projection schema version |
| `created_at`, `updated_at`, `last_synced_at` | Timestamps |
| `stale` | Refresh pending/failed |

Connection credentials for managed databases are fetched from control plane on
demand through an authorized endpoint; if cached, they are encrypted and
short-lived, never part of generic list projections.

### `operation`

| Field | Notes |
|---|---|
| `id` | Console operation ID or control-plane ID mapping |
| `control_plane_id` | Authoritative ID |
| `organization_id`, `project_id` | Scope |
| `actor_account_id` | Initiating account |
| `action` | Intent name, e.g. `application.create`, `database.restart` |
| `resource_kind`, `resource_id` | Target if known |
| `status` | Queued, running, succeeded, failed, cancelled, timed_out |
| `provider_request_id` | Control-plane request ID (and optionally OpenStack request ID in sanitized form) |
| `submitted_at`, `updated_at`, `completed_at` | Timeline |
| `error` | Safe error object (code/message/request ID) |

### `operation_event`

Append-only timeline entries: operation ID, timestamp, state, message,
diagnostic code, provider request ID. UI timeline and audit read from these.

### `usage_record`

Project/resource usage/consumption projection (billing later consumes detailed
records). Fields: scope, resource/kind, metric/unit, quantity, period
start/end, source, recorded_at. Before billing exists, usage views must say
whether figures are indicative. Pricing/rated amounts are not stored until the
billing design exists.

### `audit_event`

Append-only local/control-plane audit record: actor account ID, organization,
project, action, target, outcome, timestamp, request ID, sanitized metadata.
Never secrets/tokens. Retention/export policy defined before production.

### `user_preference`

Per-account settings: locale, timezone, default organization/project, table
density, onboarding state and non-security UI preferences. Security settings
(password/MFA/sessions) live in dedicated models, not opaque preference blobs.

### Billing entities (later phase—do not implement yet)

Reserved concepts: `billing_account`, `plan`, `subscription`, `payment_method`,
`invoice`, `invoice_line`, `credit`/`tax`. Their schema and PCI/data-protection
scope require a dedicated design before code. The Console may show
“billing not available yet” without creating fake records.

## Invariants

- Organization must have at least one owner; owner transfer and member removal
  respect that invariant.
- Project belongs to exactly one organization; slugs unique within it.
- Project membership requires organization membership.
- Account email unique and verified before invitations/sensitive actions.
- Invitation tokens single-use, expiring, bound to target email.
- Every resource/operation/usage/audit row has explicit tenant scope.
- Secrets are never stored in projections/audit/preferences.

## Database choices and retention

- Production PostgreSQL; SQLite local/CI. JSON/search/locking behavior tested on
  both.
- Toasty migrations only; production migrations explicit/pre-deploy with
  expand/contract for rolling compatibility.
- Cleanup workers: expired sessions, expired/revoked invitations and reset
  tokens, stale projections, retention-managed audit/operations.
- Account/organization/project deletion rules must be defined with legal/GDPR
  review; deletion is asynchronous where provider cleanup is required.

## Open schema questions

1. Whether Console or control plane owns account/org/project tables in the
   first deployment.
2. UUID string vs native UUID type on PostgreSQL/SQLite.
3. How project/resource projections are refreshed and versioned.
4. Role/permission representation: fixed enum roles vs granular permissions.
5. Invitation domain-capture rules and duplicate org/project slug policy.
6. Usage/operation retention periods and billing schema (later).
