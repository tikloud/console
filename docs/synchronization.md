# Synchronization and background work

## Goals

- Pages render quickly from Toasty without waiting for every OpenStack service.
- Displayed data becomes stale in a predictable, visible way and refreshes
  automatically or on demand.
- Mutating actions are never lost: accepted requests are recorded and followed
  until they succeed, fail or time out.
- Bursts of requests do not overwhelm OpenStack; concurrency is bounded and
  rate limits are respected.
- Work survives process restarts and is safe with more than one console
  instance.

## Sync scopes

A sync scope is the tuple:

```text
(cloud_id, project_id, resource_type)
```

Initial resource types:

| Resource type | Source service | Notes |
|---|---|---|
| `catalog` | Keystone | Service catalog and endpoint discovery for the cloud |
| `flavors` | Nova | Rarely changes; long TTL |
| `servers` | Nova | Short TTL; detailed list; transitional states polled |
| `keypairs` | Nova | Project-scoped |
| `images` | Glance | Longer TTL; visibility/filtering |
| `networks` | Neutron | Networks, subnets, routers can share or separate scopes |
| `subnets` | Neutron | |
| `routers` | Neutron | |
| `volumes` | Cinder | Transitional states polled |
| `snapshots` | Cinder | |
| `volume_types` | Cinder | Long TTL |

The exact split between scopes is chosen so one failing service does not block
unrelated pages. For example, a Neutron outage must not prevent the server list
from refreshing.

## Triggers

| Trigger | Behavior |
|---|---|
| **Scheduled** | Each scope has `next_due_at`; a scheduler enqueues a run when due |
| **Login** | Enqueue initial refreshes for the default dashboard scopes |
| **On-demand** | A stale page or explicit "Refresh" enqueues/wakes work and returns immediately |
| **Post-mutation** | Enqueue targeted refresh of affected scopes after a successful submission |
| **Operation polling** | Short-interval checks for resources whose operations are still active |
| **Manual admin refresh** | Rebuild a cloud/project cache after configuration changes |

Multiple triggers for the same active scope are coalesced into one pending run.
A refresh request never blocks an HTTP handler on a full OpenStack listing.

## Freshness policy

Each resource type declares:

- `ttl`: how long a successful snapshot is considered fresh;
- `min_interval`: minimum time between automatic refreshes;
- `on_demand_cooldown`: prevents a page refresh loop from hammering OpenStack;
- `max_staleness`: after which pages display a stronger stale warning.

Indicative initial values (to be tuned in deployment testing):

| Resource | TTL | Notes |
|---|---|---|
| flavors, volume types | 1 hour | Rarely change |
| images | 5 minutes | Visibility and status can change |
| networks, subnets, routers | 2 minutes | |
| servers, volumes, snapshots | 30 seconds | Transitional resources override with faster polling |
| catalog | session lifetime / 15 minutes | Refreshed after re-auth |

Freshness is metadata on the projection, not a guarantee of real-time state.
Detail pages and actions that require authoritative state re-read OpenStack.

## Worker model

Workers are Tokio tasks started during application startup and stopped with
graceful shutdown.

### Roles

- **Scheduler:** finds due scopes and operation polls, creates `sync_run` rows
  when absent, respects per-cloud limits and fairness.
- **Sync workers:** claim queued runs, call OpenStack list APIs with bounded
  pagination, normalize resources, and commit projection updates in
  transactions.
- **Operation workers:** poll accepted mutating requests/resources until a
  terminal state or timeout, update operation events and trigger targeted
  refresh.
- **Maintenance worker:** purges expired sessions, credentials, old idempotency
  keys and abandoned runs according to retention rules.

Initial deployment can run all roles in one process. Each role is a separate
function/module so it can be scaled independently later.

### Leases and claiming

- A `sync_run` is claimed by setting `lease_owner` and `lease_expires_at` in a
  guarded update that only succeeds from `queued` or expired `leased`/`running`
  state.
- The lease is renewed while work is active. If a process dies, another worker
  can reclaim the run after expiry.
- All projection writes from a run are transactionally associated with the run;
  stale leases cannot commit after a new worker has claimed the scope.
- Idempotent upserts keyed by `(cloud_id, project_id, resource_type,
  external_id)` make retried pages safe.

## Listing and reconciliation

OpenStack list endpoints are mostly page-based using `limit`/`marker` patterns,
with some services differing in response envelopes or pagination links.
Adapters in `console-core` normalize this behavior per service.

### Full refresh algorithm

1. Claim the run and mark affected rows stale for the scope.
2. Iterate pages from OpenStack using a bounded page size and timeout.
3. Normalize each item into a versioned projection.
4. Upsert rows by natural key in batched transactions; set `last_seen_at` to
   the run timestamp and `stale=false`.
5. Persist cursor/page progress so retries do not restart unnecessarily when
   safe; never mark rows deleted from a partial enumeration.
6. After the final page succeeds, delete or mark absent rows whose
   `last_seen_at` predates the run (with a configured grace period for
   services where eventual consistency makes immediate disappearance unlikely).
7. Record success and schedule `next_due_at`.

### Partial failures

- A failed page leaves prior rows intact and marks the scope degraded/stale.
- The run records a sanitized error and retries with backoff if attempts remain.
- Pages show the last good data with a warning and last successful refresh time.
- A full reconciliation runs after repeated partial failures or a projection
  version change.

### Targeted changes

After a mutation, avoid a full listing when possible:

- direct fetch of the affected server/volume/image/network updates one row;
- list the narrow resource type when the affected ID is unknown (for example,
  create returns only a name);
- schedule a full refresh later if targeted reads fail or state is ambiguous.

## Transitions and polling

Resources with non-terminal states (for example Nova `BUILD`, `REBOOT`,
`REBUILD`, Cinder `creating`/`attaching`, Glance `saving`) are polled faster
than the normal TTL.

- Polls are scheduled per operation/resource with exponential intervals (for
  example 1s, 2s, 4s, up to a cap) and a maximum duration.
- Polling stops when the resource reaches a terminal state, the operation times
  out, or the user/session no longer needs active updates; stale state is
  refreshed normally afterward.
- Operations that only return `202 Accepted` are tracked using the returned
  resource ID or request ID plus authoritative resource reads.
- A timeout marks the operation `timed_out` with the last observed state; it does
  not mean OpenStack failed—the resource page shows current state on refresh.

## Rate limits and backoff

- Each cloud has a bounded concurrency limit per service (for example two
  in-flight list calls and one mutating call per user scope initially).
- HTTP 429 and 503 responses with `Retry-After` set a per-cloud/service cooldown
  window that all workers honor.
- Transient transport errors, 429 and 5xx responses use exponential backoff with
  jitter. Authentication failures invalidate the session token once and do not
  retry indefinitely.
- 4xx client errors other than 429 are classified and shown to the actor; most
  are not retried automatically.
- Request IDs from failures are stored on runs/operations for diagnosis.
- Per-cloud rate-limit state is in memory plus persisted `next_due_at` so a
  restart does not immediately stampede OpenStack.

## Operations

### Submission path

Mutating actions flow through `operations::submit`:

1. Validate intent and required parameters.
2. Build the typed OpenStack call and submit it with the session-scoped client.
3. Record an operation immediately with actor, target, action and any returned
   request ID.
4. On synchronous acceptance, schedule polling/refresh; on synchronous
   rejection, record the error event and return an error to the caller.

If the process crashes between OpenStack accepting a request and recording the
operation, the action may have occurred without a local trace. Where possible,
flows use a client-generated idempotency marker or reconcile via resource
listing. This window is documented rather than hidden.

### Idempotency and duplicate submissions

- HTML forms use CSRF tokens and one-time submit nonces where practical to
  reduce accidental double submissions.
- API clients may supply an idempotency key for supported action endpoints;
  the console stores it and returns the existing operation for duplicates.
- Not every OpenStack API supports idempotency. The console never retries a
  non-idempotent create/delete automatically unless it can verify whether the
  first attempt took effect.

## Multi-instance behavior

The design supports multiple console replicas sharing PostgreSQL:

- workers coordinate through database leases and guarded transitions;
- in-memory token caches are per replica and re-authenticate from encrypted
  session credentials as needed;
- no in-memory state is required for correctness;
- scheduling is attempt-based and idempotent.

SQLite runs as a single-process deployment; workers still use leases so restarts
and test concurrency behave consistently.

## Observability

Track at minimum:

- sync run duration, outcome, row counts and pages;
- freshness lag per cloud/project/type;
- queued/running/expired leases;
- operation state counts and time-to-terminal;
- upstream status classes and rate-limit cooldown durations.

Structured logs include cloud ID, project ID, resource type, run ID, operation
ID and OpenStack request ID, never tokens or credentials.

## Out of scope for the first release

- Real-time push from OpenStack (no OpenStack event bus integration).
- Cross-cloud aggregate search.
- Arbitrary scheduled workflows.
- User-defined polling intervals.
