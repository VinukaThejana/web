---
version: 1
slug: "templates-layout-html"
primary_target: "templates/layout.html"
related_targets: ["templates/index.html","templates/about.html","templates/blog-static.html","templates/posts/view.html","templates/tags.html"]
---

# Surface: vinuka.dev public site (home, blog, posts, tags, about, status pages)

Modes: Home and About = Experience (the person and their work lead); Blog/Tags lists = Read/navigation; Post = Read.
Audience: engineers and recruiters reading Vinuka's backend/system-design writing, on laptop and phone.
Request (owner, 2026-11-28): "can we implement a similar theme on the public facing endpoints too. (dont change the
core things, keep the rust theme)". "Similar theme" = the approved admin: the racing-livery devices painted in the
site's own night colours (see the admin surface brief and DESIGN.md). Keep: all content, copy, routes, SEO
(titles, canonical, JSON-LD), structure of pages, accessibility, performance and edge caching, the Rust code voice
(`fn` titles, `///` summaries, `#[derive(...)]` tag chips, `Post::read_more()` links, the `</>` mark), the post body
typography (Read mode: comfortable measure, the existing highlight.js/KaTeX styling).

## Direction contract

THESIS: The public site joins the admin as one team: the same night livery (card-navy bar with the green stripe,
condensed uppercase headings, page bands, race-number roundels and pit-board slabs) wrapped around the site's Rust
code voice, so reading vinuka.dev feels like the admin's public face. It refuses rounded grey cards stacked on navy.

OWN-WORLD: The site palette exactly as the admin uses it: deep navy #101828 ground, card navy #1e2939 bar/bands,
pit navy #0b1220 slabs, green #05df72 stripe and the one action/link colour, pink #ff79c6 for the Rust code-voice
marks (`fn`, `#[derive(...)]`, `Post::`) and roundels only, the site greys for text. Roboto Flex body; headings, nav,
buttons and numerals in the admin's "Roboto Flex Condensed" heavy uppercase; JetBrains Mono for the code voice,
dates and tags. Hairline rules instead of rounded boxed cards.

STORY: A reader lands on the home page, meets Vinuka in a livery band, scans the latest articles as a ruled list in
the Rust voice, opens a post that reads calmly inside the same shell, and moves to the blog, tags or about.

FIRST VIEWPORT: Home: card-navy top bar (wordmark VINUKA.DEV, condensed uppercase nav Home/Blog/About, active item
filled green) with the green stripe beneath; a page band holding the profile photo, the "Software Engineer </>"
heading in condensed caps, the intro paragraph and the social links; then LATEST ARTICLES as a ruled list (each row:
pink roundel, `fn` title in condensed type, `///` summary, `#[derive(tag)]` chips, date) and the newsletter as a
navy slab with the green action. Post: same bar; a band with the title, date, reading time and tags; then the body
at a reading measure with the table of contents beside it on desktop. Phone: bar + stripe, stacked band, list rows.

FORM: Extension of the approved admin world (no roll: the owner pinned the direction by approving the admin and
asking for "a similar theme"); seed: none (pinned) — "can we implement a similar theme on the public facing
endpoints too. (dont change the core things, keep the rust theme)".

Signature move: the Rust code voice set inside the livery: `fn` titles and `#[derive]` chips on ruled rows led by
race-number roundels; dates and counts on pit-board slabs where real data exists (e.g. blog page "Page 2 of 3").
Motion: 160–200ms state transitions only, strong ease-out; no page-load choreography (pages are edge-cached HTML).

FINISH: unreviewed and undocumented is unfinished; this build ends with the finish review, the verdict, DESIGN.md, and every shipping raster carrying its provenance
