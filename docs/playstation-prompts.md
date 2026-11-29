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
| left and right stick clicks | L3, R3 in a plain disc |
| View | the touchpad, a white silhouette with no disc |
| Menu | unchanged: its three lines are those of Options |
| sticks' directions, D-pad | unchanged |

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

- An icon keeps its back shape (the frame) and every shape but the letters.
  The letters' shapes are replaced, in their own fill colour.
- Cross, circle, square and triangle are drawn in code from lines and arcs,
  as outlines with room inside. They are sized against the button's disc,
  found from the letter's height (the letters take 46% of it). Each
  symbol's own width and stroke, as shares of the disc:

  | Symbol | Width | Stroke |
  |---|---|---|
  | circle | 68% | 10.5% |
  | triangle | 68% (60% tall) | 12% |
  | square | 58% | 10% |
  | cross | 55% | 12% (the bars, with flat ends) |

  The triangle is raised a twelfth of its height so that it looks centred.
- L1, R1, L2 and R2 are set in Segoe UI Bold (the host's font, as the key
  caps are) in the room of the title's own lettering. A trigger's two
  letters are two shapes, so each gets one character.
- A stick click reads L3 or R3 in the same font, 43% of its frame tall
  like the title's L and R of the sticks' directions, and the shapes
  between its frame and its letter (the click's arrows or ring) go.
- View's frame and letters go, and its back shape becomes the touchpad in
  the frame's colour: 1.2 frames wide at the top, one at the bottom, half
  a frame tall, the bottom edge bowing down a little.
- An icon that does not look as expected (a letter that is not one solid
  colour, a shape drawn elsewhere too) keeps its Xbox picture.

Not changed: Options keeps the title's ≡ disc rather than a PlayStation
pad's small pill with three lines; L1, R1, L2 and R2 keep the title's
shoulder and trigger shapes rather than square tags; the D-pad keeps its
picture rather than four separate arrows; and the controls page in
Settings keeps the title's picture of an Xbox pad.

The log says `prompts: PlayStation symbols drawn into the icon movie` once
the copy is made; the start prints `prompts        PlayStation symbols:
hook placed`.
