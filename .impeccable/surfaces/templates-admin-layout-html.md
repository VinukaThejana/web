---
version: 1
slug: "templates-admin-layout-html"
primary_target: "templates/admin/layout.html"
related_targets: ["templates/admin/dashboard.html"]
---

---
version: 1
slug: "templates-admin-layout-html"
primary_target: "templates/admin/layout.html"
related_targets: ["templates/admin/dashboard.html"]
---

# Surface: vinuka.dev admin (`/admin/*`)

Mode: Operate. Audience: the owner (laptop and phone equally) and, later, developer co-writers (editor role).
Job: start any task fast (new post, new link, upload), see what changed lately, manage posts, links, assets,
projects/experience, people and passkeys. Constraints: server-rendered Askama + HTMX, Tailwind v4, strict CSP
(no inline scripts/handlers), admin is noindex/no-store.
History: the first build ("Work log", same identity as the public site) shipped and the owner rejected it as dull,
flat, sparse, generic and weak in hierarchy. The owner then chose a NEW world for the admin only (the public site
keeps its own): "Racing livery", picked from four HTML mockups. Approved mockup (the composition the build matches):
`.impeccable/mocks/livery-approved.frag.html` and `.impeccable/mocks/livery-approved.png`.

Palette change (2026-11-28): the owner liked the Racing-livery admin and asked to match it to the public website's theme: "Admin gets site colours" (keep the admin's layout and components; recolour to the site's dark navy, green and pink, and its fonts). Structure, roundels, slabs, band, stripe, ledges and motion stay.

## Direction contract

THESIS: The admin wears the owner's car-lover side as a racing-team identity (stripe, pit-board slabs for numbers, race-number
roundels for kinds) painted in vinuka.dev's own night colours, so the back office and the public site read as one team.
It refuses the grey dark-dashboard default: the livery devices carry the hierarchy, not boxes.

OWN-WORLD: The public site's palette: deep navy #101828 ground, card navy #1e2939 for the top bar, page band and panels,
a darker pit-board navy for slabs, the site's green #05df72 as the stripe and the ONE action/selection colour, the
site's pink #ff79c6 for race-number roundels and kind markers only, the site's greys for text (light on dark, ≥4.5:1).
The site's fonts: Roboto Flex for UI and body, with headings, tabs, buttons and big numerals set in Roboto Flex
condensed (width axis) heavy uppercase to keep the livery's condensed voice; JetBrains Mono only for keys/slugs/URLs.
Tabular numerals. Dark theme.

STORY: The owner opens the admin, starts a post/link/upload from the page band, scans recent changes by roundel,
reads totals off the pit board, and goes to work; co-writers see only their sections.

FIRST VIEWPORT: Card-navy top bar (wordmark VINUKA.DEV + ADMIN, uppercase condensed tabs with the active one filled green,
account at right) with the green stripe beneath; card-navy page-head band with HOME + a one-line status, and the three
actions at right (green New post, navy Shorten link, navy Upload). Deep-navy body: left column RECENT CHANGES
(day-grouped rows: roundel P/L/U, time, subject, pill or views, chevron), right column TOTALS as navy pit-board slabs
and TOP LINKS with share bars. Phone: navy bar + green stripe, tab scroller, stacked actions, changes first, totals below.

FORM: Racing livery; position 1 on my ordered list (IMPECCABLE'S PICK, chosen over the assigned Swiss timetable); seed:3faacdcf122f78b0.

Signature move: race-number roundels + pit-board slabs. Restraint: one stripe, roundels, slabs; no checkered flags,
cars, speed lines, gradients or glows. Motion: 160–200ms state transitions, strong ease-out, press scale(0.97).

FINISH: unreviewed and undocumented is unfinished; this build ends with the finish review, the verdict, DESIGN.md, and every shipping raster carrying its provenance
