# Operations and synchronization

## Architecture boundary

- **Topcoat Console web app:** submits intent-level actions to the Axum REST API
  and renders operation/resource DTOs. It does not run provisioning workers or
  call OpenStack.
- **Axum REST API services:** create durable operations, orchestrate
  provisioning with Rust OpenStack clients, persist state through Toasty, run
  background workers and return operation status to Topcoat/public API clients.

## Operation lifecycle

```text
Customer action in Topcoat
   │  CSRF/Origin checked, browser session resolved
   ▼
Topcoat server → Axum REST API (service auth + actor/org/project + idempotency key)
   │
   ▼
Axum creates operation + provisioning job in Toasty/PostgreSQL
   │  returns 202 + operation DTO/request ID
   ▼
Topcoat redirects/renders operation page
   │  polls/refreshes Axum operation endpoint (server-driven updates if available)
   ▼
Axum worker provisions via OpenStack / polls provider until terminal state
   │  updates operation events, resource, usage, audit in Toasty
   ▼
Topcoat renders terminal state/error/request ID
```

### Submission path

1. Topcoat authenticates browser session, validates CSRF/Origin and form input.
2. Topcoat calls the Axum REST API endpoint with service authentication, acting
   account ID, active organization/project context and an idempotency key.
3. Axum validates the actor's current roles/tenancy, quotas and request.
4. For accepted async work, Axum creates an operation + job transactionally and
   returns `202` with operation DTO.
5. Topcoat renders/redirects. Synchronous validation/authorization failures
   return an error DTO; Topcoat shows a localized error and does not fake an
   operation.

### Polling and timeouts

- Axum owns operation status and polling/refresh; Topcoat polls the Axum REST
  endpoint (or receives future push/SSE events) to refresh its operation page.
- Provisioning polling/retries run inside Axum workers, not in Topcoat.
- Topcoat displays terminal states, last updated time and errors. If Axum cannot
  confirm status, Topcoat shows last known state + retry—not a fake success or
  failure.
- Idempotency keys prevent duplicate operations if Topcoat retries a create
  request.

## Axum API persistence and workers

- Toasty/PostgreSQL is authoritative for accounts, organizations, memberships,
  invitations, projects, quotas, resources, operations, operation events,
  usage, audit and encrypted OpenStack service credentials.
- Provisioning/orchestration workers use Rust OpenStack clients with per-project
  service credentials. They create/advance operation events and reconcile
  provider state.
- Operation events are append-only; resources/quotas/usage updates happen in
  transactions with operation transitions where possible.
- Worker jobs are lease-based/idempotent; restarts/crashes do not lose accepted
  operations. Terminal OpenStack states drive completion; timeouts are labelled
  as unable-to-confirm rather than provider failure.

## Topcoat web app responsibilities

Topcoat has no domain database or provisioning worker. Its server-side code:

- resolves browser sessions and calls Axum with the correct actor/tenant context;
- renders operation lists/details from Axum DTOs;
- polls/refreshes Axum endpoints for active operations and resource lists;
- maps API error codes/request IDs into localized French/English messages;
- may keep a minimal browser-session store if the chosen session mechanism
  requires cleanup/expiry; it never caches authoritative roles/quotas beyond a
  request except short-lived UI display context revalidated for sensitive
  actions.

## Email and token workflows

Email belongs to the Axum identity/platform API and its workers:

- Verification, password reset, invitation and operation emails are queued by
  Axum jobs with recipient locale/template/token reference.
- Tokens are single-use/expiring and stored hashed in Toasty; links point to
  Topcoat pages on `https://console.tikloud.org`, which submit the token to the
  Axum REST API for validation.
- Rate limits prevent email bombing; provider failures retry with backoff and
  operator-visible errors.
- Bilingual French/English templates render from the same API-triggered flow.

## Projection and refresh behavior

- Topcoat pages fetch current data from Axum REST endpoints on navigation; Axum
  may cache/provider-refresh internally and return freshness metadata.
- No separate Topcoat projection database is maintained. If Topcoat caches a
  response briefly in memory/HTTP cache, it must respect tenant/locale and
  sensitive headers, and authorization is always revalidated by Axum.
- After mutation, Topcoat refreshes the affected API resource/operation rather
  than synthesizing new authoritative state. Optimistic UI text is limited to
  “request submitted” with the returned operation ID.

## Retries and degradation

| Failure | Topcoat behavior |
|---|---|
| Axum API unavailable | Localized service-unavailable page/retry; do not present empty data as “no resources” |
| API 401/session revoked | Clear local browser session and redirect to sign-in |
| API 403/404 | Localized forbidden/not-found without leaking cross-tenant existence |
| API 429 | Show retry hint/message |
| Operation timeout | Show last known state/request ID and refresh | 
| Email provider down | Axum job retries; Topcoat shows “email queued/not sent” only per API status |

## Observability

- Topcoat propagates a Console request/correlation ID to Axum; both log it.
- Axum stores operation/provider request IDs and exposes safe IDs in DTOs for
  support/error messages.
- No passwords, browser cookies, CSRF tokens, invitation/reset tokens, API
  service credentials or OpenStack tokens in logs/traces/metrics.
- Metrics: Topcoat page/API-call latency/errors, Axum API latency/error classes,
  operation duration/outcomes, worker queue/lease health, email job outcomes.

## Deferred

- Server-sent events/WebSocket operation updates from Axum to Topcoat.
- Billing usage aggregation/rating workers.
- Public API polling/webhooks for customer automation.
- Cross-region replication.
