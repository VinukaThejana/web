---
name: vinuka.dev
description: The public site and its admin as one well-annotated Rust source file, set in rustc's diagnostic typography on e-ink-dark greys.
colors:
  ground: "#1c1c1c"
  pit: "#151515"
  hover: "#262626"
  line: "#333333"
  rail: "#3b3b3b"
  edge: "#6b6b6b"
  ink: "#dedede"
  soft: "#c2c2c2"
  muted: "#9a9a9a"
  faint: "#8a8a8a"
  comment: "#8a8a8a"
  go: "#d4d4d4"
  go-hi: "#dedede"
  go-ink: "#1c1c1c"
  mark: "#bababa"
  name: "#cccccc"
  red: "#ff6467"
  red-line: "#5a2a2b"
typography:
  display:
    fontFamily: "Roboto Flex, ui-sans-serif, system-ui, sans-serif"
    fontSize: "clamp(2.25rem, 1.5rem + 3.6vw, 3.75rem)"
    fontWeight: 640
    lineHeight: 1.04
    letterSpacing: "-0.028em"
  display-admin:
    fontFamily: "Roboto Flex, ui-sans-serif, system-ui, sans-serif"
    fontSize: "2.75rem"
    fontWeight: 640
    lineHeight: 1.05
    letterSpacing: "-0.028em"
  headline:
    fontFamily: "Roboto Flex, ui-sans-serif, system-ui, sans-serif"
    fontSize: "1.5rem"
    fontWeight: 620
    lineHeight: 1.2
    letterSpacing: "-0.015em"
  title:
    fontFamily: "Roboto Flex, ui-sans-serif, system-ui, sans-serif"
    fontSize: "1.3125rem"
    fontWeight: 600
    lineHeight: 1.5
    letterSpacing: "-0.01em"
  title-row:
    fontFamily: "Roboto Flex, ui-sans-serif, system-ui, sans-serif"
    fontSize: "1.03125rem"
    fontWeight: 600
    lineHeight: 1.45
    letterSpacing: "-0.01em"
  body:
    fontFamily: "Roboto Flex, ui-sans-serif, system-ui, sans-serif"
    fontSize: "1.0625rem"
    fontWeight: 400
    lineHeight: 1.78
  body-sm:
    fontFamily: "Roboto Flex, ui-sans-serif, system-ui, sans-serif"
    fontSize: "0.96875rem"
    fontWeight: 400
    lineHeight: 1.65
  label:
    fontFamily: "JetBrains Mono, ui-monospace, SFMono-Regular, Menlo, monospace"
    fontSize: "0.8125rem"
    fontWeight: 400
    lineHeight: 1.5
    letterSpacing: "0.01em"
    fontFeature: "\"calt\" 0, \"liga\" 0"
  gutter:
    fontFamily: "JetBrains Mono, ui-monospace, SFMono-Regular, Menlo, monospace"
    fontSize: "0.8125rem"
    fontWeight: 500
    lineHeight: 1.5
    letterSpacing: "0.02em"
    fontFeature: "\"calt\" 0, \"liga\" 0"
rounded:
  chip: "4px"
  control: "6px"
  plate: "8px"
  photo: "50%"
spacing:
  gut-phone: "2rem"
  gut-phone-admin: "2.75rem"
  gut: "4.5rem"
  pad-phone: "1rem"
  pad-phone-admin: "0.875rem"
  pad: "1.75rem"
  gap: "2rem"
  gap-lg: "4.5rem"
  lead: "2.25rem"
components:
  button-primary:
    backgroundColor: "{colors.go}"
    textColor: "{colors.go-ink}"
    rounded: "{rounded.control}"
    typography: "{typography.label}"
    padding: "0 1rem"
    height: "2.5rem"
  button-primary-hover:
    backgroundColor: "{colors.go-hi}"
    textColor: "{colors.go-ink}"
  button-quiet:
    backgroundColor: "transparent"
    textColor: "{colors.soft}"
    rounded: "{rounded.control}"
    typography: "{typography.label}"
    padding: "0 1rem"
    height: "2.5rem"
  button-quiet-hover:
    backgroundColor: "{colors.hover}"
    textColor: "{colors.ink}"
  button-danger:
    backgroundColor: "transparent"
    textColor: "{colors.red}"
    rounded: "{rounded.control}"
    typography: "{typography.label}"
    padding: "0 0.875rem"
    height: "2.375rem"
  button-danger-solid:
    backgroundColor: "{colors.red}"
    textColor: "{colors.go-ink}"
    rounded: "{rounded.control}"
    typography: "{typography.label}"
    padding: "0 0.875rem"
    height: "2.375rem"
  field:
    backgroundColor: "{colors.pit}"
    textColor: "{colors.ink}"
    rounded: "{rounded.control}"
    padding: "0.5rem 0.75rem"
    height: "2.5rem"
  form-plate:
    backgroundColor: "{colors.ground}"
    rounded: "{rounded.plate}"
    padding: "1.5rem"
  form-plate-admin:
    backgroundColor: "{colors.pit}"
    rounded: "{rounded.control}"
    padding: "1.5rem 1.75rem"
  account-menu:
    backgroundColor: "{colors.pit}"
    textColor: "{colors.soft}"
    rounded: "{rounded.control}"
    padding: "0.375rem"
    width: "15rem"
  code-plate:
    backgroundColor: "{colors.pit}"
    textColor: "{colors.soft}"
    rounded: "{rounded.plate}"
    padding: "1rem 1.25rem"
  inline-code:
    backgroundColor: "{colors.pit}"
    textColor: "{colors.name}"
    rounded: "{rounded.chip}"
    padding: "0.1em 0.35em"
---

# Design System: vinuka.dev

> **Scope.** This file covers one world on two surfaces: the public site (`templates/layout.html` and every page extending it, `<body class="pub">`, styled by the `.pub` block of `public/assets/css/global.css` and by `post.min.css` for post bodies) and the admin (`templates/admin/*`, `<body class="adm">`, styled by `public/assets/css/admin.css`, which global.css imports at its top). Both declare the same palette on their own scope. Where the admin differs (its top row, the account menu, dense lists, the danger red), the difference is stated in place. The chat and secret client CSS after the `.pub` block is shared by both surfaces; the admin restyles it in its own section 13.

## Overview

**Creative North Star: "Annotated source"**

Every page, public or admin, reads like a well-annotated Rust source file printed in rustc's diagnostic typography. One thin vertical rail runs down the page; a narrow gutter to its left carries short code-voice labels that say what each block is (`-->` for the page head, `mod` for a section, `fn` for a post, `//` for something commented out, a number or a time for an entry, `=` for notes and totals). Content hangs off the rail's right side. A `-->` locator line names the real path of the thing you are looking at; `= note:` lines carry facts; `^^^^` carets underline what matters, the way rustc underlines a span.

The world is pure e-ink-dark: one charcoal ground, a ramp of greys, and no hue. It is two-tone in commitment: ground, rail, type. There are no bands, cards or slabs. The only boxes hold something you type into (fields, the newsletter and contact forms, the secret and chat-join plates, the admin's signed-out plates) or code you read in a post. State is a mark, not a fill: the current tab, the current page, the hovered row and the current contents heading are all marked by carets or a `-->`, never by a coloured background. Because there is no hue, the code voice is told apart by weight and slant. The single exception is the admin's danger red, kept for destructive actions and errors so that a delete never looks like a save.

Prose and headings are calm, tightly tracked Roboto Flex; everything that belongs to the code voice (gutter, locators, notes, dates, tags, tabs, buttons, keys, slugs) is JetBrains Mono with ligatures off so `-->` stays three literal characters. Motion is restrained to one signature: carets drawing in under a row title on hover or focus. Nothing animates on load.

**Key Characteristics:**
- One charcoal ground everywhere; depth comes from a darker pit for inputs and code, never from shadows.
- A 1px rail with a gutter of mono labels structures every page, public and admin.
- Light-grey carets (an SVG `^` tile) mark the current and the important.
- No hue: bold and italic carry the code voice's distinctions; red appears only in the admin, for danger.
- Frames only around forms, fields and code.
- Two voices: Roboto Flex prose, JetBrains Mono annotations with ligatures off.
- Live facts in the locator (real paths, counts, the live Sri Lanka time on home, the last change on admin home).

## Colors

A strictly achromatic grey ramp on a #1C1C1C ground (the owner's Ghostty e-ink theme on a darker base), with one light grey for state and action, and one red that lives only in the admin.

### Primary
- **Caret Grey** (go): carets under the current tab, the current page and hovered row titles; the hanging caret note on the home heading; link hover colour and underline; the `help:` form headings; the `ok` and `note` words in diagnostics and form results; the focus outline and the field focus ring; the share line under admin top links; and the fill of the one primary button per view. Text on it is **Caret Ink** (go-ink, the ground colour); its hover lifts to **Caret Lift** (go-hi), which matches Ink.

### Secondary
- **Keyword Grey** (mark): on the public site, the `fn` / `mod` gutter marks, `Post` in `Post::read_more()`, and the `#[derive( … )]` brackets on a tag page heading. It is a syntax tone for keywords, never for emphasis or actions. The admin sets the same marks in Ink.
- **Identifier Grey** (name): `read_more`, the tag name inside `#[derive(…)]`, inline code in posts, and highlight.js titles. It names things; it does not mark state.

### Tertiary
- **Comment Grey** (comment): the same value as Faint, named for its role. Gutter labels, `///` summary prefixes, the keys of `= note:` / `= derive:` / `= stack:` / `= help:` lines, `#` / `##` beside post headings, the `<-` / `->` direction labels on next/previous, blockquote rules, and highlight.js comments. It is the annotation layer.
- **Danger Red** (red): admin only. Destructive buttons (an outlined Delete, the one filled Delete on a confirm page), the `-` gutter mark on the record a delete removes, rustc-style `error:` lines, invalid fields, a failed-upload tag and the Log out item's hover. Its border tone is **Danger Hairline** (red-line); a hovered danger button gets an 8% red wash. On the public site `--red` resolves to Ink, so a public `error` word is set apart by weight, not hue.

### Neutral
- **Charcoal Ground** (ground): the page, everywhere. Also the colour of the cover that hides row-title carets at rest, and of the admin's sticky action bar.
- **Pit Black** (pit): inside fields, code blocks, inline-code chips, the admin's signed-out plates and account menu, the drop zone, the photo's empty state and the skip link.
- **Hover Grey** (hover): the fill behind a hovered quiet button, social icon or menu item, and the checked option of an admin segmented choice; the one place a fill means state.
- **Hairline** (line): plate, field and button borders, table rules, `<hr>`, the underline of note links, the admin's dashed total and result rules.
- **Rail Grey** (rail): the 1px rail itself, and nothing else.
- **Edge Grey** (edge): field and quiet-button borders on hover, and the dashed border of the admin drop zone. A border tone only, never text.
- **Ink** (ink): headings, the current tab, names, row titles, counts.
- **Soft** (soft): body copy, note values and quiet-button text.
- **Muted** (muted): locators, tabs at rest, post summaries, entry text, labels, hints.
- **Faint** (faint): dates and times, placeholders, admin gutter labels and note keys, disabled pager steps. It is the dimmest text tone and still clears 4.5:1 on the ground (4.94:1); nothing dimmer carries text.

Contrast on the ground (#1C1C1C): Ink 12.67, Caret Lift 12.67, Caret Grey 11.50, Identifier Grey 10.61, Soft 9.57, Keyword Grey 8.78, Muted 6.06, Danger Red 5.90, Faint and Comment Grey 4.94. Every text token passes WCAG AA for body text. Caret Ink on Caret Grey is 11.50; Caret Ink on Danger Red is 5.90. Edge Grey (3.20) clears the 3:1 non-text bar and is never used for text.

### Named Rules
**The No Hue Rule.** Every colour on the public site is a grey. Distinctions that a palette would carry are carried by weight, slant and position instead. A new hue on a public surface is a bug.

**The Code Voice Without Hue Rule.** Keywords are bold: `fn` and `mod` gutter marks, `#[derive]`, `Post::`. Comments and annotation keys are italic: `///` summaries, `//` drafts and disabled people, `= key:` note keys, `help:` form headings, highlight.js comments. Weight and slant never decorate; they only classify.

**The Red Means Danger Rule.** Red (#ff6467) exists only in the admin, and only on destructive actions, the record a delete removes, and errors. Nothing decorative is red, and the public site has no red at all.

**The One Primary Button Rule.** Each view has at most one filled Caret Grey button; every other action is a quiet outlined button or a mono link. A confirm page's one action is the filled red Delete instead.

## Typography

**Display Font:** Roboto Flex (with ui-sans-serif, system-ui)
**Body Font:** Roboto Flex (with ui-sans-serif, system-ui)
**Label/Mono Font:** JetBrains Mono (with ui-monospace, SFMono-Regular, Menlo), ligatures off

**Character:** A quiet humanist sans in heavy-but-not-bold weights (600–640) with tight negative tracking carries everything a person reads; a literal, ligature-free monospace carries everything the "compiler" says about it.

### Hierarchy
- **Display** (640, fluid 2.25rem to 3.75rem, 1.04): public page headings after the `-->` locator. The home heading is slightly smaller (to 3.5rem) and the post heading tops out at 3.25rem. Balanced wrap.
- **Display admin** (640, 2.125rem phone / 2.75rem from 48rem, 1.05): admin page heads. A key used as a page title (a short link) is mono 500 at 1.75rem / 2.25rem.
- **Headline** (620, 1.5rem, 1.2): public `mod` section heads (Latest articles, Key projects, Experience). Admin section heads are 620 at 1.25rem.
- **Title** (600, 1.1875rem phone / 1.3125rem from 48rem, 1.5): post titles on the public rail; entry titles (projects, experience) at 1.1875rem / 1.4.
- **Row title** (600, 1.03125rem, 1.45): admin list rows; keys and paths as row titles drop to mono 500 0.875rem. Admin home events are 550 at 0.96875rem.
- **Body** (400, 1.0625rem, 1.78 in posts / 1.7 for the lede): the post body at a 68ch measure, about copy at 64ch, the home lede at 62ch (1.125rem from 48rem). Admin body is 1rem/1.6.
- **Body small** (400, 0.96875rem, 1.65–1.7): post summaries, entry text, skill descriptions, at 66–70ch.
- **Label** (mono 400, 0.8125rem, 1.5, 0.01em): locators, `= note:` lines, dates, tags, pager, form results, admin hints and `error:` lines. Public nav is 0.875rem (0.9375rem from 48rem); the admin top row is 0.875rem. Buttons are mono 600: 0.875rem public, 0.8125rem admin.
- **Gutter** (mono 500, 0.75rem phone / 0.8125rem from 48rem, 0.02em): gutter labels, right-aligned against the rail.
- **Tag heading** (mono 500, fluid 1.75rem to 2.75rem, -0.02em): the `#[derive(tag)]` heading on tag pages, the one place the mono voice takes display size.
- **Totals** (600, 1.625rem, -0.02em, tabular): the admin home's counts, right-aligned in a notes table.

### Named Rules
**The Literal Arrow Rule.** Ligatures are off in the mono voice (`font-variant-ligatures: none; font-feature-settings: "calt" 0, "liga" 0`). `-->`, `<-` and `->` are typed characters, never arrow glyphs. A later `font` shorthand resets `font-variant-ligatures`, and Chrome then forms the arrow anyway, so every mono element that can carry an arrow also sets a non-zero letter-spacing (0.01em; the gutter uses 0.02em), which suppresses the ligature. New mono elements carrying `->` add it.

**The No-Caps Rule.** Headings are sentence case with negative tracking; tabs and the admin top row are lowercase mono. Nothing on the public site or in the admin is set in uppercase.

**The Two Voices Rule.** If a person wrote it, it is Roboto Flex. If it annotates, locates, dates, tags, counts or navigates, it is JetBrains Mono.

## Layout

A centred container holds a single spatial grammar: **the rail**. The public container is max 76rem with inline padding clamp(1rem, 4vw, 3.5rem); the admin's is max 84rem with clamp(1.5rem, 4vw, 3rem) from 48rem and 1rem (plus safe-area insets) on phones. Every block is a two-column grid: a gutter column holding a right-aligned mono label, then the content, separated from the gutter by a 1px Rail Grey border and padded from it. The gutter is 4.5rem from 48rem on both surfaces; on phones it is 2rem public and 2.75rem admin (wide enough for a `14:05` log time), with content padding 1rem public and 0.875rem admin (1.75rem from 48rem on both). The rail runs unbroken from the page head to the footer.

Vertical rhythm lives **on** the rail. Space between consecutive blocks is a lead added to the top of the block's own gutter and content (so the rail continues through it), never a margin between blocks, which would leave a gap in the rail. Bare stretches of rail separate groups: public short 1.5rem / 2rem and long 3rem / 4.5rem; admin short 1.25rem / 1.75rem and long 2.5rem / 3.5rem (phone / from 48rem). Consecutive public posts sit 1.75rem / 2.25rem apart and entries 2rem; admin rows sit 1rem apart and home events 0.875rem, which makes the admin's lists denser than the public site's.

Responsive behaviour stacks in place rather than reflowing into new shapes. Breakpoints: 40rem (pager shows numbers instead of "2/3"; diagnostics stop wrapping; admin segmented choices stop filling the width), 48rem (wider gutter, a row's date moves beside its title, skills become a two-column name|description grid, `#` / `##` appear beside post headings, the admin tabs join the brand's line and admin form grids go two-column), 64rem (public home hero gains a 19rem newsletter column; about prose sits beside its sticky `= note:` facts; contact sits beside its form; a post sits beside its sticky 15rem contents list; admin home sets its 19rem totals column beside recent changes and an admin record sets its 18rem `= key:` notes beside the work; an admin page head puts its actions beside the title), 80rem (admin three-column form grid).

### Named Rules
**The Unbroken Rail Rule.** Space between blocks is lead on the rail or a bare rail stretch, never a margin that cuts the rail.

**The No Bands Rule.** One ground for the whole page. No full-width bands, no alternating section backgrounds, no cards around list items.

## Elevation & Depth

Flat. There are no shadows on either surface. Depth is tonal and one step deep: Pit Black sits a shade below the ground for things you type into, code you read, the admin's signed-out plates and its account menu; Hover Grey sits a shade above it for a hovered quiet control. Structure comes from the rail and hairlines, not from lift. The admin's field focus draws a 1px Caret Grey ring with `box-shadow: 0 0 0 1px` beside a Caret Grey border; that is a focus ring, not elevation.

### Named Rules
**The Flat Ground Rule.** No elevation shadows anywhere. If something needs separating, it gets a hairline or a place on the rail. A popover (the account menu) is a Pit Black plate with a hairline, not a lifted card.

## Shapes

Mostly straight lines: the vertical rail, horizontal hairlines on tables, contents and `<hr>`, the admin's dashed total rules. Corners are small and few: inline-code chips and menu items (4px), buttons, fields, segmented choices, the account menu, the preview pane, the drop zone, the admin's signed-out plates and the copy button (6px, 5px on copy), and the public's form plates and code plates (8px). The profile photo is the one circle. The signature shape is the caret, an 8×6 SVG `^` stroked in Caret Grey (#D4D4D4), tiled under text with `round no-repeat` so the row always ends on a whole caret.

## Components

### Buttons
Mono, compact and quiet; one filled light-grey button per view.
- **Shape:** gently rounded (6px), mono 600. Public: 2.5rem tall (2.75rem for the large page-level action), 0.875rem, padding 0 1rem. Admin: 2.375rem tall (2.75rem on coarse pointers), 0.8125rem, padding 0 0.875rem; a small variant is 2rem / 0.75rem. Admin buttons may carry a quieter second phrase in regular weight at 70% opacity ("New post *Write in Markdown*").
- **Primary:** Caret Grey fill, Caret Ink text, Caret Grey border. Used for Join, Send, Reveal secret, Back to Home, Try again, and in the admin New post, Save / Publish, Create link, Sign in with a passkey.
- **Hover / Focus:** primary lifts to Caret Lift; quiet buttons gain a Hover Grey fill, Edge Grey border and Ink text (admin hover only on fine pointers). Press scales to 0.97 over 160ms (off under reduced motion). Focus is a 2px Caret Grey outline offset 3px.
- **Quiet:** transparent with a Hairline border and Soft text (See more, Go back, Search, Cancel).
- **Danger (admin):** outlined in Danger Hairline with Danger Red text, gaining a red border and an 8% red wash on hover. The filled red Delete, with Caret Ink text, is reserved for the one action on a confirm page.
- **Text buttons (admin):** copy, edit and open inside a `= note:` line are underlined mono text in Soft with a Hairline underline that turns Caret Grey on hover; the danger text button is red.

### Inputs / Fields
- **Style:** Pit Black fill, Hairline border, 6px corners, Faint placeholder. Roboto Flex 1rem public, 0.9375rem admin (1rem on coarse pointers so iOS does not zoom); keys and slugs use mono 0.8125rem.
- **Focus:** public fields swap the border for a 2px Caret Grey outline at offset 0. Admin fields turn the border Caret Grey and add a 1px Caret Grey ring. Hover raises the border to Edge Grey on both.
- **Prefixed field (admin):** a fixed mono prefix in Faint (`/posts/`, `vinuka.dev/`) inside the same frame as the field.
- **Segmented choice (admin):** radio options drawn as one framed row with hairline dividers; the checked option is Hover Grey with Ink 700 text. Fills the width below 40rem.
- **Error:** an invalid admin field turns its border red; why the last action failed is one rustc-style line above the form, `error:` in bold then the message, all in Danger Red.
- **Labels:** mono 500 (0.8125rem public, 0.75rem admin) in Muted above the field; optional fields add an italic Faint "optional".

### Form plates
The only boxes beyond fields. On the public site, a Hairline border at 8px corners on the ground (no fill), 1.25rem padding (1.5rem from 48rem); each opens with a mono 600 `help:`-style heading (the newsletter's is `help: stay up to date`). Used for the newsletter signup, the contact form, the secret reveal and shown states, and the chat-join form. In the admin, the signed-out pages (sign in, setup, invites, messages) use a Pit Black plate with a Hairline border at 6px, 1.25rem padding (1.5rem 1.75rem from 48rem), its fields set on the ground for contrast.

### Form results
Responses from the newsletter and contact forms read as a single diagnostic line in mono 0.8125rem: an `ok` key in Caret Grey or a bold `error` key, then the message in Soft. Admin saves confirm with a `= note:` line in Soft.

### Navigation
- **Public top row:** mono, `vinuka.dev` in Ink on the left, `home blog about` in Muted on the right. Hover turns a tab Ink; the current tab is Ink with a row of carets beneath it. No fills, no pills. On phones the row keeps the same shape at 0.875rem.
- **Admin top row:** mono 0.875rem lowercase: `vinuka.dev` in Ink with `/admin` in Faint, then the tabs `home posts links assets about chat secrets people` in Muted, the current one Ink over carets, then the signed-in person at the right (`Vinuka Kodituwakku · owner`, with a chevron). On phones the tabs drop to their own full-width line and scroll sideways with no scrollbar; the person shortens to their initials. The about page's two lists use the same caret-marked mono subtabs.
- **Account menu (admin):** the person opens a popover: a Pit Black plate with a Hairline border at 6px, min 15rem, 0.375rem padding, holding the name (Roboto Flex 600) and role in mono, then mono 500 0.8125rem items (Account and passkeys, Purge cache, Log out) separated into groups by hairlines. Items fill Hover Grey on hover; the current page is Ink 700; Log out washes red on hover. It fades and drops 4px in over 180ms (120ms out) on the strong ease-out; its chevron turns 180° while open. A status line swapped in by htmx (the cache purge) fades up 3px over 180ms.

### The rail block (signature)
Gutter label plus content on a 1px rail. Gutter marks are fixed: `-->` page heads; `mod` section heads and `fn` published posts, both bold (Keyword Grey public, Ink admin); `//` in italic for drafts, non-image assets and disabled people; `1`, `2`, `3` for projects, experience, education and ranked lists; times (`12:48`) for admin home events; `=` for status diagnostics, totals and the footer; a bold red `-` for the record a delete confirm removes; blank for blocks that simply continue (pager, forms, See more).

### Locator and note lines
- **Locator:** under the `-->` gutter mark, mono 0.8125rem: the real path in Soft 500 (`src/vinuka.rs`, `posts/<slug>`, `blog/`, `tags/rust`, `admin/posts`, the requested path on status pages), then its facts in Muted (place and live local time, date and minutes read, page n of m, post count, `5 posts · 2 drafts · 3 published`). An admin record's locator opens with a mono `<- Back`.
- **Note lines:** mono 0.8125rem/1.75, an italic Comment Grey key (`= note:`, `= derive:`, `= stack:`, `= links:`, `= help:`) then the value in Soft. Links inside underline in Hairline and turn Caret Grey on hover.
- **Note lists (admin):** a record's facts as a definition list, `= key:` (the `= ` and `:` drawn by CSS) in italic Faint, the value in Soft with figures in Ink 600; beside the work in an 18rem column from 64rem. Prose-length facts stack key above a Roboto Flex 0.875rem explanation.

### Row on the rail (signature motion)
- **Public post:** `fn` in the gutter; the title (Title role, Ink) with its date in Faint mono beside it from 48rem (above it on phones); a `///` summary in Muted; a `= derive:` note with tag links and `Post::read_more()`.
- **Admin row:** the gutter mark, the title (Row title role, Ink), the date, count or state at the right from 48rem (above the title on phones; views and roles stay after it), then a mono line of facts (`--> /posts/htmx-csp · updated 2026-11-23 07:48`) with actions at its right. A draft's state reads as an italic Muted `draft` tag.
- **The draw-in:** on hover of the row or focus of the title link, carets draw in under the title: a ground-coloured cover over the caret row shrinks to the right over 200ms on `cubic-bezier(0.23, 1, 0.32, 1)`. Under reduced motion the carets appear without the draw.

### Admin home
Recent changes grouped by day under a mono day line (`today  Sun 29 Nov` with `5 changes` at the right), each event a time in the gutter, a title, and a `= post updated` / `= link created` line with its state or views at the right. Beside it from 64rem, a 19rem `Totals` column: a notes table of mono keys with Faint subtitles and large Ink counts on dashed hairlines, then `Top links` as ranked mono rows with a thin share line in Caret Grey on a Hairline track.

### Admin editor and assets
- **Editor:** the markdown field in mono 0.875rem/1.7 beside a live preview pane framed in Hairline at 6px on the ground; loading lines pulse in Hover Grey while the first preview renders. On phones one set of save buttons sits in a sticky action bar on the ground with a Hairline top rule.
- **Drop zone:** a dashed Edge Grey frame at 6px on Pit Black, mono 0.8125rem, turning Caret Grey on hover, focus or drag. Upload results sit under dashed hairlines with 4px thumbnails on Pit Black.

### Carets as emphasis
- Under "Engineer" in the home heading, with a mono note (`backend · systems · infra`) hanging below the carets, right-aligned to the word, as rustc labels a span.
- Under the current tab and the current pagination page (one centred caret).
- In the post contents list, the current heading is pointed at by a mono `-->` in Caret Grey instead.

### Pagination
Mono 500 0.875rem on the rail: `<- prev`, page numbers, `next ->`. Links Muted, Caret Grey on hover; the current page Ink over one caret; unavailable steps Faint at 60% opacity. Below 40rem the numbers collapse to `2/3`.

### Post body
Roboto Flex 1.0625rem/1.78 at a 68ch measure, headings 620 with `#` / `##` in Comment Grey in the gutter from 48rem. Links are Ink with a Caret Grey underline. Code blocks are Pit Black plates with a Hairline border at 8px, a quiet mono copy button on the corner that turns Caret Grey when copied. Syntax highlighting is a grey ramp: base Soft, keywords Ink, titles Identifier Grey, strings and literals #b0b0b0, comments italic Comment Grey. Inline code is a Pit Black chip in Identifier Grey. Tables are hairline rows with mono Muted heads and no fills; on phones each row stacks into labelled lines. Blockquotes are a 1px Comment Grey rule with Muted text. The contents list is a collapsed `<details>` above the post on small screens and a sticky column beside it from 1024px.

### Status diagnostic
404, 429 and 500 tell their story as a real rustc diagnostic in mono 0.875rem/1.75: `error[404]` in bold Ink, a `-->` line with the requested path, a `|`, and an `= note:` with `note` in Caret Grey, followed by an `= help:` line and a list of `-->` suggestions. The admin's delete confirm uses the same voice: a bold Ink `warning:` before the consequence.

### Skills rows
On About, skills are plain name | description rows: name in Ink 600 1.0625rem, description in Muted body-small, stacked on phones and in a 15rem / fluid two-column grid from 48rem. No chips, no bars.

## Do's and Don'ts

### Do:
- **Do** put every block on the rail: a gutter label from the fixed set (`-->`, `mod`, `fn`, `//`, a number or time, `=`, `-` on a delete confirm, or blank) and content padded off a 1px Rail Grey border.
- **Do** space blocks with lead on the rail or a bare rail stretch (public 1.5rem/2rem short, 3rem/4.5rem long; admin 1.25rem/1.75rem short, 2.5rem/3.5rem long).
- **Do** open each page with a `-->` locator naming the real path and live facts.
- **Do** carry facts as `= note:`-style mono lines or `= key:` note lists with italic Comment Grey keys.
- **Do** tell the code voice apart with weight and slant: keywords bold, comments and keys italic.
- **Do** mark current state with carets or a `-->`, never with a fill.
- **Do** keep JetBrains Mono ligatures off so `-->` stays literal, and give any new mono element that carries an arrow `letter-spacing: 0.01em`.
- **Do** frame only forms, fields and code (Hairline border, 6px or 8px corners, no shadow).
- **Do** keep one filled Caret Grey button per view.
- **Do** report admin failures as one rustc-style `error:` line in Danger Red.

### Don't:
- **Don't** add hue to the public site; every public colour is a grey.
- **Don't** use red outside the admin, or in the admin for anything but destructive actions, the deleted record and errors.
- **Don't** add bands, cards, slabs or alternating section backgrounds; the ground is one colour.
- **Don't** use a margin between rail blocks; it breaks the rail.
- **Don't** set headings, tabs or labels in caps, or use a condensed display face.
- **Don't** add shadows or load-time animation.
- **Don't** let the mono voice render arrow ligatures.
