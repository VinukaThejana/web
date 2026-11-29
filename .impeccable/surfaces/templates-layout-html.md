---
version: 1
slug: "templates-layout-html"
primary_target: "templates/layout.html"
related_targets: ["templates/index.html","templates/about.html","templates/blog-static.html","templates/posts/view.html","templates/tags.html","templates/status/404.html","templates/secret.html","templates/chat/join.html"]
---

# Surface: vinuka.dev public site (home, blog, posts, tags, about, status pages, secret and chat guest pages)

Modes: Home and About = Experience (the person leads: "Learn who I am" first); Blog/Tags lists = Read/navigation; Post = Read.
Audience: engineers and recruiters reading Vinuka's backend/system-design writing, on phone, tablet and laptop.
Request (owner, 2026-11-29): keep the night colour theme, bring back the "minimal Rust codebase" structure the site
used to have, "even more beautiful and elegant"; ysap.sh as reference only; great on every screen; full redesign.
Answers: first job = learn who I am; keep profile photo, newsletter on home, social icons row, About's long sections;
avoid terminal costume, plain blog template, busy (the racing livery), hard-to-read long posts.
Keep: all copy and content, routes, SEO (titles, canonical, JSON-LD), HTMX behaviours, accessibility, performance and
edge caching, the Rust code voice (`fn` titles, `///` summaries, `#[derive(tag)]`, `Post::read_more()`), KaTeX/highlight.

## Direction contract

THESIS: The site reads like a well-annotated source file in rustc's diagnostic typography: one thin gutter rail runs
down every page, `-->` locators say where you are, green `^^^^` carets underline what matters, `= note:` lines carry
facts. It refuses the boxed card/band/slab livery and the plain centred blog template alike.

OWN-WORLD: Pure e-ink-dark, the owner's Ghostty theme on a darker ground (owner choice 2026-11-29, replacing the
night navy): one #1C1C1C ground everywhere, no bands, cards or slabs (frames only around forms and code). Grey ramp:
ink #DEDEDE, soft #C2C2C2, muted #9A9A9A, faint/comment #8A8A8A; rail #3B3B3B, lines #333333, pit #151515. One light
grey #D4D4D4 for carets, the current page and the primary button. No hue: the code voice is told apart by weight and
slant (`fn`/`mod`/`#[derive]`/`Post::` bold, `///` and `= note:` keys italic). Roboto Flex for all prose and headings
(600–640, tight tracking, no caps); JetBrains Mono (ligatures off) for gutter, locators, notes, dates, tags and nav.
The admin shares this world (approved admin mock, same day).

STORY: A visitor meets Vinuka first (photo, "Software Engineer" with a caret note, intro, notes, links), subscribes
or scans the latest posts hanging off the same rail as `fn` items, opens a post that reads calmly at a 68ch measure
with a `-->` contents rail, and moves to blog, tags or about, where every section is a `mod` on the rail.

FIRST VIEWPORT: Home desktop: mono top row (`vinuka.dev` left; `home blog about` right, current underlined by green
carets). Gutter `-->` + locator `src/vinuka.rs · Sri Lanka · HH:MM local`; 132px round photo beside a 60px "Software
Engineer" whose "Engineer" carries carets + `backend · systems · infra`; intro paragraph at 60ch; `= note:` lines
(Kernel70); `= links:` icon row; the newsletter as a framed `help: stay up to date` form in the
right column. Below: "Latest articles" with `fn` gutter marks. Phone: same order stacked, gutter narrowed to 2rem.

FORM: Assigned grounded candidate 4 of 7 ("rustc diagnostic annotations"); seed:f2990284078def76. Raises: cutting
bench (state is a mark, not a fill), one-bit desktop (two-tone commitment: ground, rail, type), sewing pattern (every
piece carries its number: real paths as locators), sleeping city (live local time in the locator).

Signature: hovering or focusing a post draws green carets under its title (200ms clip reveal, strong ease-out); the
current nav item and the current Contents heading are marked by carets / `-->` the same way. No load choreography.

FINISH: unreviewed and undocumented is unfinished; this build ends with the finish review, the verdict, DESIGN.md, and every shipping raster carrying its provenance

## Unresolved
- Chat client internals stay shared with the admin; the public guest page only re-skins headings and controls.
