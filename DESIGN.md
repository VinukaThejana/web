---
name: vinuka.dev
description: Two scoped worlds on one codebase. The public site is a dark, code-voiced portfolio and blog; the /admin back office wears a light "Racing livery".
colors:
  # ---- Public site (templates/*.html, templates/components/**; Tailwind v4 palette + Dracula) ----
  site-ground: "#101828"
  site-card: "#1e2939"
  site-raise: "#364153"
  site-line: "#44475a"
  site-line-soft: "#364153"
  site-text: "#f3f4f6"
  site-text-2: "#d1d5dc"
  site-muted: "#99a1af"
  site-faint: "#6a7282"
  site-green: "#05df72"
  site-pink: "#ff79c6"
  site-dracula-green: "#50fa7b"
  site-comment-blue: "#6272a4"
  # ---- Admin "Racing livery" (templates/admin/*, `.adm` scope in global.css) ----
  livery-blue: "#9cc8e8"
  livery-orange: "#f26b1d"
  livery-orange-hi: "#ff8443"
  livery-orange-ink: "#a8440b"
  livery-navy: "#0d1b2a"
  livery-navy-2: "#1f3a55"
  livery-press: "#050c14"
  livery-paper: "#f7f4ee"
  livery-white: "#ffffff"
  livery-hover: "#efeae0"
  livery-grey: "#6e6a64"
  livery-placeholder: "#7c776f"
  livery-line: "#e2ddd3"
  livery-rule: "#cfc8bb"
  livery-ice: "#c9dcec"
  livery-red: "#b3261e"
  livery-red-fill: "#c62828"
  livery-ok: "#1a7f3c"
  livery-drop: "#fff4ec"
  livery-preview-ground: "#101828"
typography:
  # ---- Public site ----
  site-display:
    fontFamily: "Roboto Flex, ui-sans-serif, system-ui, sans-serif"
    fontSize: "1.875rem"
    fontWeight: 700
    lineHeight: 1.2
  site-title:
    fontFamily: "Roboto Flex, ui-sans-serif, system-ui, sans-serif"
    fontSize: "1.25rem"
    fontWeight: 700
    lineHeight: 1.4
  site-body:
    fontFamily: "Roboto Flex, ui-sans-serif, system-ui, sans-serif"
    fontSize: "0.875rem"
    fontWeight: 400
    lineHeight: 1.625
  site-mono:
    fontFamily: "JetBrains Mono, ui-monospace, SFMono-Regular, Menlo, monospace"
    fontSize: "0.75rem"
    fontWeight: 400
  # ---- Admin "Racing livery" ----
  livery-display:
    fontFamily: "Barlow Condensed, Arial Narrow, sans-serif"
    fontSize: "3.75rem"
    fontWeight: 800
    lineHeight: 0.88
    letterSpacing: "0.01em"
  livery-numeral:
    fontFamily: "Barlow Condensed, Arial Narrow, sans-serif"
    fontSize: "3.5rem"
    fontWeight: 800
    lineHeight: 1
    fontFeature: "\"tnum\" 1"
  livery-headline:
    fontFamily: "Barlow Condensed, Arial Narrow, sans-serif"
    fontSize: "1.875rem"
    fontWeight: 800
    lineHeight: 1
    letterSpacing: "0.02em"
  livery-title:
    fontFamily: "Barlow Condensed, Arial Narrow, sans-serif"
    fontSize: "1.25rem"
    fontWeight: 700
    lineHeight: 1
    letterSpacing: "0.08em"
  livery-label:
    fontFamily: "Barlow Condensed, Arial Narrow, sans-serif"
    fontSize: "1.0625rem"
    fontWeight: 700
    lineHeight: 1
    letterSpacing: "0.07em"
  livery-pill:
    fontFamily: "Barlow Condensed, Arial Narrow, sans-serif"
    fontSize: "0.8125rem"
    fontWeight: 700
    lineHeight: 1
    letterSpacing: "0.1em"
  livery-body:
    fontFamily: "Barlow, system-ui, sans-serif"
    fontSize: "1rem"
    fontWeight: 400
    lineHeight: 1.5
  livery-row:
    fontFamily: "Barlow, system-ui, sans-serif"
    fontSize: "0.9375rem"
    fontWeight: 500
    lineHeight: 1.25
  livery-mono:
    fontFamily: "JetBrains Mono, ui-monospace, SFMono-Regular, Menlo, monospace"
    fontSize: "0.875em"
    fontWeight: 400
    fontFeature: "\"calt\" 0, \"liga\" 0"
rounded:
  site-sm: "0.25rem"
  site-md: "0.375rem"
  site-lg: "0.5rem"
  site-full: "9999px"
  livery-slab: "3px"
  livery-control: "6px"
  livery-pill: "999px"
  livery-round: "50%"
spacing:
  site-gutter: "1rem"
  site-card-pad: "1.25rem"
  site-card-pad-lg: "1.5rem"
  livery-xs: "0.375rem"
  livery-sm: "0.75rem"
  livery-md: "1.25rem"
  livery-gutter: "1rem"
  livery-gutter-lg: "2.5rem"
  livery-section: "2.75rem"
  livery-column-gap: "3.5rem"
components:
  # ---- Public site ----
  site-card:
    backgroundColor: "{colors.site-card}"
    textColor: "{colors.site-text-2}"
    rounded: "{rounded.site-lg}"
    padding: "1.25rem"
  site-button:
    backgroundColor: "{colors.site-line}"
    textColor: "{colors.site-text-2}"
    rounded: "{rounded.site-sm}"
    padding: "0.5rem 1rem"
  site-button-hover:
    backgroundColor: "{colors.site-pink}"
    textColor: "{colors.site-ground}"
  site-field:
    backgroundColor: "{colors.site-raise}"
    textColor: "{colors.site-text-2}"
    rounded: "{rounded.site-sm}"
    padding: "0.5rem 0.75rem"
  site-tag:
    backgroundColor: "{colors.site-ground}"
    textColor: "{colors.site-text-2}"
    typography: "{typography.site-mono}"
    rounded: "{rounded.site-sm}"
    padding: "0.25rem 0.5rem"
  site-date-chip:
    backgroundColor: "{colors.site-raise}"
    textColor: "{colors.site-text-2}"
    typography: "{typography.site-mono}"
    rounded: "{rounded.site-full}"
    padding: "0.25rem 0.5rem"
  # ---- Admin "Racing livery" ----
  livery-tab:
    backgroundColor: "transparent"
    textColor: "{colors.livery-navy}"
    typography: "{typography.livery-label}"
    height: "2.75rem"
    padding: "0 0.9375rem"
  livery-tab-current:
    backgroundColor: "{colors.livery-orange}"
    textColor: "{colors.livery-navy}"
  livery-button:
    backgroundColor: "transparent"
    textColor: "{colors.livery-navy}"
    typography: "{typography.livery-label}"
    rounded: "{rounded.livery-control}"
    padding: "0.375rem 1.125rem"
    height: "2.75rem"
  livery-button-primary:
    backgroundColor: "{colors.livery-orange}"
    textColor: "{colors.livery-navy}"
    typography: "{typography.livery-label}"
    rounded: "{rounded.livery-control}"
    padding: "0.375rem 1.125rem"
    height: "2.75rem"
  livery-button-primary-hover:
    backgroundColor: "{colors.livery-orange-hi}"
    textColor: "{colors.livery-navy}"
  livery-button-navy:
    backgroundColor: "{colors.livery-navy}"
    textColor: "{colors.livery-white}"
    typography: "{typography.livery-label}"
    rounded: "{rounded.livery-control}"
    padding: "0.375rem 1.125rem"
    height: "2.75rem"
  livery-button-navy-hover:
    backgroundColor: "{colors.livery-navy-2}"
    textColor: "{colors.livery-white}"
  livery-button-danger:
    backgroundColor: "transparent"
    textColor: "{colors.livery-red}"
    typography: "{typography.livery-label}"
    rounded: "{rounded.livery-control}"
    padding: "0.375rem 1.125rem"
  livery-button-danger-solid:
    backgroundColor: "{colors.livery-red-fill}"
    textColor: "{colors.livery-white}"
    typography: "{typography.livery-label}"
    rounded: "{rounded.livery-control}"
    padding: "0.375rem 1.125rem"
  livery-band-action:
    backgroundColor: "{colors.livery-navy}"
    textColor: "{colors.livery-white}"
    rounded: "{rounded.livery-control}"
    padding: "0 1.75rem 0 1.25rem"
    height: "4.25rem"
  livery-band-action-primary:
    backgroundColor: "{colors.livery-orange}"
    textColor: "{colors.livery-navy}"
  livery-field:
    backgroundColor: "{colors.livery-white}"
    textColor: "{colors.livery-navy}"
    typography: "{typography.livery-body}"
    rounded: "{rounded.livery-control}"
    padding: "0.5rem 0.75rem"
    height: "2.75rem"
  livery-field-readonly:
    backgroundColor: "{colors.livery-hover}"
    textColor: "{colors.livery-navy}"
  livery-pill:
    backgroundColor: "transparent"
    textColor: "{colors.livery-navy}"
    typography: "{typography.livery-pill}"
    rounded: "{rounded.livery-pill}"
    padding: "0.3125rem 0.75rem 0.25rem"
  livery-pill-published:
    backgroundColor: "{colors.livery-navy}"
    textColor: "{colors.livery-orange}"
    rounded: "{rounded.livery-pill}"
  livery-pill-role:
    backgroundColor: "transparent"
    textColor: "{colors.livery-grey}"
    rounded: "{rounded.livery-pill}"
  livery-roundel:
    backgroundColor: "{colors.livery-white}"
    textColor: "{colors.livery-navy}"
    rounded: "{rounded.livery-round}"
    size: "2rem"
  livery-slab:
    backgroundColor: "{colors.livery-navy}"
    textColor: "{colors.livery-white}"
    typography: "{typography.livery-numeral}"
    rounded: "{rounded.livery-slab}"
    padding: "0 1.125rem"
    height: "4.5rem"
  livery-slab-hover:
    backgroundColor: "{colors.livery-navy-2}"
  livery-panel:
    backgroundColor: "{colors.livery-white}"
    textColor: "{colors.livery-navy}"
    rounded: "{rounded.livery-control}"
    padding: "1.5rem"
---

# Design System: vinuka.dev

This file records two visual systems that share one codebase and one stylesheet. They are scoped, not layered. Every token prefixed `site-` belongs to the **public site** (`templates/*.html`, `templates/components/**`, Tailwind utility classes on `<body class="bg-gray-900">`). Every token prefixed `livery-` belongs to the **admin** (`templates/admin/*`, styles under the `.adm` body class in `public/assets/css/global.css`). Neither world's palette, type, shapes or devices apply to the other. When a rule below names one world, it says nothing about the other.

## Overview

**Creative North Star (public site): "The Source File"**

**Creative North Star (admin): "Racing Livery"**

**The public site** reads like an engineer's own source code shown in a dark editor. The ground is deep navy, cards are one step lighter, and the copy is Roboto Flex in grey on navy. The site's voice comes from syntax decorations set in JetBrains Mono and Dracula colours: posts are introduced with a pink `fn`, descriptions follow a comment-blue `///`, dates sit in `#[2025-01-01]` chips, tags read `#[derive(rust)]`, and "read more" reads `Post::read_more()`. Green is the link and accent colour. Pink marks names and syntax. It is a single centred column (max 48rem) with quiet, evenly spaced cards.

**The admin** wears the owner's car-lover side as a classic endurance-racing team identity. A powder-blue shell (the top bar and each page's head band) carries one orange stripe under the bar. Orange is the only action and selection colour. Navy is the ink, the solid buttons and the "pit-board" slabs that hold big numbers. The work ground is a warm off-white. Headings, tabs, buttons and numerals are uppercase Barlow Condensed; running text is Barlow; keys, slugs and URLs are JetBrains Mono. Kinds of record are marked with race-number roundels (a letter or number in a navy ring). It is a light theme, dense but calm, with motion only on state change.

**Key Characteristics:**
- Public: deep navy ground (site-ground) with one card layer (site-card); green for links and accents; pink and comment blue for code-voice decoration only.
- Public: Roboto Flex for all copy; JetBrains Mono only inside syntax decorations, dates and tags.
- Admin: powder-blue shell, one orange stripe, off-white work ground, navy ink and slabs.
- Admin: Barlow Condensed uppercase for every heading, tab, button, label and big numeral; tabular numerals throughout.
- Admin: race-number roundels for record kinds, navy pit-board slabs for counts.
- Admin: state transitions of 160–200ms on a strong ease-out curve; press shrinks to scale(0.97).

## Colors

The two palettes never mix. The admin's post preview is the one place the public ground appears inside the admin, because it shows a post as the public site renders it.

### Primary
- **Signal Green** (site-green): public site only. Links on hover, the green word in headings ("**Software** Engineer", "**Stay** up to date", "**Latest** articles"), social icons, and every focus ring (`focus-visible:ring-2`). This is Tailwind `green-400`.
- **Livery Orange** (livery-orange): admin only. The stripe under the top bar, the current tab's fill, the primary button and the primary band action, the subtab underline, field focus border and halo, focus outlines, caret, `accent-color`, the drag-over drop zone border, the text in Published pills, and link underlines. **Bright Orange** (livery-orange-hi) is its hover fill. **Burnt Orange** (livery-orange-ink) is orange used as text on paper (current menu item, hovered links), because the stripe orange is too light for text.

### Secondary
- **Dracula Pink** (site-pink): public site only. Syntax markers (`fn`, `#[derive(`, `Post`), the owner's name in the intro, dates on project cards, the code icon in the hero, and the Join button's hover fill.
- **Powder Blue** (livery-blue): admin only. The top bar, the page-head band, the signed-out page ground, the phone sticky action bar, and the uppercase labels inside navy slabs.
- **Livery Navy** (livery-navy): admin only. All ink, 2px frames and rules, navy buttons and band actions, the avatar, pit-board slabs, record slabs, the signed-out plate, and Published pill fill. **Navy Two** (livery-navy-2) is navy's hover fill and secondary ink on blue. **Press Navy** (livery-press) is the dark ledge under solid buttons (see Elevation).

### Tertiary
- **Dracula Green** (site-dracula-green): public site only. Tag names inside `#[derive(...)]` and `read_more`, and some focus rings in components.
- **Comment Blue** (site-comment-blue): public site only. The `///` before post descriptions.
- **Ice** (livery-ice): admin only. Secondary text on navy (slab sublabels, band-action hints, record values, text in the signed-out plate).

### Neutral
- **Public:** **Deep Navy Ground** (site-ground, Tailwind `gray-900`) is the page. **Card Navy** (site-card, `gray-800`) is every card. **Raised Slate** (site-raise, `gray-700`) fills inputs and date chips. **Dracula Line** (site-line, `#44475a`) borders cards and fills buttons and project tags. Text runs **Near White** (site-text) for post titles, **Soft Grey** (site-text-2) for most copy, **Muted Grey** (site-muted) for descriptions and the footer, and **Faint Grey** (site-faint) for punctuation in code decorations.
- **Admin:** **Paper** (livery-paper) is the work ground. **White** (livery-white) fills fields, panels, the menu, the board frame and roundels. **Warm Hover** (livery-hover) is row and menu hover and read-only fields. **Warm Grey** (livery-grey) is secondary text; **Placeholder Grey** (livery-placeholder) is placeholders only. **Hairline** (livery-line) divides rows; **Rule** (livery-rule) is field borders, role pills and the drop zone's dashed edge. **Alarm Red** (livery-red) and **Red Fill** (livery-red-fill) are destructive states only. **Pit Green** (livery-ok) is the success note's icon only. **Drop Cream** (livery-drop) fills the drop zone while dragging.

### Named Rules
**The One Stripe Rule (admin).** Orange appears as one 5–6px stripe under the top bar and otherwise only where the user can act or where something is selected or live. It never decorates a card or a heading.

**The Syntax-Only Pink Rule (public).** Pink is for code-voice markers and names. Green, not pink, is the link and focus colour.

**The Scoped Palette Rule.** A `site-` colour is never used under `.adm`, and a `livery-` colour is never used on the public site. The admin's post preview (livery-preview-ground) is the single deliberate exception.

## Typography

**Public site.** **Body and display:** Roboto Flex (with ui-sans-serif, system-ui). **Mono:** JetBrains Mono, only for syntax decorations, dates and tags. Both self-hosted, latin subset, weights 400–700.

**Admin.** **Display, headings, labels and numerals:** Barlow Condensed 700/800, always uppercase (with Arial Narrow). **Body:** Barlow 400/500/600 (with system-ui). **Mono:** JetBrains Mono, ligatures off, for keys, slugs, URLs and the markdown editor. All self-hosted from Google Fonts, latin subset.

**Character:** The public pairing is a plain humanist sans for reading with mono used as punctuation. The admin pairing is a narrow, loud condensed face for anything you scan or press, and a quiet grotesque for anything you read.

### Hierarchy (public site)
- **Display** (700, 1.875rem): the home hero line and page titles.
- **Title** (700, 1.25rem): section headings and card titles.
- **Body** (400, 0.875rem, relaxed leading): card copy and descriptions, inside a 48rem column (36rem for the intro paragraph).
- **Mono** (400, 0.75rem): date chips, tags, `Post::read_more()`.
- Navigation and footer are 0.875rem.

### Hierarchy (admin)
- **Display** (800, 2.75rem on phones, 3.75rem from 64rem, line-height 0.88–0.9, uppercase): the page title in the blue band. A key or slug as a page title switches to mono 500 at 2rem/2.75rem, as typed.
- **Numeral** (800, 3.5rem, tabular): pit-board slab and record-slab numbers. Mini slabs in the band use 2.25rem/2.75rem.
- **Headline** (800, 1.5rem rising to 1.875rem, 0.02em tracking): section headings ("Recent changes", "Totals").
- **Title** (700, 1.25rem, 0.08em tracking): sub-section headings ("Top links", "Pending invites"); day headings in the change log are 1.1875rem at 0.09em.
- **Label** (700, 1.0625rem, 0.07em tracking, uppercase): tabs (1.1875rem on desktop), buttons, menu items, table headers (0.9375rem). Band actions are 1.3125rem/1.4375rem.
- **Body** (400, 1rem, 1.5): running text. Row subjects are 500 at 0.9375rem; secondary lines are 0.8125rem Warm Grey.
- **Pill** (700, 0.8125rem, 0.1em tracking, uppercase): status and role pills.

### Named Rules
**The Condensed Means Act Rule (admin).** Barlow Condensed uppercase is for what you scan or press: titles, tabs, buttons, labels, numbers. Sentences are always Barlow in sentence case.

**The Tabular Numbers Rule (admin).** Every count, time and date sits on tabular numerals so columns of numbers align.

**The Mono Is Literal Rule (both worlds).** JetBrains Mono marks something literal: on the public site, code syntax; in the admin, a key, slug, URL or markdown source.

## Layout

**Public site.** One centred column, `max-width: 48rem` with a 1rem gutter. Navigation is three centred text links at the top; the footer is a centred line. Sections stack vertically with generous padding (3rem for the hero, 2rem otherwise). Cards are full-width in the column and stack 2rem apart. Phone and desktop share the layout; the only changes at `sm` (40rem) are small text and flex-direction shifts.

**Admin.** Full-width, left-aligned, three horizontal strata: the blue top bar, the blue page-head band, and the paper work area. Every page starts at the same left edge: a 1rem gutter on phones and 2.5rem from 64rem. The single breakpoint is 64rem (48rem for the delete confirmation's side-by-side layout; 40rem for the table reflow).
- **Top bar:** on phones, wordmark and avatar on one row and a sideways-scrolling tab row beneath; from 64rem, one 4.75rem row of wordmark, tabs and account.
- **Band:** title and a one-line tabular status at left, actions at right on desktop; on phones the actions stack full width under the title.
- **Work area:** from 64rem, Home and record pages use a two-column grid of `1fr | 22.5rem` with a 3.5rem gap (the work beside its slabs); on phones the side column falls below. Sections are 2.75rem apart.
- **Tables** reflow on phones: the header hides, each row becomes a block with its roundel at left, the title full width, then status, numbers and actions on one line.
- **Post editor:** markdown and live preview side by side from 64rem (70vh each); on phones they stack and a sticky blue action bar with an orange top stripe holds the save buttons above the safe area.
- **Signed-out pages** (login, setup, invite, messages): a full-height blue ground with a centred navy plate, max 30rem.

## Elevation & Depth

**Public site.** Mostly flat with tonal layering (ground, then card, then raised input). Cards carry a 1px border and gain Tailwind's soft `shadow-md` on hover; post cards instead brighten their border on hover. That lift is the public site's only shadow.

**Admin.** Flat. Depth comes from colour blocks (blue shell over paper, navy slabs inside a white board frame) and from 2px navy frames, not from shadows. The account menu is the one floating surface: white, 2px navy border, 6px radius, no shadow. The field focus halo (3px, orange at 25% alpha) is a focus treatment, not elevation. The phone action bar uses a 100vmax spread in blue, clipped horizontally, to paint the bar edge to edge.

The shipped build also gives solid buttons and band actions a hard press ledge (a zero-blur Press Navy offset below the button, 3–4px, that collapses on press). It is recorded here because it exists, not as a rule: see Do's and Don'ts.

### Named Rules
**The Frames, Not Shadows Rule (admin).** Separate surfaces with a 2px navy frame or a block of colour. Do not add blurred shadows.

## Shapes

**Public site.** Gently rounded: cards 0.5rem, buttons and inputs 0.25rem, tags 0.25rem, date chips and the profile photo fully round. Borders are 1px (the profile photo has a 4px Dracula Line ring).

**Admin.** Firm and mechanical. Controls and frames (buttons, fields, notes, panels, the board, the menu, thumbnails, the preview) use a 6px radius. Slabs inside a frame use 3px. Pills are fully round; roundels and the avatar are circles. Frames and solid buttons use 2px navy borders; fields use 1.5px Rule borders; row dividers are 1px hairlines; section heads and table heads sit on a 2px navy rule. The signed-out plate is square with a 6px orange top edge, like the bar. The current subtab carries a 5px orange underline.

## Components

### Buttons
Admin: one shape, four colourings, condensed uppercase labels.
- **Shape:** 6px radius, 2px border, min height 2.75rem (2.25rem small, 2.75rem again on coarse pointers; 3.5rem large in the editor band).
- **Primary:** Livery Orange fill with navy text and navy border.
- **Navy:** navy fill, white text. **Outline (default):** transparent with navy border and text. **Danger:** red border and text; **Danger solid:** red fill, white text.
- **Hover / Focus:** hover only on fine pointers: primary goes Bright Orange, navy goes Navy Two, outline gains a 6% navy tint, danger a red tint. Focus is a 3px orange outline at 3px offset; on the blue shell and on orange fills it turns navy. Disabled is 45% opacity. Transitions run 160ms on `cubic-bezier(0.23, 1, 0.32, 1)`; outline buttons press to scale(0.97).
- **Band actions:** the head band's big buttons (4.25rem tall on desktop, 3.625rem on phones): an inline SVG icon, a condensed label and a small Ice hint (navy on the orange one). One orange "New post", the rest navy.

Public: a single button style. Dracula Line fill, Soft Grey text, 0.25rem radius, 0.5rem 1rem padding; hover fills pink with Deep Navy text; disabled is 50%.

### Chips and pills
- **Admin pills:** 1.5px navy border, fully round, condensed uppercase. Published is navy fill with orange text; Draft is outline; role pills use the Rule border and grey text; bad is red.
- **Public chips:** date chips are fully round Raised Slate with mono `#[date]`; tags are Deep Navy with `#[derive(tag)]` mono decorations; project tags are Dracula Line fill.

### Cards / Containers
- **Public card:** Card Navy, 1px Dracula Line border (post cards use `gray-700`, brightening on hover), 0.5rem radius, 1.25–1.5rem padding.
- **Admin panel:** white, 2px navy frame, 6px radius, 1.25rem (1.5rem desktop) padding. Lists are open rows with 1px hairlines under a 2px navy top rule, not cards.

### Inputs / Fields
- **Admin:** white, 1.5px Rule border, 6px radius, min height 2.75rem. Hover darkens the border to Warm Grey. Focus turns the border orange with a 3px orange halo at 25% alpha and no outline. `:user-invalid` is a red border. Read-only uses Warm Hover. Keys, slugs and the markdown editor are mono with ligatures off.
- **Admin drop zone:** 2px dashed Rule border on paper; orange border with Drop Cream fill on hover, focus and drag.
- **Public:** Raised Slate fill, 1px `gray-500` border, 0.25rem radius; focus is a 2px green ring.

### Navigation
- **Admin top bar:** powder blue with a 5px (6px desktop) orange stripe. Wordmark "VINUKA.DEV" in condensed 800 with a small tracked "ADMIN". Tabs are condensed uppercase navy; the current tab is filled orange edge to edge; hover is an 8% navy tint. Account at right: name and role (desktop), a navy initials avatar and a chevron, opening a native popover menu that fades and drops from scale(0.97) over 180ms (120ms to close). Phones scroll the tabs sideways.
- **Admin subtabs:** condensed uppercase grey labels on a 2px navy rule; the current one is navy with a 5px orange underline.
- **Public:** three centred 0.875rem text links that turn green on hover.

### Race-number roundel (admin signature)
A 2rem white circle with a 2px navy ring and a condensed 800 letter or number: P post, L link, U person, E experience, a project's position. It leads every change-log row, table row and delete confirmation. It is the only kind marker; there are no icon badges for kinds.

### Pit board (admin signature)
A white board with a 2px navy frame and 6px padding holding navy slabs 6px apart. Each slab (4.5rem tall, 3px radius) shows a big right-aligned tabular numeral, a condensed uppercase Powder Blue label and an Ice sublabel, and links to its section (Navy Two on hover). Variants: the band's mini board (smaller numerals), the record slab beside an edit form (a number and a definition list), and the zero slab that stands in for an empty section with its main action.

### Change log (admin Home)
Day groups headed in condensed uppercase on a 2px navy rule, with the date and change count in grey. Each row is one link on a 1px hairline: roundel, tabular time (desktop), subject (Barlow 500 for titles, mono for link keys with a grey `→ target`), then a pill or a condensed tabular view count, then a chevron. Top links beside it carry a 4px share bar, navy on hairline.

### Delete confirmation (admin)
The record (roundel, name, detail) in a white 2px-framed box, with Cancel and the red Delete as full-height joined buttons below on phones and beside it from 48rem.

### Public post card (public signature)
Card Navy, title prefixed with a pink mono `fn` (and a faint `()` on hover), date chip top right, `///` comment-blue description, `#[derive(tag)]` tags, and `Post::read_more()` with an arrow that slides 4px on hover.

## Do's and Don'ts

### Do:
- **Do** scope every new admin style under `.adm` with `livery-` tokens, and every public style with the site's Tailwind classes and `site-` tokens.
- **Do** keep orange (#f26b1d) in the admin for the stripe, the current tab, the primary action and focus; use Burnt Orange (#a8440b) when orange must be text on paper.
- **Do** set admin headings, tabs, buttons and numbers in uppercase Barlow Condensed with tabular numerals, and sentences in Barlow.
- **Do** mark admin record kinds with a race-number roundel and show admin counts on navy pit-board slabs.
- **Do** keep admin motion to state changes: 160–200ms, `cubic-bezier(0.23, 1, 0.32, 1)`, press to scale(0.97); drop movement under reduced motion.
- **Do** keep hover effects behind `(hover: hover) and (pointer: fine)` in the admin.
- **Do** keep the public site's code voice (`fn`, `///`, `#[derive(...)]`) in JetBrains Mono, hidden from screen readers when decorative.

### Don't:
- **Don't** use Livery Orange, Powder Blue, Barlow or Barlow Condensed on the public site.
- **Don't** use the public navy ground, green, pink, Dracula colours or Roboto Flex in the admin (the post preview's public ground is the one exception).
- **Don't** add a second orange stripe, checkered flags, cars, speed lines, gradients or glows to the admin.
- **Don't** add blurred shadows to admin surfaces; frame them with 2px navy or a colour block.
- **Don't** extend the press ledge under admin buttons to any new element (cards, panels, slabs, fields). It is carried by the shipped buttons, not a system device.
- **Don't** use pink for public links or focus; green is the public action colour.
- **Don't** put decorative kicker or eyebrow labels above headings in either world. The admin's condensed back link above a band title (for example "← Posts") is navigation, not a label, and stays.
