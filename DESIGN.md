---
name: NOMOJI
description: A quiet, exact workspace for notes, where agents' changes are marked.
colors:
  accent: "oklch(0.541 0.247 293)"
  accent-dark: "oklch(0.709 0.159 293.5)"
  accent-hover: "oklch(0.491 0.241 292.6)"
  accent-hover-dark: "oklch(0.811 0.101 293.6)"
  on-accent: "oklch(1 0 0)"
  on-accent-dark: "oklch(0.145 0 0)"
  selected: "oklch(0.943 0.028 294.6)"
  selected-dark: "oklch(0.29 0.07 292)"
  agent-mark: "oklch(0.52 0.1 220)"
  agent-mark-dark: "oklch(0.78 0.11 205)"
  agent: "oklch(0.94 0.045 205)"
  agent-dark: "oklch(0.31 0.045 215)"
  danger: "oklch(0.54 0.22 27.3)"
  danger-dark: "oklch(0.704 0.191 22.2)"
  added: "oklch(0.95 0.05 150)"
  added-dark: "oklch(0.28 0.05 150)"
  removed: "oklch(0.95 0.035 20)"
  removed-dark: "oklch(0.28 0.055 20)"
  bg: "oklch(1 0 0)"
  bg-dark: "oklch(0.145 0 0)"
  panel: "oklch(0.985 0 0)"
  panel-dark: "oklch(0.205 0 0)"
  hover: "oklch(0.955 0 0)"
  hover-dark: "oklch(0.269 0 0)"
  line: "oklch(0.922 0 0)"
  line-dark: "oklch(1 0 0 / 10%)"
  ink: "oklch(0.145 0 0)"
  ink-dark: "oklch(0.985 0 0)"
  muted: "oklch(0.52 0 0)"
  muted-dark: "oklch(0.708 0 0)"
  popover: "oklch(1 0 0)"
  popover-dark: "oklch(0.205 0 0)"
  strip: "oklch(0.985 0 0)"
  strip-dark: "oklch(0.205 0 0)"
  edge: "oklch(0.62 0 0)"
  edge-dark: "oklch(0.556 0 0)"
typography:
  headline:
    fontFamily: "'Open Sans Variable', system-ui, sans-serif"
    fontSize: "20px"
    fontWeight: 600
    lineHeight: 1.4
  title:
    fontFamily: "'Open Sans Variable', system-ui, sans-serif"
    fontSize: "16px"
    fontWeight: 650
    lineHeight: 1.4
  body:
    fontFamily: "'Open Sans Variable', system-ui, sans-serif"
    fontSize: "13px"
    fontWeight: 400
    lineHeight: 1.4
  note:
    fontFamily: "'Open Sans Variable', system-ui, sans-serif"
    fontSize: "15px"
    fontWeight: 400
    lineHeight: 1.6
  label:
    fontFamily: "'Open Sans Variable', system-ui, sans-serif"
    fontSize: "12px"
    fontWeight: 400
    lineHeight: 1.4
  mono:
    fontFamily: "ui-monospace, 'Cascadia Mono', Menlo, monospace"
    fontSize: "12.5px"
    fontWeight: 400
    lineHeight: 1.55
rounded:
  item: "6px"
  control: "8px"
  popup: "10px"
  dialog: "10px"
spacing:
  hair: "2px"
  xs: "4px"
  sm: "6px"
  md: "8px"
  lg: "12px"
  xl: "16px"
  page: "24px"
components:
  button:
    backgroundColor: "{colors.bg}"
    textColor: "{colors.ink}"
    rounded: "{rounded.control}"
    padding: "4px 11px"
  button-hover:
    backgroundColor: "{colors.hover}"
  button-main:
    backgroundColor: "{colors.accent}"
    textColor: "{colors.on-accent}"
    rounded: "{rounded.control}"
    padding: "4px 11px"
  button-main-hover:
    backgroundColor: "{colors.accent-hover}"
  icon-button:
    textColor: "{colors.muted}"
    rounded: "{rounded.control}"
    size: "26px"
  icon-button-hover:
    backgroundColor: "{colors.hover}"
    textColor: "{colors.ink}"
  icon-button-selected:
    backgroundColor: "{colors.selected}"
    textColor: "{colors.accent}"
  field:
    backgroundColor: "{colors.bg}"
    textColor: "{colors.ink}"
    rounded: "{rounded.control}"
    padding: "4px 8px"
  row:
    height: "30px"
  row-hover:
    backgroundColor: "{colors.hover}"
  row-selected:
    backgroundColor: "{colors.selected}"
  count:
    backgroundColor: "{colors.accent}"
    textColor: "{colors.on-accent}"
    rounded: "{rounded.popup}"
    padding: "0 3px"
---

# Design System: NOMOJI

## Overview

**Creative North Star: "The Marked Manuscript"**

The page is yours. Other hands may work on it, and where they do they leave marks you can see, read and strike out. Everything else on screen is there to hold the page still.

The layout follows MarkText: a strip of icons, a list beside it, and the note, with a path along the top of the window. The colors are plain grays from white to near-black, with one purple. It is quiet and exact, and recedes until you need it. Color is kept for meaning: Violet is what you can act on or have chosen, and Blue Pencil is where an agent has been.

It should read as a good desktop app and not as a website. It must not drift toward AI-product gloss (gradients, sparkles, glows, agents as magic or as characters), playful productivity (emoji, illustrations, mascots, celebration), or a hacker terminal (monospace everywhere, neon on black).

**Key Characteristics:**

- Gray without a tint, with one purple accent and one marking color.
- Light and dark as equals, and six more themes to choose from.
- One typeface, Open Sans. The note is larger than the interface around it.
- Flat regions divided by tone and one-pixel lines.
- Almost no motion.

## Colors

Pure grays, with a purple for the person and a blue-green for the agent. Each token has a light and a dark value; the frontmatter lists the dark one with `-dark`. In CSS, they are one variable in `web/app/app.css`, written with `light-dark()`.

### Primary

- **Violet** (`accent`): the main button, links and tags in notes, the names of the current note and section, focus, the top of the selected tab, drop targets, counts, and the border of an approval. Lighter in the dark theme, where the text on it is dark.
- **Violet Wash** (`selected`): the background of what is chosen, such as a row, an icon, a pressed toggle or a search match.

### Secondary

- **Blue Pencil** (`agent-mark`): an agent's mark as a line or shape, such as the ring around a note in the graph.
- **Blue Pencil Wash** (`agent`): the background of text in a note that an agent changed and you haven't reviewed.

### Tertiary

- **Danger** (`danger`): deletion, errors, and what isn't saved. As text, a line or a dot, never a fill.
- **Added** and **Removed** (`added`, `removed`): the background of lines in a diff, always beside a `+` or `−`.

Code in notes has four muted colors of its own (`--code-keyword`, `--code-string`, `--code-number`, `--code-name`), and callouts have a tone each. Neither is for the interface.

### Neutral

- **Page** (`bg`): the note, the selected tab, fields and buttons.
- **Raised** (`popover`): menus, dialogs, completions and the format bar. The same as Page in light, and lighter than it in dark.
- **Panel** (`panel`): the sidebars, the tab bar, the status bar and code blocks.
- **Strip** (`strip`): the strip of icons and the title bar. The same as Panel here, and apart from it in other themes.
- **Hover** (`hover`): what the pointer is over, and inline code.
- **Line** (`line`): what divides regions.
- **Edge** (`edge`): the border of a field or a button, at 3:1 or more.
- **Ink** (`ink`): text.
- **Muted** (`muted`): secondary text, placeholders and icons at rest.

### Themes

Cadmium Light, Graphite, Ulysses, Cadmium Dark, Material Dark and One Dark are after MarkText's, in `web/app/features/settings/themes.css`. Each replaces the neutrals and the accent under `[data-theme]`. A new one needs all of the same variables, a line in `themes.ts`, and a name in the Rust `Theme`.

### Named Rules

**The Two Hands Rule.** The accent is the person and Blue Pencil is the agent. Never use Blue Pencil for a button, a link or a selection, or the accent to mark what an agent did.

**The Never Color Alone Rule.** A color with a meaning comes with a word, a symbol or a shape: `+` and `−` in a diff, a ring in the graph, a fill behind what is chosen.

**The Plain Gray Rule.** In the main pair of themes, neutrals have no chroma. Don't warm or cool them.

## Typography

**Body Font:** Open Sans, which ships with the app, then the system's
**Mono Font:** the system's (`ui-monospace`), for code, math source, frontmatter, source mode and diffs

**Character:** Open and plain. Rank comes from weight and from Ink against Muted; only headings in notes get much larger.

### Hierarchy

- **Headline** (600, 20px): only where there is no vault yet.
- **Title** (650, 16px): the name of a view, such as Settings, Graph, a turn or an agent.
- **Body** (400, 13px, 1.4): the interface. Lists in the sidebar and sections of the settings are 14px.
- **Note** (400, 15px, 1.6): the text of a note, in a column of up to 720px. The user sets both the size and the width. Headings in a note scale with it, from 2em down, at 650.
- **Label** (400, 12px): who and when under a turn, the word count and the status bar. Muted.
- **Mono** (400, 12.5px, 1.55): diffs. In notes, 0.9em.

### Named Rules

**The Sentence Case Rule.** Headings, buttons and labels are in sentence case. No capitals, letter spacing or small labels above headings. NOMOJI, the name, is the exception.

**The Note Is Larger Rule.** No text in the interface outranks the note, apart from a view's title and the screen before a vault is open.

## Layout

A title bar, 30px high, crosses the top: the path to the note in the middle, and its word count at the right. On a Mac it takes the place of the window's own.

Below it, from the left: a strip of icons, 45px wide, with Settings at its bottom; the list that an icon shows, 235px wide until it is dragged, from 160px to 480px; the panes; and the details, about a quarter of the window up to 280px. The list and the details can each be hidden. The panes can be split in rows and columns, and are divided by lines that drag. A status bar crosses the bottom when a plugin adds to it. The window can be as small as 480 × 320.

Bars over the panes are 38px high. Rows are 30px and reach both edges of their list, with 15px at each end and 14px more for each folder. Icon buttons are 26px, or 32px in the strip.

A view in a pane has a header, padded 16px above and 24px on the left, then a line, then a body that scrolls. Reading widths are capped: 480px for settings, 720px for an agent, 900px for a diff, 70ch for a memo. Space between things in a body is 12px to 24px; inside a group, 4px to 8px.

What has to fit a narrow pane wraps, or answers to the pane and not the window: a turn puts its memo beside its changes from 720px, and the sections of the settings are only icons below 420px.

## Elevation & Depth

Flat by default. Regions are told apart by Page against Panel and by lines. Shadows belong to what floats over the page.

### Shadow Vocabulary

- **Menu** (`box-shadow: 0 6px 20px oklch(0 0 0 / 0.16)`): menus, completions and the format bar.
- **Dialog** (`box-shadow: 0 8px 30px oklch(0 0 0 / 0.18)`): the palette, the quick switcher and prompts, over a backdrop of `oklch(0 0 0 / 0.15)`.

An inset line of the accent shows state, not depth: 2px along the top of the selected tab, 1px under the pane in use, 2px around a drop target.

### Named Rules

**The Flat By Default Rule.** Separate with a tone or a line first. Use a shadow when something floats, and elsewhere only with a reason.

## Shapes

Rounded rectangles: 6px for an item in a menu, 8px for buttons and fields, 10px for menus, dialogs, callouts, code blocks and embeds. Rows, and the regions of the window, have square corners and meet at one-pixel lines. Only the graph, and the dot of a note that isn't saved, are round.

Icons are Lucide, outlined, at 16px, or 18px in the strip. Those inside a row are 12px to 15px. The app's icon is a page with a heading and two lines, in Violet on white.

## Components

Native and restrained: compact, outlined and familiar.

### Buttons

- **Shape:** rounded (8px), one-pixel Edge, padded 4px by 11px.
- **Standard:** Page with Ink text. Hover fills it.
- **Main:** Violet, darker on hover. One at most in a group, and last in it.
- **Icon:** 26px square, no border, Muted. Hover turns it Ink on a fill. Chosen, it is on Violet Wash.
- **Focus:** a 2px Violet outline, 1px outside a bordered button and 2px inside anything else.
- **Disabled:** half opacity.
- The first screen's buttons are larger (7px by 14px).

### Inputs / Fields

- **Style:** Page with an Edge border, 8px corners, padded 4px by 8px. Placeholders are Muted.
- **Focus:** the same Violet outline.
- **Checkboxes and radios:** the system's own, in Violet.
- **Labels:** above the field in a form; to the left, with the field at the right edge, in settings.

### Lists and rows

- A row is 30px, or taller with two lines, with no divider. Hover fills it. The chosen one is on Violet Wash, with its name and icon in Violet.
- Files and folders have an icon before their name. Notes that are open are listed above them.
- Text that doesn't fit ends in an ellipsis, except what a turn was for, which has two lines.
- An empty list says so in one Muted sentence, and what to do about it. No picture.

### Navigation

- **Strip:** one icon for each list, then the graph and what plugins add, then Settings at the bottom. Choosing the one that shows hides its list. A count is a small Violet pill on the corner of its icon.
- **Tabs for notes:** joined to the bar, divided by lines, up to 190px wide. The selected one is Page with Violet along its top. Its close button shows on hover, focus or selection.
- **Tabs in a panel:** words, Muted at rest, Ink on Violet Wash when chosen.
- **Settings:** sections down the left, each with an icon. Themes are small pictures of themselves.

### Writing

- **Format bar:** over selected text, seven icons. Those that apply already are on Violet Wash.
- **Insert:** `/` or `@` on an empty line lists what can go there, each with its Markdown. An empty line says so in Muted.
- **Focus mode:** all but the current paragraph at 35%.
- **Typewriter mode:** the current line stays in the middle.
- **Source mode:** the Markdown as written, in mono.

### Menus and dialogs

- **Menus:** 4px of padding around items padded 5px by 10px. A deletion is Danger text.
- **Palette and quick switcher:** one field without a border, 15px, above a list, 12vh from the top.
- **Prompts:** up to 400px wide, one sentence, then buttons at the right.

### Turns, approvals and diffs

The marks on the manuscript, and what makes NOMOJI itself.

- **Turn:** what it was for, then who and when in a Muted label, and its state in Ink at the right. A reverted turn is struck through.
- **Approval:** a Violet border, what the agent wants as a heading, the diff, then **Deny** and **Allow**. The only bordered box of its kind, because it waits for you.
- **Diff:** mono lines in a bordered box. A column for `+` and `−`, and washes of Added and Removed.
- **Changed text in a note:** Blue Pencil Wash behind it until you review it.

### Motion

A folder's chevron turns in 120ms, and the graph settles. Both respect reduced motion. Nothing else moves.

## Do's and Don'ts

### Do:

- **Do** use the variables in `web/app/app.css`, so that every theme works.
- **Do** use the accent for what the person can do or has chosen, and Blue Pencil for what an agent did.
- **Do** use the shared `.button`, `.button.main` and `.icon-button` styles before writing new ones.
- **Do** keep one main button at most in a group.
- **Do** show focus with the 2px outline in the accent.
- **Do** meet WCAG 2.2 AA in every theme: 4.5:1 for text, and 3:1 for the edges of controls and for focus. What focus mode fades is the exception, since the user asks for it.

### Don't:

- **Don't** use gradients, sparkles or glows, or present agents as magic or as characters.
- **Don't** use emoji, illustrations, mascots or celebratory animation.
- **Don't** set the interface in monospace, or use neon on black.
- **Don't** rely on color alone to carry a meaning.
- **Don't** load fonts, icons or images from the web. They must ship with the app.
- **Don't** copy what falls short today:
  - Blue Pencil Wash is about 1.2:1 on Page, and the only visible sign in a note that an agent changed it, apart from a tooltip on hover.
  - Items in menus show focus only with the hover fill.
