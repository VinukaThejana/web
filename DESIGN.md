---
name: vinuka.dev
description: One night "racing livery" across the public site and the admin, wrapped around a Rust code voice.
colors:
  ground: "#101828"
  shell: "#1e2939"
  pit: "#0b1220"
  hover: "#162032"
  raise: "#364153"
  line: "#2b3546"
  rule: "#4a5565"
  edge: "#6a7282"
  ink: "#f3f4f6"
  soft: "#d1d5dc"
  muted: "#99a1af"
  go: "#05df72"
  go-hi: "#7bf1a8"
  go-ink: "#03170b"
  go-ledge: "#016630"
  ledge: "#03060c"
  mark: "#ff79c6"
  name: "rgb(80 250 123 / 0.85)"
  code-fn: "#50fa7b"
  code-str: "#f1fa8c"
  comment: "#6272a4"
  red: "#ff6467"
  red-fill: "#c62828"
  red-fill-hi: "#dc2f2f"
typography:
  display:
    fontFamily: "Roboto Flex Cond, Roboto Flex Condensed, Roboto Flex, Arial Narrow, sans-serif"
    fontSize: "3.75rem"
    fontWeight: 800
    lineHeight: 0.88
    letterSpacing: "0.01em"
  headline:
    fontFamily: "Roboto Flex Cond, Roboto Flex Condensed, Roboto Flex, Arial Narrow, sans-serif"
    fontSize: "1.875rem"
    fontWeight: 800
    lineHeight: 1
    letterSpacing: "0.02em"
  title:
    fontFamily: "Roboto Flex Cond, Roboto Flex Condensed, Roboto Flex, Arial Narrow, sans-serif"
    fontSize: "1.5rem"
    fontWeight: 700
    lineHeight: 1.15
    letterSpacing: "0.01em"
  numeral:
    fontFamily: "Roboto Flex Cond, Roboto Flex Condensed, Roboto Flex, Arial Narrow, sans-serif"
    fontSize: "2.75rem"
    fontWeight: 800
    lineHeight: 1
    fontFeature: "tnum"
  body:
    fontFamily: "Roboto Flex, ui-sans-serif, system-ui, sans-serif"
    fontSize: "1rem"
    fontWeight: 400
    lineHeight: 1.5
  label:
    fontFamily: "Roboto Flex Cond, Roboto Flex Condensed, Roboto Flex, Arial Narrow, sans-serif"
    fontSize: "0.875rem"
    fontWeight: 700
    lineHeight: 1
    letterSpacing: "0.12em"
  button:
    fontFamily: "Roboto Flex Cond, Roboto Flex Condensed, Roboto Flex, Arial Narrow, sans-serif"
    fontSize: "1.0625rem"
    fontWeight: 700
    lineHeight: 1
    letterSpacing: "0.07em"
  code:
    fontFamily: "JetBrains Mono, ui-monospace, SFMono-Regular, Menlo, monospace"
    fontSize: "0.8125rem"
    fontWeight: 400
    lineHeight: 1.6
rounded:
  slab: "3px"
  frame: "6px"
  pill: "999px"
  roundel: "50%"
spacing:
  hair: "4px"
  board: "6px"
  xs: "0.5rem"
  sm: "0.75rem"
  md: "1.25rem"
  lg: "2rem"
  xl: "2.5rem"
  split: "3.5rem"
  aside: "22.5rem"
  plate: "40rem"
  measure: "42rem"
  column: "76rem"
components:
  button-go:
    backgroundColor: "{colors.go}"
    textColor: "{colors.go-ink}"
    typography: "{typography.button}"
    rounded: "{rounded.frame}"
    padding: "0.375rem 1.125rem"
    height: "2.75rem"
  button-go-hover:
    backgroundColor: "{colors.go-hi}"
    textColor: "{colors.go-ink}"
  button-outline:
    backgroundColor: "transparent"
    textColor: "{colors.ink}"
    typography: "{typography.button}"
    rounded: "{rounded.frame}"
    padding: "0.375rem 1.125rem"
    height: "2.75rem"
  button-navy:
    backgroundColor: "{colors.raise}"
    textColor: "{colors.ink}"
    typography: "{typography.button}"
    rounded: "{rounded.frame}"
    height: "2.75rem"
  button-danger:
    backgroundColor: "transparent"
    textColor: "{colors.red}"
    typography: "{typography.button}"
    rounded: "{rounded.frame}"
    height: "2.75rem"
  button-danger-solid:
    backgroundColor: "{colors.red-fill}"
    textColor: "{colors.ink}"
    rounded: "{rounded.frame}"
    height: "2.75rem"
  field:
    backgroundColor: "{colors.ground}"
    textColor: "{colors.ink}"
    typography: "{typography.body}"
    rounded: "{rounded.frame}"
    padding: "0.5rem 0.75rem"
    height: "2.75rem"
  top-bar:
    backgroundColor: "{colors.shell}"
    textColor: "{colors.ink}"
    height: "4.75rem"
  nav-tab-active:
    backgroundColor: "{colors.go}"
    textColor: "{colors.go-ink}"
    typography: "{typography.button}"
  page-band:
    backgroundColor: "{colors.shell}"
    textColor: "{colors.ink}"
  pit-slab:
    backgroundColor: "{colors.pit}"
    textColor: "{colors.ink}"
    rounded: "{rounded.slab}"
  roundel:
    backgroundColor: "{colors.ground}"
    textColor: "{colors.mark}"
    rounded: "{rounded.roundel}"
    size: "2rem"
  segmented-on:
    backgroundColor: "{colors.go}"
    textColor: "{colors.go-ink}"
    typography: "{typography.label}"
    height: "2.75rem"
  tag-chip:
    backgroundColor: "{colors.ground}"
    textColor: "{colors.soft}"
    typography: "{typography.code}"
    rounded: "{rounded.slab}"
    height: "1.75rem"
  pill:
    backgroundColor: "transparent"
    textColor: "{colors.ink}"
    rounded: "{rounded.pill}"
    padding: "0.3125rem 0.75rem 0.25rem"
---

# Design System: vinuka.dev

## Overview

**Creative North Star: "The Night Pit Wall"**

One team livery, worn by both the public site and the `/admin` back office: a card-navy top bar with a single green stripe under it, card-navy page bands carrying condensed heavy uppercase titles, a deep navy ground, and darker pit-board slabs that hold real numbers. Inside the livery the public site speaks Rust: post titles are `fn` rows, summaries are `///` doc comments, tags are `#[derive(...)]` chips, links read `Post::read_more()`. The admin speaks the same livery in an operator's register: totals boards, record slabs, segmented controls, a change log.

The system is dense and ruled rather than boxed. Lists are hairline-ruled rows led by race-number roundels, not stacks of rounded cards. Frames exist only to group slabs (a pit board, a facts slab, a pager) or to hold a single-purpose form. Measure-limited text never sits alone in a full-width frame: it is split beside a slab or an aside that fills the rest of the column. Motion is state feedback only (150 to 200ms, strong ease-out); pages are edge-cached HTML with no load choreography.

The site is dark only (`color-scheme: dark`). Both scopes (`.pub`, `.adm`) define the same tokens independently; chat and secrets markup is shared and uses only tokens both scopes define. The post body keeps its own reading typography (post.min.css) and is not restyled by the livery.

**Key Characteristics:**
- Card-navy bar, 5px green stripe (6px from 64rem), condensed uppercase tabs; the current tab fills green.
- Card-navy page band for every page title, actions and mini pit board at its right.
- Pink race-number roundels lead every list row (`fn`, P/L/U kinds, project positions, sender initials).
- Pit-navy slabs only where there is real data: dates, counts, totals, record facts, empty-state zeros.
- Green is the single action and selection colour; pink is the single code-voice and roundel colour.
- Three faces: Roboto Flex for reading, condensed Roboto Flex for headings/nav/buttons/numerals/labels, JetBrains Mono for code, keys, slugs, URLs and dates.

## Colors

A night navy ladder (ground, shell, pit) with two signal colours that never trade jobs.

### Primary
- **Pit-Lane Green** (`go`): the only action and selection colour. Primary buttons, the current nav tab, the current page in the pager, the chosen segment, the switch when on, focus rings, links on hover, the stripe under the top bar, the lead word of a two-tone heading. Hover lifts to **Mint Flash** (`go-hi`); text on green is **Green-Black Ink** (`go-ink`); a ledged green button sits on **Deep Green Ledge** (`go-ledge`).

### Secondary
- **Dracula Pink** (`mark`): roundels and the code voice only. Race-number roundel rings and numerals, the photo ring, the `</>` mark, the `#[` attribute and `Post::` type in the Rust voice (at 75 to 80% alpha), the owner's name in the intro, project date slabs, status-page keywords. Never a button, never a link state.

### Tertiary
- **Code Name Green** (`name`) and **Code Function Green** (`code-fn`), **Code String Yellow** (`code-str`), **Doc-Comment Blue** (`comment`, the `///` marks): the highlight.js Dracula colours, used only inside code-voice text (tag names, `read_more`, status-page code). The `.pub-code-*` classes share them so status-page code matches post code.
- **Signal Red** (`red`): errors, destructive outlines, invalid fields. **Danger Fill** (`red-fill`, hover `red-fill-hi`) behind white text for the confirmed destructive act and the failed badge.

### Neutral
- **Night Ground** (`ground`): the page ground; also field and roundel fills, so they read as cut-outs.
- **Card Navy** (`shell`): the top bar, page bands, pit-board frames, notices.
- **Pit Navy** (`pit`): slabs (dates, minis, record, facts, zero, next/previous, code blocks, newsletter and plate panels).
- **Row Hover** (`hover`) for list rows and unselected segments on hover; **Raised Navy** (`raise`) for the navy button and next/previous hover.
- **Hairline** (`line`): row rules and segment dividers. **Scrollbar Rule** (`rule`): scrollbar thumb and role pills. **Edge** (`edge`): 2px frames, 1.5px field and segment outlines, section rules (3:1 against the ground).
- **Ink** (`ink`), **Soft** (`soft`), **Muted** (`muted`): primary text, secondary text, labels and placeholders.

### Named Rules
**The Two Signals Rule.** Green means "act here / this is selected"; pink means "this is code voice or a race number". A pink button or a green roundel ring is wrong (the one exception: the success roundel in a form result turns green, the failure roundel red, because they report an outcome).

**The Real Numbers Rule.** A pit slab carries a real value: a date, a count, a total, a record fact. No decorative stat tiles and no invented metrics.

## Typography

**Display Font:** "Roboto Flex Cond" on the public site, "Roboto Flex Condensed" in the admin (with Roboto Flex, Arial Narrow fallback)
**Body Font:** Roboto Flex (with ui-sans-serif, system-ui)
**Label/Mono Font:** JetBrains Mono (with ui-monospace, SFMono-Regular, Menlo)

**Character:** Roboto Flex pinned to its width axis at 72%, heavy and uppercase, gives the livery its pit-board voice; the same family's normal width reads quietly underneath. JetBrains Mono marks anything literal: code, keys, slugs, URLs, dates, tags. All three are self-hosted latin subsets. The condensed face is two files of one design: the admin loads the full variable file, the public site a 26 KB instance (weight 700 to 800, optical size 14 to 60, ASCII plus typographic punctuation) that renders identically.

### Hierarchy
- **Display** (800, 2.75rem phone to 3.75rem from 64rem, line-height 0.92 to 0.88, uppercase): page titles in the band. Post titles step down (2.25rem to 3.25rem). A tag, key or slug as a title is set in mono at 500, as written, not uppercased.
- **Headline** (800, 1.5rem to 1.875rem, line-height 1, 0.02em, uppercase): section headings, often on a 2px edge rule.
- **Title** (700, 1.375rem to 1.5rem, line-height 1.15): post and entry titles in list rows. Sub-heads at 700 1.25rem with 0.06 to 0.08em tracking.
- **Numeral** (800, 2.25rem to 2.75rem in minis, 3.5rem in record and zero slabs, tabular figures): counts on pit slabs.
- **Body** (400, 1rem, line-height 1.5; reading copy 1.65 to 1.7 at a 42rem measure): all running text.
- **Label** (700 condensed, 0.8125rem to 1rem, 0.1 to 0.12em, uppercase, muted): slab captions, fact terms, next/previous direction, back links.
- **Button / Tab** (700 condensed, 1.0625rem; tabs up to 1.1875rem; 0.07em, uppercase).
- **Code** (400 mono, 0.75rem to 0.875rem): dates, chips, `///` summaries' marks, status-page code. Ligatures off in admin keys and editor fields.

### Named Rules
**The Mono Is Literal Rule.** Mono only for text a person would type or a machine emits: code, keys, slugs, URLs, dates, tags. Never for decoration or labels.

**The Green Lead Word Rule.** A section or page heading may set its first word in green (`Latest articles`, `Software Engineer`, `About Me`). One lead word per heading, the rest in ink.

## Layout

The public site runs one shared column (max 76rem, 1rem gutter, 2.5rem from 64rem) so the bar, band and body share one left edge. The admin work area runs full width with the same gutters (1rem, 2.5rem from 64rem). Breakpoints: 40rem (pager numbers, row actions, two-column facts), 48rem (hero photo beside text, date slab moves to the row's right edge), 64rem (desktop: bar 4.75rem tall, splits go side by side).

Recurring splits, all stacking on phones:
- **List + sticky aside** (public home, blog, tags; admin home): the list at `1fr`, a 22.5rem aside at 3.5rem gap, the aside sticky at 1.5rem from the top. On home the signup leads on phones; on blog and tags the list the reader came for leads.
- **Text + facts slab** (about): text capped at the 42rem measure beside a facts slab (`minmax(16rem, 1fr)`) at 3rem gap. Between 40 and 64rem the stacked slab runs the full column with its facts in two columns.
- **Form + record aside** (admin editors): the full-width form beside a 22.5rem pit-board record; between 40 and 64rem the record falls below and its facts go two-up.
- **Code + suggestions** (404, 429, 500): the code block beside a 20rem "try these" list from 64rem.
- **Single-purpose plates** (secret reveal, guest join): capped at 40rem, the band text's measure.

Rhythm: rows pad 1.125 to 1.25rem vertically; sections separate by 3.5rem; bands pad 1.5rem to 2.25rem; body pads 1.75rem top / 4rem bottom (2.5rem / 5rem desktop).

### Named Rules
**The No Empty Strip Rule.** Measure-limited text never sits alone in a full-width frame or above a full-width rule. Pair it with a slab or aside, or cap the frame at the text's measure.

## Elevation & Depth

Flat tonal layering: depth is the navy ladder (shell above ground, pit cut into both), not shadow. The one shadow is the **ledge**, a hard vertical step under pressable buttons that the button drops onto when pressed. Focus is a 3px green outline at 3px offset (ink-coloured on green fills, inset on tabs and segments).

### Shadow Vocabulary
- **Button ledge** (`box-shadow: 0 3px 0 var(--go-ledge)` on green, `0 3px 0 var(--ledge)` on navy and danger-solid): pressable primary actions. Pressed: `translateY(2px)` and `0 1px 0`.
- **Band action ledge** (`box-shadow: 0 4px 0 var(--ledge)`): the admin band's large icon actions. Pressed: `translateY(3px)` and `0 1px 0`.
- **Field focus ring** (`box-shadow: 0 0 0 3px rgb(5 223 114 / 0.3)`): fields on focus, with the border turning green.

### Named Rules
**The Ledge Is The Press Rule.** A ledge exists only under a button that presses into it. No offset shadows on cards, slabs, frames or text.

## Shapes

Three corner sizes and one circle. Frames, buttons, fields and segmented strips take 6px; slabs, chips and the code block take 3px, so a slab nested in a frame reads as an inset plate; pills and the switch track are fully round; roundels, social links and the profile photo are circles. Frames are 2px edge strokes; fields and segmented strips 1.5px; rows and chips 1px hairlines. A pit board is a 2px frame with 4 to 6px padding and gaps around 3px-radius slabs.

## Components

### Buttons
Condensed, uppercase, ledged: a button you press down.
- **Shape:** 6px corners, 2px border, 2.75rem minimum height (3.25 to 3.5rem large, 2.25rem small; small grows to 2.75rem on coarse pointers).
- **Primary (green):** go fill and border, go-ink text, green ledge. One per view region.
- **Outline (default):** transparent, 2px edge border, ink text; presses by `scale(0.97)` instead of dropping.
- **Navy (admin):** raised-navy fill with the dark ledge, for secondary acts on the deep ground.
- **Danger:** red outline and text; the confirmed act is danger-solid (red fill, ink text, ledge), placed at the far end of its row.
- **Hover / Focus:** hover only on fine pointers: green lightens to go-hi, outline gains a 6% white wash. Transitions 160ms colour, 110ms press, `cubic-bezier(0.23, 1, 0.32, 1)`. Disabled at 45 to 50% opacity.

### Chips
- **Tag chips:** mono 0.75rem in a 1px hairline, 3px corners, ground fill, written as `#[derive(name)]` with the attribute pink, name code-green, punctuation faint. Hover turns the border green.
- **Pills (admin):** fully round, 1.5px edge, condensed 0.8125rem uppercase. Published is green on pit; role is muted; failure is red.

### Cards / Containers
There are no generic cards. Containers are:
- **Page band:** card navy, title left, actions or mini pit board right, wrapping on phones.
- **Pit board:** a 2px edge frame (card navy in the admin, transparent on public) holding pit slabs with real counts: band minis (`8 POSTS`, `PAGE 2 OF 3`), the admin totals board, the record aside.
- **Facts / record slab:** pit fill, condensed muted terms over plain values, hairline rows; the record may lead with a 3.5rem numeral.
- **Zero slab:** an empty section as one pit slab: a 3.5rem `0`, a condensed caption with a short sans line under it, and the section's main action at the right.
- **Plate:** a pit panel in a 2px frame (1.25rem padding, 1.75rem desktop) for one task: newsletter, contact, secret reveal, guest join.

### Inputs / Fields
- **Style:** ground fill, 1.5px edge border, 6px corners, 2.75rem minimum, body type (mono for keys, URLs and the editor).
- **Focus:** border turns green with a 3px green ring; hover (fine pointer) lifts the border to muted.
- **Error / Disabled:** `:user-invalid` turns the border red; read-only fields take the hover navy.
- **Segmented control:** a radio group drawn as one framed strip of condensed uppercase options with hairline dividers; the checked option fills green like the active tab. Real radios stay underneath for keyboard and form values. On phones the strip fills the width. This replaces native radios and short selects.
- **Select fallback:** long choice lists keep a native select in the field look, with the native arrow replaced by a drawn muted chevron.
- **Switch:** a checkbox drawn as a 2.5rem round track on pit with a muted knob; on, the track fills green and the knob turns go-ink and slides 1.125rem; the label turns green.

### Navigation
- **Top bar:** card navy, 3.5rem tall (4.75rem desktop), wordmark `VINUKA.DEV` in 800 condensed caps, tabs full-height in 700 condensed caps; the current tab fills green with go-ink text; hover washes 7% white. The admin bar adds the account menu and scrolls its tabs horizontally on phones.
- **Pager:** a 6px frame of condensed page tabs split by hairlines; the current page fills green; phones show only previous / `Page n of m` / next.
- **Next / previous:** two pit slabs in one frame, a condensed muted direction label over the title; a lone link hugs its own side on desktop.
- **Back link (admin):** a condensed uppercase arrow link above the band title. It is navigation, not a label.

### Race-Number Roundel (signature)
A 2rem circle with a 2px pink ring on the ground, pink condensed 800 numeral or mono `fn`. It leads every list row: `fn` on post rows, P / L / U kinds in the admin change log and tables, position numbers on projects, initials in chat (dashed and quieter for guests). Form results swap it to green (ok) or red (failed).

### Rust Code Voice (signature)
Public lists and pages speak Rust: `fn` roundels and titles, `///` summaries with the slashes in comment colour, `#[derive(tag)]` chips, `Post::read_more()` links with an arrow that slides 4px on hover, dates as `#[2026-11-19]` on a pit slab, status pages as highlighted code with suggestions beside them.

## Do's and Don'ts

### Do:
- **Do** use green (`go`) for every action and selection and for nothing decorative except the bar stripe and a heading's lead word.
- **Do** lead list rows with a pink race-number roundel and rule them with 1px hairlines.
- **Do** put real counts and dates on pit slabs, and show an empty section as a zero slab with its main action.
- **Do** pair measure-limited text (42rem) with a facts slab or a 22.5rem aside, or cap single-purpose pages at a 40rem plate.
- **Do** draw choices as segmented controls and booleans as the green switch; keep the styled select only for long lists.
- **Do** keep motion to state changes at 150 to 200ms with `cubic-bezier(0.23, 1, 0.32, 1)`; ledged buttons press down 2 to 3px, outline buttons scale to 0.97.
- **Do** gate hover styles behind `(hover: hover) and (pointer: fine)`, and under reduced motion keep colour changes while dropping every transform.

### Don't:
- **Don't** stack rounded grey cards on navy; group with rules, frames of slabs, or splits.
- **Don't** use pink for buttons, links or selection, or green for roundel rings outside a form result.
- **Don't** add offset shadows to anything that does not press.
- **Don't** set labels, captions or decoration in mono; mono is for literal text.
- **Don't** invent stat tiles or decorative numbers; a slab without a real value does not ship.
- **Don't** put kicker or eyebrow labels above headings in either scope.
- **Don't** restyle the post body; it keeps post.min.css's reading typography, highlight.js and KaTeX styling.
- **Don't** animate page load; pages are edge-cached HTML.
