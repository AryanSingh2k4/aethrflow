# Aethr Flow â€” design language

**Status: authoritative.** This replaces every earlier direction (dark panels,
glass, gradients, iris/coral accents, Instrument Serif). If a screen disagrees
with this document, the screen is wrong.

The visual reference lives at `docs/design-notes.html` â€” open it in a browser.
It is interactive: click the voice bar to watch the full cleaning sequence.

---

## 1. The stance

### What went wrong before

The first two drafts looked generated because they looked like every other
dictation tool's idea of a "serious" app: dark panels, tiny grey type, spec-sheet
layouts, UI mockups with nothing human in them. That look â€” cool palettes, dense
layouts, small sans type, geometric motifs, glossy mockups â€” is the thing to
avoid.

We go warm, grounded, purposefully editorial. Closer to a lifestyle magazine
than a dashboard.

### The idea

**You say it messy; Aethr Flow hands it back clean.** The whole interface is a
page being tidied by a careful hand. Paper, ink, a loose pencil line, and the
confidence to use large type.

### Principles

- Warm and human first, technical second.
- Big serif for anything that is *your words* or a title. Plain humanist sans for
  controls.
- Soft corners, generous space, wide margins. One idea per screen.
- A hand-drawn line is the only illustration: the wave while you speak, the
  scribble through a filler. Slightly imperfect on purpose.
- Colour is flat and a little retro, like stickers and old trail maps. Never a
  gradient.

---

## 2. Colour

Neutral, layered, low-chroma. Depth comes from four surfaces, not from shadows or
colour. One accent, used once per screen.

| Token | Dark | Light | Job |
|---|---|---|---|
| Chrome | `#14100c` | `#ebe6e1` | The window behind everything |
| Surface 1 | `#1a1511` | `#f6edde` | Top bar, rail |
| Surface 2 | `#211b15` | `#f8f5f3` | The content card |
| Surface 3 | `#2a231b` | `#eee9e4` | Rows, hover, inputs |
| Surface 4 | `#342b21` | `#e4ddd6` | Raised: keycaps, menus, toasts |
| Line | `rgba(255,255,255,.075)` | `rgba(20,20,24,.10)` | Hairlines |
| Text | `#f6edde` / `#a89d8b` / `#74747d` | `#141418` / `#61616b` | Primary / secondary / tertiary |
| Oxblood | `#bf5566` | `#7a2231` | The one accent: primary action, selection, live state |
| Amber | `#f5b451` | `#b5761c` | Keycap highlights only |

Rules:

- **Dark is the default.** This is an application, not a document. Light exists
  for people who want it.
- Four surfaces minimum on screen: chrome, rail, card, row. If two areas share a
  colour, separate them with a 1 px line, not a shadow.
- Shadows are for floating things only (toasts, the voice bar, menus).
- Warm neutrals only. Never blue-grey or green-grey; never a cool black.
- The voice bar keeps its own dark surface (`#101013`) in both themes.

## 3. Type

One family for the interface: **Hanken Grotesk**. One for the product's voice:
**EB Garamond**, used *only* for the dictated words in the voice bar and the
onboarding hero.

| Role | Face | Size / weight |
|---|---|---|
| Pane title | Hanken Grotesk | 30 px / 600, tracking -0.025em |
| Section title | Hanken Grotesk | 18 px / 600 |
| Body | Hanken Grotesk | 15 px / 400, 1.55 |
| Metadata | Hanken Grotesk | 13 px / 400, secondary |
| Large numbers | Hanken Grotesk | 30 px / 600, tabular |
| Voice-bar transcript | EB Garamond | 20 px / 400 |
| Onboarding hero | EB Garamond | 52–56 px / 400 |

Sentence case everywhere. Hierarchy comes from weight and colour, not from a
second typeface. Never set a list of UI text in the serif.

## 4. Space and shape

| Token | Value |
|---|---|
| Radii — rows, chips | 10 px |
| Radii — content card | 14 px |
| Radii — buttons, icons | 8 px |
| Radii — modals, menus | 18 px |
| Rail gutter | 10 px |
| Content padding | 40 px sides, 30 px top, 48 px bottom |
| Content measure | 1040 px |
| Between rows | 16 px with a 1 px rule |
| Between sections | 40 px |

Borders are 1 px and low contrast. Stickers are the only element allowed a 2 px
outline. Shadows belong to floating surfaces only.

## 5. Components

### Button

Ink-filled rounded rectangle, 10 px radius, paper-coloured text, 10â€“12 px
vertical padding, Hanken Grotesk 600 at 15 px.

- **One primary button per screen.** It is labelled with the result, not the
  mechanism: "Download model", not "Submit".
- Everything else is a plain text action or a row, not a second filled button.
- No pastel pills, no outlined-and-filled pairs, no icon-only circles for
  anything important.

### Switch

46 Ã— 28, fully rounded. Off: `--line`. On: oxblood. Knob is linen with a 22 ms
ease-out slide. No colour change on hover â€” hover is a cursor, nothing more.

### Sticker

The one playful device, used only for status.

- 2 px ink outline, 14 px radius, hard offset shadow `3px 3px 0 var(--ink)`.
- Tilt between âˆ’2.5Â° and +1.5Â°. Never two neighbours with the same tilt.
- Text: Hanken Grotesk 600, 15 px.
- Variants: **Listening** (tomato, ink text), **Cleaned** (oxblood, on-bar text),
  **Not typed** (apricot, ink text).
- They appear in the voice bar and in history. Nowhere else.

### Rows and lists

A row is a line of text with a 1 px top border and 22 px of vertical padding.
No card inside a card, no shadowed tiles, no zebra stripes. If a row needs an
action, the action sits at the end of the line, vertically centred.

### Navigation

200 px rail, 15 px items, 12 px radius on the active item, active state is a
`--line` fill with ink text at 600. The wordmark sits at the top of the rail in
EB Garamond, 23 px. No icons in the rail unless a label cannot carry the meaning
on its own.

### Settings pane

36 px top, 44 px horizontal, 40 px bottom, max 640 px of measure. Title in
EB Garamond 40 px. One sentence of plain explanation under it. Then rows.

### 5a. The shell

- **Top bar** — 54 px, full width, drag region. Left: collapse control, wordmark.
  Right: theme, then minimise / maximise / close. Nothing else competes here.
- **Rail** — 236 px, collapsible to 56 px (remembered across launches). One row
  per destination: 17 px icon, 14.5 px label, 36 px tall, 8 px radius. Active row
  is Surface 3 with the strongest text. Groups get an 11 px uppercase label.
- **Content** — a single card inset 10 px from the chrome, radius 14, 1 px line,
  scrolling internally. Content measure is 1040 px, left-aligned inside the card.
- No promotional cards, no "upgrade" block, no quit button in the rail. Quitting
  lives in the tray menu.
- The window has no OS title bar; the top bar is the title bar.
- **Home** is one column: EB Garamond greeting, a setup banner while a step remains, a large try-it card holding the pill, then the figures as one quiet line under a rule.
- **Setup card** at the bottom of the rail: three steps, a progress rule, and it disappears when complete.

---

## 6. The voice bar

The product in one surface. Dark ink pill, **340 Ã— 48**, bottom-centre, radius
26. It stays dark in both themes.

### States

| State | What you see |
|---|---|
| **Idle** | Hidden. A "Hold to dictate" button sits where it will appear. |
| **Listening** | Tomato dot, bars driven by the live microphone peak, the trigger key at 50% opacity. Hovering swaps the key for stop and close. |
| **Cleaning** | Your raw words in EB Garamond 20 px. Fillers get a loose tomato scribble drawn through them, then fold away (max-width â†’ 0). Words the engine rewrote ("three thirty" â†’ "3:30") glow apricot for a moment, then settle. |
| **Done** | A hand-drawn tick, the final line, gone after a second. |
| **Blocked** | "Not typed: this looks like a password field." No scribble, no colours â€” it is a refusal, not a performance. |

### The cleaning sequence

This is the only performance in the app; everything else holds still.

| Step | Duration |
|---|---|
| Listen (wave running) | until release |
| Scribble drawn through fillers | 300 ms |
| Fillers collapse | 350 ms |
| Changed words turn apricot | 300 ms, settle after 800 ms |
| Tick + final line | 500 ms |
| Fade out | 1800 ms |

Never show a spinner. Never show a progress percentage for a one-second
operation. If the engine takes longer, the words stay on screen and the tick is
just late.

---

## 7. Illustration

Three marks, all drawn by hand:

1. **The wave** â€” an SVG path, 2.4 px, tomato, `stroke-linecap: round`. Generated
   from the microphone level with two sine terms so it looks drawn, not sampled.
2. **The scribble** â€” a repeating `M0 4Q3.5-1 7 4T14 4` tile, tomato, 1.8 px.
   It is drawn left-to-right over 300 ms, then the word collapses.
3. **The tick** â€” `M3 9.5l4 4 8-9.5`, 2 px, on-bar colour.

Nothing else. No spot illustrations, no mascots, no 3D, no photography.

---

## 7a. The mark

The mark is **one hand-drawn stroke**. It starts as a scribble, loops once, and
settles into a straight line. That line runs into the wordmark and becomes the
baseline the name sits on â€” the mark shows what the product does to what you say.

### Lockups

- Mark + **Aethr Flow** in EB Garamond, letters converted to outlines (no font
  dependency at render time).
- **Ink** (`#231C14`) on chalk or linen. **Chalk** (`#EEE9E6`) on dark or on
  oxblood.

### Mark alone

Same stroke, ink or chalk, for the tray and for small spots.

### App icon

The stroke in chalk on an oxblood (`#6B1F2A`) rounded square, radius 112/512.

### Rules

- **Clear space** equal to the height of the loop, on all four sides.
- **Minimum lockup width** 96 px. Below that, use the mark alone.
- **No shadows, gradients or fills** on the stroke. Ever.
- Do not recolour the stroke. It is ink or chalk, nothing else.
- Do not bend, rotate or re-draw it. The imperfection is the point.

### Files

`src/assets/brand/` holds `aethr-flow-mark.svg`, `aethr-flow-lockup.svg` and
`aethr-flow-icon.svg`. The first two use `currentColor` and are inlined by
`src/components/brand/Logo.tsx` so they follow the theme; the icon is fixed
oxblood-and-chalk and is what `npx tauri icon` generates the tray and app icons
from.

The C2PA provenance block and the duplicated ink/chalk variants from the source
package were stripped on import; the originals remain in `~/Downloads/files.zip`.

---

## 8. Motion

- 220â€“400 ms, `ease-out`, **no bounce, no spring overshoot**.
- Nothing animates on page load. Screens appear. The bar is the only thing that
  moves.
- `prefers-reduced-motion` removes the wave drawing and the word collapse, and
  shortens every delay to â‰¤ 40 ms.

---

## 9. Writing

Plain, warm, specific. Written like a person who has used the thing.

| Instead of | Write |
|---|---|
| "AI-powered dictation" | "Turns what you say into text on this PC" |
| "Model not found" | "The model isn't on this PC yet. Download it once." |
| "Error 403" | "The download stopped at 61%. Resume it when you're back online." |
| "Enable feature" | "Clean up filler words" |
| "Success!" | *(nothing â€” the words appearing is the confirmation)* |

No exclamation marks. No emoji. Never "AI-powered". Never "seamless". Sentence
case. One idea per sentence.

---

## 10. Not doing

Warm-tinted greys · brown "ink" surfaces · glass · blur · glow · neon on black ·
gradients · purple-to-blue anything · one giant serif for UI text · identical
card grids · icon-only toolbars without tooltips · promotional cards in the rail ·
spinners for sub-second work

## 11. How this maps onto the code

| Concern | Where |
|---|---|
| Colour, type, space, radii, motion tokens | `src/styles/tokens.css` |
| Base typography and surfaces | `src/styles/global.css` |
| Buttons, switches, stickers, rows | `src/components/ui/` |
| Voice bar | `src/windows/overlay/` |
| Settings rail and panes | `src/windows/settings/` |
| Fonts | `@fontsource/eb-garamond`, `@fontsource/hanken-grotesk` |

### Status: implemented in 0.1.1

The reskin landed with the design system above. What changed from the previous
build:

1. `tokens.css` â€” the new palette; iris/coral/mint removed, gradients and glass
   removed.
2. Fonts â€” EB Garamond + Hanken Grotesk via `@fontsource`; settings text is 15 px
   minimum.
3. Light is the default (`Theme::Paper`); dark follows an explicit choice. A
   one-time `design-v2` marker resets installs that still carry the old dark
   preference, so the redesign is visible immediately.
4. The voice bar was rebuilt: 340â€“430 Ã— 52, tomato hand-drawn wave, scribble and
   collapse through fillers, apricot on rewritten words, tick, then gone.
5. Stickers, ink buttons, 46 Ã— 28 oxblood switches, row-based lists, no card
   grids.
6. Copy rewritten to Â§9.

Remaining deviations, recorded honestly:

- The **System** theme option maps to Light; there is no OS-listener yet.
- Settings panes use the rail without icons, but window controls keep theirs.
- `prefers-reduced-motion` shortens the bar sequence rather than removing every
  transition.

---

## 12. Credit

Direction informed by Wispr's published rebrand notes. Aethr Flow is
independent; the only thing it shares with them is the EB Garamond typeface.
Palette, layout, buttons and illustration are its own.
