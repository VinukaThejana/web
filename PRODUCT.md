# Product

<!-- impeccable:product-schema 1 -->

## Platform

web

## Users
- **Owner (Vinuka Kodituwakku):** a backend/DevOps software engineer who runs vinuka.dev himself. Uses the
  `/admin` area on both laptop and phone equally; neither device is secondary.
- **Co-writers (planned):** developers, comfortable with markdown, slugs and URLs. They get the `editor`
  role (posts and asset uploads only).
- **Public visitors** read the portfolio and blog; they never see `/admin`.

## Product Purpose
vinuka.dev is a personal portfolio and engineering blog (tagline: "Software Engineering & System Design").
The `/admin` area is where the owner runs the site: writing and publishing posts, managing short links,
uploading assets, and editing the projects and experience shown on `/about`. Success means every one of those
jobs is quick and calm on any screen, with no hunting across scattered pages.

## Positioning
A self-built, single-owner publishing back office: one place, passkey sign-in, no third-party CMS.

## Operating Context
- Day-to-day use is an even mix of posts, links, assets and projects/experience; none dominates.
- Posts are written in markdown with a live server-rendered preview; drafts stay private until published.
- Short links (`vinuka.dev/{key}`) redirect with view counts; targets can be edited.
- Assets upload to Cloudflare R2 (and optionally Cloudinary) and are referenced by URL.
- Sign-in is passkeys only; roles are `owner` and `editor`; co-writers join via invite links.

## Capabilities and Constraints
- Server-rendered HTML (Rust/Axum + Askama templates) with HTMX; Tailwind v4 compiled to one stylesheet.
- Strict CSP: no inline scripts or inline event handlers; JS lives in static deferred files.
- Admin pages are `noindex` and `no-store`; public pages are edge-cached.
- Must work well at phone width and desktop width alike.

## Brand Commitments
- Name: vinuka.dev / Vinuka Kodituwakku.
- The public site is dark, with Roboto Flex and JetBrains Mono self-hosted (existing site fonts).

## Evidence on Hand
- Real content: 4 published posts, 30 short links, 4 projects, 4 experience entries (production data).
- No testimonials, metrics dashboards or analytics beyond short-link view counts; do not invent any.

## Product Principles
1. Every admin job is one or two steps from anywhere in the admin.
2. Phone and laptop are equal citizens.
3. Speak to developers: precise and terse, no hand-holding copy.
4. Never risk content: drafts are private, destructive actions confirm, inputs survive errors.

## Accessibility & Inclusion
Keyboard-operable, visible focus, landmarks and live regions as already established on the public site;
respect `prefers-reduced-motion`.
