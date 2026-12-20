# Product scope

## Purpose

`console.tikloud.org` is the Ti Kloud customer web application. Ti Kloud is a
managed PaaS cloud provider based in La Réunion. The Console is where customers
manage their **organizations, members, projects and PaaS resources** without
having to understand or operate OpenStack.

This document describes the Console product and its boundaries. Global Ti Kloud
product context, tenancy and security goals are in
[`tikloud/tikloud`](https://github.com/tikloud/tikloud#documentation).

## Product status

Design phase only. No Console code, deployment or public website exists yet.
The managed PaaS launch catalog, pricing, plans and availability are not
announced. Billing is a later phase.

## Users

| User | Needs |
|---|---|
| **Ti Kloud account holder** | Sign up, verify email, sign in securely, manage profile/security/language and switch organizations |
| **Organization owner** | Create the organization, manage owners/admins/members, create projects and control organization settings; billing later |
| **Organization admin** | Invite/manage members, manage projects and project access, see organization activity |
| **Project maintainer** | Manage project members, quotas/resources, deployments and operations |
| **Project developer** | Deploy and operate applications/databases allowed by role, follow operations and logs/errors |
| **Project viewer / stakeholder** | Read project overview, resources, usage and operation status without changing them |
| **Billing role (later)** | View invoices, payment methods and usage for the organization |

A person can belong to multiple organizations and switch between them. Roles
are enforced server-side by the Axum REST API services; the Topcoat UI only reflects
availability.

## Core workflows

### 1. Account and onboarding

- Create a Ti Kloud account with email/password (email verification required).
- Sign in, sign out, reset password, change password; MFA and organization SSO
  are later phases.
- Choose language (`fr` default, `en`) and regional preferences.
- After sign-up: create an organization, accept an invitation, or land on an
  organization/project picker if already a member.

### 2. Organizations and members

- Create an organization (name, slug), view organizations, switch active
  organization.
- Invite members by email with an organization role and optional project access.
- Accept/decline invitations; resend/revoke pending invitations before expiry.
- View/change/remove members and roles; transfer ownership; leave organization.
- Organization settings: name/slug, locale defaults, danger zone.
- Organization activity/audit visible according to role.

### 3. Projects

- Create a project inside the active organization (name, slug, description).
- Switch project; view project overview and recent operations.
- Manage project members/access roles.
- View quotas and usage summaries; request quota increases (workflow later or
  contact support initially).
- Delete project with explicit confirmation and async cleanup.

### 4. Managed PaaS resources

The launch catalog is being defined. The Console is designed around intent-level
PaaS resources, with candidate types:

- **Applications/containers** — deploy from a supported source/configuration,
  view releases/status/domains, restart/stop/delete, inspect operation history.
- **Managed databases** — create an engine instance, view connection
  information, status and plan; lifecycle actions supported by the chosen
  service.

Before implementation, each catalog entry must be approved with limits, plans,
backup behavior, supported versions and pricing/availability (or “not priced
yet”). Raw OpenStack resources (flavors, images, networks, volumes, key pairs)
are not primary Console objects.

### 5. Operations

- Every long-running action creates an operation with state, target, actor,
  timestamps, timeline, sanitized errors and request/operation IDs.
- Customers can list operations for a project, filter by status/resource and see
  details.
- Failed operations explain what failed and what to do next; they never expose
  credentials or raw provider bodies.

### 6. Usage and quotas

- Show project quota consumption and current limits in understandable units.
- Usage records are designed to feed a later billing phase; during MVP they may
  be display-only/estimated and must be labelled accordingly.
- No pricing or invoice claims until billing exists.

### 7. Billing (later phase)

When designed: plans/subscriptions, payment methods, invoices, usage-based
charges, billing contacts and notifications. Until then, the Console must not
show fake billing pages, “free forever” promises or payment forms. An
organization may be onboarded manually by Ti Kloud staff before self-service
billing exists.

## First release scope

### Included

- Ti Kloud account sign-up/login/logout, email verification, password reset and
  locale switching.
- Organization create/switch, members, invitations and roles.
- Project create/switch, project members/access, overview, quotas/usage display
  and operations.
- First approved managed PaaS resource type(s) with create/read/lifecycle
  actions and operation tracking.
- French/English UI and transactional emails.
- Audit/history views appropriate to role.
- Responsive, accessible, server-rendered pages with progressive enhancement.

### Not included

- Billing/payment/invoices (later phase).
- Organization SSO/SAML/OIDC and SCIM provisioning (later phase).
- A general raw OpenStack dashboard or Keystone credential login.
- Infrastructure user management (domains, projects, roles and policies inside
  Keystone).
- Horizon plugin compatibility.
- Creating arbitrary infrastructure resources (routers, volumes, flavors) as
  primary product features.
- Public API token management for Ti Kloud automation (future platform API).
- Multi-region selection before additional regions exist.
- Real-time collaborative editing.

## Principles

1. **Customer intent over infrastructure vocabulary.** Use Ti Kloud terms
   (organization, project, application, database, operation, quota) and translate
   technical states into clear labels.
2. **OpenStack stays behind the platform.** The Topcoat app calls the Axum REST
   API services server-side; no OpenStack tokens/credentials in browsers or
   browser-visible requests.
3. **French-first bilingual.** French is the default experience; English is
   available everywhere customer-facing. No screen/email is shipped in one
   language only.
4. **Honest status.** `planned` / `beta` capabilities are labelled; operations
   show real state and failures.
5. **Least privilege and explicit tenancy.** Every page/action is scoped to one
   organization/project and checked by the backend.
6. **Simple first.** Server-rendered workflows with forms and clear navigation
   before rich interactivity. Forms/links work without JavaScript where
   practical.
7. **Accessible and fast.** WCAG 2.2 AA and documented performance budgets are
   part of done.

## Success criteria for the first Console release

- A new user can sign up, verify email, create an organization, create a project
  and invite a member using the Console in French or English.
- Role enforcement is visible and tested: viewer cannot mutate, developer cannot
  manage organization members, last owner cannot be removed.
- An authorized user can provision and follow the lifecycle of the first PaaS
  resource, with correct pending/succeeded/failed states and request IDs.
- Cross-organization/project access attempts are denied and tested.
- Sessions, CSRF, password reset and secret handling pass security review.
- All customer-facing strings/emails are available in French and English.
- No unverified billing, SLA, certification or availability claims appear.

## Open product decisions

- Exact launch PaaS resource types, names and configuration flows.
- Role names/permission matrix (see global tenancy doc).
- Whether organization admins are implicit project maintainers.
- Quota units and request-increase process.
- Invitation expiry and domain-capture rules.
- Account/email provider and transactional email service.
- Support/contact access inside Console and whether staff impersonation/view
  exists (must be audited, never silent).
- What usage data is shown before billing exists.
- Legal links (terms, privacy, DPA) and signup consent language.
