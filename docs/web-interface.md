# Web interface

## Principles

- **Customer language first.** The Console talks about organizations, members,
  projects, applications, databases, usage and operations—not Keystone tenants,
  flavors or volumes.
- **French by default, English available everywhere.** Language switch is
  always reachable on public/auth pages and inside the authenticated shell;
  preference is stored per account.
- **Server-rendered first.** Topcoat renders pages; navigation/forms work as
  ordinary HTTP requests. Interactivity enhances; it does not gate core flows.
- **Honest states.** Provisioning is async, failures are explicit, quotas/usage
  have clear freshness labels, and billing is absent until the later phase.
- **Tenant context is always visible.** The current organization and project are
  shown in the header; switching is explicit.
- **No secrets in pages.** Passwords, tokens, invitation/reset tokens, OpenStack
  credentials and provider secrets never appear in HTML/JS/URLs beyond the
  single-use token required by an email link.
- **Accessible and fast.** WCAG 2.2 AA and documented performance budgets are
  part of done.

## Locales and labels

- Supported locales: `fr` (default) and `en`.
- Locale selection order: account preference → session preference →
  `Accept-Language` → default `fr`. Public auth pages have a clear `FR | EN`
  switch that preserves the current route.
- Dates/times use locale formatting; platform/account time zone defaults to
  `Indian/Reunion` (UTC+4) with an explicit label where ambiguity matters.
- Currency/amounts are not shown before billing exists; later they will be in
  EUR with locale formatting.
- UI copy lives in message catalogs with matching keys for both languages;
  missing translations fail CI rather than silently falling back for
  customer-facing strings. Emails follow the recipient locale.

## Application shell

```text
┌────────────────────────────────────────────────────────────────────────┐
│ Ti Kloud  [Org selector ▾] [Project selector ▾]     FR|EN  Account ▾   │
├──────────────────┬─────────────────────────────────────────────────────┤
│ Project          │ Breadcrumb: Org / Project                           │
│  Overview        │ Page title + primary action                         │
│  Applications    │                                                     │
│  Databases       │  Content: tables, cards, forms, operations          │
│  Usage & quotas  │                                                     │
│  Operations      │                                                     │
│  Members         │                                                     │
│  Settings        │                                                     │
├──────────────────┴─────────────────────────────────────────────────────┤
│ Organization: Members · Projects · Settings · Activity                 │
└────────────────────────────────────────────────────────────────────────┘
```

- Organization navigation covers organization-level pages; project
  navigation shows only resource types available in the current product phase
  and allowed by role.
- Billing is hidden/absent until implemented. “Coming later” hints may appear
  only in documentation/help, not as dead primary nav items.
- Account menu: profile, security (password, sessions; MFA later), language,
  sign out.

## Page map

Route names are illustrative; paths should be stable and localized or carry
locale prefixes consistently (decide with URL strategy).

### Public / authentication

| Page | Path (indicative) | Purpose |
|---|---|---|
| Sign in | `/signin` | Email/password login, language switch, password reset link, sign-up link |
| Sign up | `/signup` | Create Ti Kloud account, locale, terms/privacy links/consent |
| Verify email | `/verify-email` | Explain verification email; resend; token landing state |
| Forgot/reset password | `/forgot-password`, `/reset-password` | Request reset and set new password; generic responses |
| Invitation landing | `/invitations/:token` | Show org/inviter/role after login; accept/decline |

### Onboarding and selection

| Page | Purpose |
|---|---|
| Onboarding | After sign-up: create organization, view pending invitations, or join explanation |
| Organization picker | List organizations the account belongs to; create org if allowed |
| Organization create | Name/slug, locale default; creator becomes Owner |

### Organization

| Page | Purpose |
|---|---|
| Organization members | List active members/roles, pending invitations; invite, change role, remove, resend/revoke invitation |
| Invite member | Email, organization role, optional project access; bilingual preview or clear explanation |
| Organization projects | List/create projects, status, quick links |
| Organization settings | Name/slug, default language, danger zone (leave/delete/transfer ownership) |
| Organization activity | Audit events/admins (permission-scoped) |
| Billing (later) | Plans, payment methods, invoices, usage; not present until implemented |

### Project

| Page | Purpose |
|---|---|
| Project overview | Summary cards for resource counts/status, quotas/usage highlights, recent operations |
| Project members | Project access list and roles; add/remove organization members; change project role |
| Applications (planned) | List/manage application/container resources; create wizard; detail with releases/status/operations |
| Databases (planned) | List/manage managed databases; create form; detail with status/connection info (restricted) and actions |
| Usage & quotas | Current-period usage and limits in clear units; “figures may be indicative” before billing; quota-increase/contact route |
| Operations | Filterable operation list |
| Operation detail | Timeline, state, target/actor, safe error, request ID, links to resource |
| Project settings | Name/description, danger zone (delete project with confirmation) |

### Account

| Page | Purpose |
|---|---|
| Account profile | Display name, email, language, time zone |
| Account security | Change password, active sessions/sign out others; MFA later |
| Preferences | Default organization/project, table density, locale |

Resource-specific CRUD pages depend on the approved PaaS catalog; documentation
must be updated before adding nav items or promising capabilities.

## Onboarding flow

1. Sign-up in French or English; after email verification, user lands on
   onboarding.
2. User sees pending invitations (if any) and an option to create an
   organization.
3. Organization creation asks for name and slug, explains it contains projects
   and members.
4. After creation, an empty-state guide suggests creating the first project and
   optionally inviting teammates.
5. Creating the first project lands on the project overview with next steps
   appropriate to role (e.g. deploy first application once that feature exists).

Empty states explain what the object is and the next action; they do not show
fake sample data as if real.

## Action flows

### Forms

1. Server renders form with labels, help text, current values and CSRF hidden
   token; French/English copy.
2. Client-side validation may assist; server always validates.
3. Mutation submits from the Topcoat web app server-side to the Axum REST API.
4. Success redirects to target/operation page with flash message. Validation
   error re-renders form with input preserved (never passwords/tokens); upstream
   error shows safe message/request ID.
5. Destructive actions (delete project/resource, remove member, transfer
   ownership, leave organization) require explicit confirmation naming the
   target and consequence; confirm is not the default-focused action.

### Async operation feedback

- After acceptance, UI shows the operation state immediately (pending/queued)
  and auto-refreshes via Topcoat server-driven updates when supported by the
  pinned version, falling back to refresh button/standard polling page behavior.
- Operation detail shows timeline, actor, target, resource link, request ID and
  sanitized error. Never claim success for a non-terminal operation.
- Failed operations include guidance (retry, contact support with operation ID)
  in both languages.

### Role-aware UI

- Hide actions the user cannot perform based on role/context, but backend always
  rechecks.
- Direct URL to forbidden resource returns 403/404 appropriately without leaking
  whether a cross-tenant resource exists.
- Last-owner constraints explain why transfer/removal is blocked.

## Resource views (planned)

### Applications/containers

- List: name, environment/status, current release/version, last operation,
  updated time.
- Detail: status, source/configuration summary, domains/endpoints, releases,
  environment/secret references (values masked), operations and lifecycle
  actions valid for state.
- Create: guided form with only catalog-supported options; plan/price shown only
  once catalog defined.

### Managed databases

- List: engine/version, plan, status, project, last operation.
- Detail: status, connection endpoint/info with reveal/copy restricted to
  authorized roles, backup policy if offered, operations and lifecycle actions.
- Connection secrets fetched on demand, never embedded in list HTML/cache,
  masked by default, copying explicitly audited if required.

## Error and state patterns

- **Empty:** distinguish no resources, filter no match, unavailable feature, or
  temporary control-plane failure.
- **Loading:** keep page structure; skeletons optional, semantic loading text.
- **Stale/degraded:** show last known data with “could not refresh” and retry.
- **Not available yet:** direct URL to unbuilt billing/feature returns 404/501
  with explanation, not a mock page.
- **Maintenance:** clear bilingual notice and sign-in/status link where needed.

## Accessibility

Target WCAG 2.2 AA:

- semantic landmarks/headings, one `h1` per page, table headers/captions;
- full keyboard operation, visible focus, skip link and logical focus order;
- dialogs trap/restore focus, close with Escape and label titles/descriptions;
- errors and async operation updates announced via appropriate live regions;
- status not conveyed by color alone (text/icon);
- 4.5:1 normal text contrast, 3:1 UI/focus boundaries; support zoom/reflow at
  320px and 200% zoom; reduced-motion respected;
- language switch updates `lang` attribute; French/English text expansion
  accommodated in buttons/nav.

## Responsive behavior and performance

- Mobile: organization/project selectors become clear single-column header
  controls; sidebar collapses to an accessible menu; tables scroll or become
  cards; forms single-column; taps ≥44px.
- Performance budgets: server-rendered pages with minimal client JS; Topcoat
  assets content-hashed/cached; no third-party trackers/fonts by default;
  budgets for LCP/CLS/INP documented alongside implementation and tested with
  Lighthouse on representative pages. Forms/navigation remain usable if JS
  fails.

## Privacy and analytics

- No third-party analytics/tracking in the initial Console. Operational metrics
  are collected server-side without session recording or adtech.
- Session cookie is strictly necessary for login; no marketing cookies.
- If product analytics are added later, they require privacy review, bilingual
  notice and data-minimization.
