# PlayStation button prompts

The Xbox build of the title has Xbox button pictures only. With
`VICTORY_PROMPTS=playstation` its prompts show a PlayStation pad's symbols
instead, inside the title's own button frames and in the colour of the
title's own letters.

| Xbox | Shown as |
|---|---|
| A, B, X, Y | cross, circle, square, triangle |
| LB, RB | L1, R1 |
| LT, RT | L2, R2 |
| View | the touchpad |
| Menu | unchanged: its three lines are those of Options |
| sticks, D-pad | unchanged |

## Turning it on

The switch is read once, at start.

- `victory play --set VICTORY_PROMPTS=playstation`, or
- `setx VICTORY_PROMPTS playstation` in a command prompt, then a new window:
  `victory play` keeps `VICTORY_PROMPTS` when it clears the other switches.

`VICTORY_PROMPTS` takes:

| Value | Prompts |
|---|---|
| not set, `keys` | keyboard key caps (the default) |
| `playstation` | PlayStation symbols |
| anything else (`gamepad`) | the title's Xbox pictures |

It only changes the pictures. Which pad is read is `VICTORY_CONTROLS`
(F1: CONTROLS); a DualSense works with any prompts.

## How it works

It is the key caps' mechanism (`crates/victory-game/src/prompts`), with
other shapes drawn. When the title's streaming store hands over its icon
movie (a Scaleform movie of vector shapes), the hook keeps a redrawn copy in
memory and answers the title's later requests for that movie with it.
VIctory reads and writes no file for it, the title's files stay as they
are, and no image ships with VIctory:

- Each icon keeps its back shape (the frame) and every shape but the
  letters. The letters' shapes are replaced, in their own fill colour.
- Cross, circle, square, triangle and the touchpad are drawn in code from
  lines and arcs, as thin outlines with room inside, like a PlayStation
  pad's own symbols. They are sized against the button's disc, found from
  the letter's height (the letters take 46% of it): the circle 54% across,
  the triangle 56% wide, the square 46%, the cross 48%, each with a stroke
  of 7% of the disc. The triangle is raised a twelfth of its height so
  that it looks centred. The touchpad is a wide, shallow rounded rectangle
  (60% by 30% of the disc) outlined with the same stroke.
- L1, R1, L2 and R2 are set in Segoe UI Bold (the host's font, as the key
  caps are) in the room of the title's own lettering. A trigger's two
  letters are two shapes, so each gets one character.
- An icon that does not look as expected (a letter that is not one solid
  colour, a shape drawn elsewhere too) keeps its Xbox picture.

The log says `prompts: PlayStation symbols drawn into the icon movie` once
the copy is made; the start prints `prompts        PlayStation symbols:
hook placed`.
