---
name: NOMOJI
description: A quiet, exact workspace for notes, where agents' changes are marked.
colors:
  accent: "oklch(0.53 0.13 50)"
  accent-dark: "oklch(0.75 0.13 60)"
  accent-hover: "oklch(0.47 0.13 50)"
  accent-hover-dark: "oklch(0.8 0.12 60)"
  on-accent: "oklch(1 0 0)"
  on-accent-dark: "oklch(0.18 0 0)"
  selected: "oklch(0.94 0.035 60)"
  selected-dark: "oklch(0.29 0.045 55)"
  agent-mark: "oklch(0.52 0.16 250)"
  agent-mark-dark: "oklch(0.75 0.12 240)"
  agent: "oklch(0.95 0.035 240)"
  agent-dark: "oklch(0.27 0.04 240)"
  danger: "oklch(0.5 0.18 25)"
  danger-dark: "oklch(0.75 0.14 25)"
  added: "oklch(0.95 0.05 150)"
  added-dark: "oklch(0.28 0.05 150)"
  removed: "oklch(0.95 0.035 20)"
  removed-dark: "oklch(0.28 0.055 20)"
  bg: "oklch(1 0 0)"
  bg-dark: "oklch(0.18 0 0)"
  panel: "oklch(0.97 0 0)"
  panel-dark: "oklch(0.15 0 0)"
  hover: "oklch(0.93 0 0)"
  hover-dark: "oklch(0.23 0 0)"
  line: "oklch(0.89 0 0)"
  line-dark: "oklch(0.28 0 0)"
  ink: "oklch(0.22 0 0)"
  ink-dark: "oklch(0.92 0 0)"
  muted: "oklch(0.46 0 0)"
  muted-dark: "oklch(0.7 0 0)"
typography:
  headline:
    fontFamily: "system-ui, sans-serif"
    fontSize: "20px"
    fontWeight: 600
    lineHeight: 1.4
  title:
    fontFamily: "system-ui, sans-serif"
    fontSize: "16px"
    fontWeight: 650
    lineHeight: 1.4
  body:
    fontFamily: "system-ui, sans-serif"
    fontSize: "13px"
    fontWeight: 400
    lineHeight: 1.4
  note:
    fontFamily: "system-ui, sans-serif"
    fontSize: "15px"
    fontWeight: 400
    lineHeight: 1.6
  label:
    fontFamily: "system-ui, sans-serif"
    fontSize: "12px"
    fontWeight: 400
    lineHeight: 1.4
  mono:
    fontFamily: "ui-monospace, 'Cascadia Mono', Menlo, monospace"
    fontSize: "12.5px"
    fontWeight: 400
    lineHeight: 1.55
rounded:
  item: "4px"
  control: "5px"
  popup: "7px"
  dialog: "8px"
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
    textColor: "{colors.ink}"
  field:
    backgroundColor: "{colors.bg}"
    textColor: "{colors.ink}"
    rounded: "{rounded.control}"
    padding: "4px 8px"
  row:
    rounded: "{rounded.control}"
    height: "26px"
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

The interface is quiet and exact. It is compact, gray and flat, set in the system's own typeface, and it recedes until you need it. Color is kept for meaning: Sienna is what you can act on or have chosen, and Blue Pencil is where an agent has been. Nothing is there for decoration.

It should read as a good desktop app and not as a website. It must not drift toward AI-product gloss (purple gradients, sparkles, glows, agents as magic or as characters), playful productivity (emoji, illustrations, mascots, celebration), or a hacker terminal (monospace everywhere, neon on black).

**Key Characteristics:**

- Gray without a tint, with one accent and one marking color.
- Light and dark as equals: every color is a pair, and follows the system unless the user chooses.
- System typefaces, small and steady. The note is larger than the interface around it.
- Flat regions divided by tone and one-pixel lines.
- Almost no motion.

## Colors

Pure grays, with a warm color for the person and a cool one for the agent. Each token has a light and a dark value; the frontmatter lists the dark one with `-dark`. In CSS, they are one variable in `web/app/app.css`, written with `light-dark()`.

### Primary

- **Sienna** (`accent`): the main button, links and tags in notes, focus, the pane in use, drop targets, dividers while dragged, counts, and the border of an approval. Lighter in the dark theme, where the text on it is dark.
- **Sienna Wash** (`selected`): the background of what is chosen, such as a row, a tab in a panel, a pressed toggle or a search match. Text on it stays Ink.

### Secondary

- **Blue Pencil** (`agent-mark`): an agent's mark as a line or shape, such as the ring around a note in the graph.
- **Blue Pencil Wash** (`agent`): the background of text in a note that an agent changed and you haven't reviewed.

### Tertiary

- **Danger** (`danger`): deletion, errors, and the border of an error notice. As text or a line, never a fill.
- **Added** and **Removed** (`added`, `removed`): the background of lines in a diff, always beside a `+` or `−`.

Code in notes has four muted colors of its own (`--code-keyword`, `--code-string`, `--code-number`, `--code-name`), and callouts have a tone each. Neither is for the interface.

### Neutral

- **Page** (`bg`): the note, the selected tab, fields, menus and dialogs.
- **Panel** (`panel`): the sidebars, the tab bar and the status bar. A little darker than the page in both themes, so that the page comes forward.
- **Hover** (`hover`): what the pointer is over, and inline code.
- **Line** (`line`): every divider and border, and an icon button while pressed.
- **Ink** (`ink`): text.
- **Muted** (`muted`): secondary text, placeholders and icons at rest.

### Named Rules

**The Two Hands Rule.** Sienna is the person and Blue Pencil is the agent. Never use blue for a button, a link or a selection, or Sienna to mark what an agent did.

**The Never Color Alone Rule.** A color with a meaning comes with a word, a symbol or a shape: `+` and `−` in a diff, a ring in the graph, a line through a reverted turn.

**The Plain Gray Rule.** Neutrals have no chroma. Don't warm or cool them.

## Typography

**Body Font:** the system's (`system-ui`)
**Mono Font:** the system's (`ui-monospace`), for code, math source, frontmatter and diffs

**Character:** Whatever the computer uses. Rank comes from weight and from Ink against Muted, much more than from size.

### Hierarchy

- **Headline** (600, 20px): only where there is no vault yet.
- **Title** (650, 16px): the name of a view, such as Settings, Graph, a turn or an agent.
- **Body** (400, 13px, 1.4): the whole interface. Section headings are the same size at 600 or 650.
- **Note** (400, 15px, 1.6): the text of a note, in a column of up to 720px. The user sets both the size and the width. Headings in a note scale with it, from 1.65em down, at 650.
- **Label** (400, 12px): who and when under a turn, and the status bar. Muted.
- **Mono** (400, 12.5px, 1.55): diffs. In notes, 0.9em.

### Named Rules

**The Sentence Case Rule.** Headings, buttons and labels are in sentence case. No capitals, letter spacing or small labels above headings. NOMOJI, the name, is the exception.

**The Note Is Larger Rule.** No text in the interface outranks the note, apart from a view's title and the screen before a vault is open.

## Layout

Up to three columns: the sidebar, the panes, and the details panel. The sidebars are a quarter of the window, between 180px and 260px (280px for details), and each can be hidden. The panes can be split in rows and columns, and are divided by lines that drag. A status bar crosses the bottom when a plugin adds to it. The window can be as small as 480 × 320.

Every bar along the top is 38px high, so that one line runs across the window. Rows and icon buttons are 26px. Lists sit 6px from the panel's edge, and their rows pad 4px to 8px more.

A view in a pane has a header, padded 16px above and 24px on the left, then a line, then a body that scrolls, padded 24px at the sides and 48px below. Reading widths are capped: 480px for settings, 720px for an agent, 900px for a diff, 70ch for a memo. Space between things in a body is 12px to 24px; inside a group, 4px to 8px.

What has to fit a narrow pane wraps, or answers to the pane and not the window: a turn puts its memo beside its changes from 720px.

## Elevation & Depth

Flat by default. Regions are told apart by Page against Panel and by lines. Shadows belong mainly to what floats over the page. A soft shadow elsewhere is allowed where it makes something clearer, but nothing uses one yet.

### Shadow Vocabulary

- **Menu** (`box-shadow: 0 6px 20px oklch(0 0 0 / 0.16)`): menus and completions.
- **Dialog** (`box-shadow: 0 8px 30px oklch(0 0 0 / 0.18)`): the palette, the quick switcher and prompts, over a backdrop of `oklch(0 0 0 / 0.15)`.

An inset line of Sienna shows state, not depth: 1px under the pane in use, 2px around a drop target.

### Named Rules

**The Flat By Default Rule.** Separate with a tone or a line first. Use a shadow when something floats, and elsewhere only with a reason.

## Shapes

Gently rounded rectangles. The corner grows with how far a thing is from the page: 4px for an item in a menu, 5px for buttons, fields and rows, 7px for menus, callouts and embeds, 8px for dialogs. Regions of the window have square corners and meet at one-pixel lines. Only the graph has circles.

Icons are Lucide, outlined, at 16px. Those that show or close something inside a row are 12px or 14px.

## Components

Native and restrained: compact, outlined and familiar.

### Buttons

- **Shape:** gently rounded (5px), one-pixel border, padded 4px by 11px.
- **Standard:** Page with a Line border and Ink text. Hover fills it.
- **Main:** Sienna, darker on hover. One at most in a group, and last in it.
- **Icon:** 26px square, no border, Muted. Hover turns it Ink on a fill. Chosen, it is Ink on Sienna Wash.
- **Focus:** a 2px Sienna outline, 1px outside a bordered button and 2px inside anything else.
- **Disabled:** half opacity.
- The first screen's buttons are larger (7px by 14px).

### Inputs / Fields

- **Style:** Page with a Line border, 5px corners, padded 4px by 8px. Placeholders are Muted.
- **Focus:** the same Sienna outline.
- **Checkboxes and radios:** the system's own, in Sienna.
- **Labels:** above the field in a form; to the left, with the field at the right edge, in settings.

### Lists and rows

- A row is 26px, or taller with two lines, with 5px corners and no divider. Hover fills it, and Sienna Wash shows it is chosen.
- Text that doesn't fit ends in an ellipsis, except what a turn was for, which has two lines.
- An empty list says so in one Muted sentence, and what to do about it. No picture.

### Navigation

- **Sidebar:** a row of icon buttons. A count is a small Sienna pill on the corner of its icon.
- **Tabs for notes:** joined to the bar, divided by lines, up to 190px wide. The selected one is Page, so that it opens into the note. Its close button shows on hover, focus or selection.
- **Tabs in a panel:** words, Muted at rest, Ink on Sienna Wash when chosen.

### Menus and dialogs

- **Menus:** 4px of padding around items padded 5px by 10px. A deletion is Danger text.
- **Palette and quick switcher:** one field without a border, 15px, above a list, 12vh from the top.
- **Prompts:** up to 400px wide, one sentence, then buttons at the right.

### Turns, approvals and diffs

The marks on the manuscript, and what makes NOMOJI itself.

- **Turn:** what it was for, then who and when in a Muted label, and its state in Ink at the right. A reverted turn is struck through.
- **Approval:** a Sienna border, what the agent wants as a heading, the diff, then **Deny** and **Allow**. The only bordered box of its kind, because it waits for you.
- **Diff:** mono lines in a bordered box. A column for `+` and `−`, and washes of Added and Removed.
- **Changed text in a note:** Blue Pencil Wash behind it until you review it.

### Motion

A folder's chevron turns in 120ms, and the graph settles. Both respect reduced motion. Nothing else moves.

## Do's and Don'ts

### Do:

- **Do** use the variables in `web/app/app.css`, and give any new color a light and a dark value.
- **Do** use Sienna for what the person can do or has chosen, and Blue Pencil for what an agent did.
- **Do** use the shared `.button`, `.button.main` and `.icon-button` styles before writing new ones.
- **Do** keep one main button at most in a group.
- **Do** show focus with the 2px Sienna outline.
- **Do** meet WCAG 2.2 AA in both themes: 4.5:1 for text, and 3:1 for the edges of controls and for focus.

### Don't:

- **Don't** use purple gradients, sparkles or glows, or present agents as magic or as characters.
- **Don't** use emoji, illustrations, mascots or celebratory animation.
- **Don't** set the interface in monospace, or use neon on black.
- **Don't** rely on color alone to carry a meaning.
- **Don't** load fonts, icons or images from the web. They must ship with the app.
- **Don't** copy what falls short today:
  - The Line border of fields and buttons is about 1.3:1 on Page. Where the border is all that marks a field, 3:1 is needed.
  - Blue Pencil Wash is about 1.2:1 on Page, and the only visible sign in a note that an agent changed it, apart from a tooltip on hover.
  - Items in menus show focus only with the hover fill.
