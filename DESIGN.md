# Design

Squiggle's look is called Ink. It draws on top of other people's apps, so it
stays quiet: neutral surfaces, one ink colour for the main action, and colour
only where it means something - the underline, the words a fix takes out
(red) and puts in (green). Nothing in it belongs to macOS - no vibrancy,
system accent or SF font - so the Linux surface draws the same thing.

The design system is `design/index.html`: every token and component, in both
appearances. Its values are `design/tokens.json`, which `cargo test` checks
against the shared theme and widget measures and the page itself.
`squiggle preview` draws every card and the dictionary from the
app's own code.

## Colour

| Token | Light | Dark | Used for |
|---|---|---|---|
| Surface | `#FFFFFF` | `#1C1C1F` | Cards and the dictionary |
| Text | `#18181B` | `#EDEDEF` | The sentence, button labels |
| Secondary | `#66666E` | `#A1A1AA` | Titles, hints |
| Line | black 13% | white 13% | Outline of a secondary button and the field |
| Fill | `#F0F0F2` | `#2B2B30` | A secondary button under the pointer |
| Ink | `#18181B` | `#EDEDEF` | The main button (`#303036` / `#FFFFFF` under the pointer) |
| Edge | black 12% | white 10% | The hairline around a card |
| Gone | `#CE2C31` | `#FF7B72` | A word a correction takes out, and the line through it |
| Gone, wording | `#2F5BD3` | `#9DB5FF` | A word clearer wording takes out |
| New | `#18794E` | `#3DD68C` | A word a fix puts in, bold |
| New fill | `#30A46C` 15% | `#30A46C` 22% | Behind it |
| Mistake | `#E5484D` | same | Red underline, the card's dot |
| Clarity | `#4A7BF7` | same | Blue underline and the card's dot |
| Accepted | `#30A46C` 34% | same | The glow on a word just accepted |

Cards and the dictionary follow the system's appearance. Underlines and the
glow are the same in both: the app underneath can be light or dark either
way. Each changed word has its colour in one place: an old word's letters and
line are the same red, a new word is green on green.

## Type

Atkinson Hyperlegible Next, bundled (SIL Open Font License). Its I, l and 1
never look alike, which matters when the fix is a capital I.

| Role | Size / weight |
|---|---|
| Card title | 13 / medium, secondary |
| The sentence | 15 / regular on a 24 line; new words semibold |
| Buttons | 13.5 / medium; the main one semibold |
| Dictionary title | 15 / semibold |

## Corners

8 for the card and the dictionary, 6 for buttons and the field, 3 for a new
word's fill and the glow on a word.

## The card

One layout for every suggestion: a dot in the underline's colour and a
title; the sentence with the change in place, struck in red for what goes
and bold green on a fill for what comes; then a row of buttons.

- 340 wide, 16 padding. A hairline edge and a two-layer shadow drawn by
  Squiggle, not the system.
- 10 between the title and the sentence, 16 above the buttons, 8 between
  buttons.
- Every button is 32 high, 12 at the sides. The main one is solid ink; the
  others are outlined and fill in under the pointer.
- The sentence is cut to six words either side of the change.
- A ⋯ at the title's end, 24 square, opens the card's menu: 240 wide, 4
  padding, items 32 high with an icon, in the card's surface and shadow.
- It fades in over 140ms, moving its last 3pt towards its word.

## The menu bar

The menu bar and tray use the monochrome squiggle. Linux supplies 16,
22, 32 and 44px icons so the panel can use its own size. The launcher
keeps its ink tile. Inside the widget the wave sits on a 36px ink
tile with no baked-in shadow.

A click opens the Everyday widget. A right-click opens the native menu
with Pause or Resume, Settings and Quit.

The 340 × 302 home view keeps Pause or Resume beside the checking
status. Below it sit AI suggestions, Excluded fields and Settings.
Show a setup link for AI until a key is configured. Omit the count
when no fields are excluded. Settings groups English spelling and
the personal dictionary together. French detection remains automatic.

Let the desktop tint the neutral glass. Use the same ink and foreground
colours for the enabled switch as for the primary button. On GTK, blur
only the rounded panel. Keep text legible when the compositor disables blur.

Align content and dividers 24px from the sides. Each navigation row
has a 38px target inset 12px from the sides. Leave 8px between targets.
Use a single translucent fill on hover, white on light glass and black
on dark glass. Reserve the outline for keyboard focus. Ease the highlight
in over 100ms and clear it immediately on exit. Keep the primary button
in ink so the label stays readable throughout the fade.
In the header, footer and field list, highlight only the 32px button.
The installed version stays separate from the update action.

The dictionary stays 394px tall to leave room for words. Show the site or
app above the field name in Excluded fields. Offer the bulk action only
for multiple fields.
