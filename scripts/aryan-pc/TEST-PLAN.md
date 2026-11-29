# What to test (Claude, 2026-11-29)

Your game folder and your `victory.exe` there are untouched. Every test below starts the game through
`ab-test.ps1`, which backs up your F1 settings and puts them back when the game closes.

Open PowerShell in `C:\Users\Aryan\victory-dev\claude` and run one line per test. Play the **same spot**
for about a minute each time (for example: drive the same road in Key Lento), then close the game.
After the tests run `.\ab-report.ps1 -Last 6` and send me the table (or just tell me "done" and I read it).

The first start with Claude's build (`-Dev`) makes every shader again first (a long wait, once).

## 1. Frame rate (release exe, settings only)

| Test | Command | What it changes |
|---|---|---|
| D | `.\ab-test.ps1 -Variant D` | Series X, DLSS Quality, frame generation OFF (reference) |
| A | `.\ab-test.ps1 -Variant A` | same with DLSS frame generation 2x |
| B | `.\ab-test.ps1 -Variant B` | A + write-combined buffers read by the card directly (`VICTORY_WC_BAR=1`) |
| E | `.\ab-test.ps1 -Variant E` | A + skip earlier the ~7,700 per-frame copies the log already knows have nothing new |
| C | `.\ab-test.ps1 -Variant C` | B + 1 GB of game memory read by the card directly (`VICTORY_WINDOWS_BAR_MB=1024`) |

For B and C, also watch one cutscene: if anything turns black or flickers, tell me.

## 2. Lighting look (no ray tracing)

| Test | Command | What it changes |
|---|---|---|
| L1 | `.\ab-test.ps1 -Variant A -Look L1` | the stand-in light no longer feeds back into itself: less washed out |
| L2 | `.\ab-test.ps1 -Variant A -Look L2` | L1 + less fill light, deeper corners, less haze, no acid-green spikes |

Tell me which looks closest to the console: none, L1 or L2.

## 3. Keyboard and mouse, GTA V layout (Claude's build)

`.\ab-test.ps1 -Variant A -Dev`

On foot: WASD, mouse aim/fire, Shift sprint, Space jump, F get in/out, R reload, Q cover, Tab weapon wheel,
Ctrl crouch, C look behind, V camera, E interact, Z map, Esc/P pause.
Driving (switches by itself when you sit in the driver's seat): W gas, S brake/reverse, A/D steer,
Space handbrake, E horn, F get out.

## 4. Why some objects are black (Claude's diagnostics build, slower)

`.\ab-test.ps1 -Variant A -Diag` and go where you saw black objects. The log then says why draws are dropped.
