# VIctory overlay languages

VIctory's F1 settings menu, F2 performance advice, F3 statistics, start
notices and save/binding dialogs can use a language other than English.
This changes **only this project's overlay**. The title keeps the language
selected in the game.

## Selecting a language

Open **F1 > LANGUAGE** and choose:

- **AUTO** follows the Windows user locale.
- **ENGLISH** keeps the original UI.
- **简体中文** uses the built-in Simplified Chinese catalog.

The choice applies live and is stored in `victory-settings.txt`. The same
setting can be passed as `VICTORY_UI_LANGUAGE` (`auto`, `en`, `zh-CN`, or a
language tag installed below). If the variable is unset, existing
installations continue to start in English.

## Adding another language

Create a UTF-8 TOML file named after its BCP-47 language tag in either:

```text
%LOCALAPPDATA%\victory\ui-locales\<tag>.toml
VICTORY_HOME\ui-locales\<tag>.toml
```

Tags are canonicalized without conflating Chinese scripts. A user catalog
named `zh-TW.toml`, `zh-Hant-HK.toml` or `zh-Hant.toml` remains Traditional
Chinese and is never replaced by the built-in Simplified Chinese catalog.
`zh-CN` and `zh-Hans-*` use the built-in Simplified catalog when no more
specific user file exists. Tags are restricted to BCP-47-style ASCII
subtags, so a catalog setting cannot escape the locale directory.

For example `fr-FR.toml`:

```toml
name = "Français"

[messages]
"SETTINGS" = "PARAMÈTRES"
"LANGUAGE" = "LANGUE"
"AUTO" = "AUTOMATIQUE"
"LIVE" = "EN DIRECT"
"OFF" = "DÉSACTIVÉ"
"ON" = "ACTIVÉ"
```

The English source string is the key, so a partial catalog is valid:
messages that have not been translated yet fall back to English. Copy
`crates/victory-core/locales/zh-CN.toml` as a complete reference; replace
only the values in `[messages]`, not the keys.

Placeholders such as `{fps}`, `{ms}`, `{name}` and `{count}` must remain in
the translated value. Their order may change to fit the target language.

## Layout and fonts

The overlay measures Unicode display width rather than UTF-8 byte length.
CJK, Japanese kana and Hangul occupy two cells; accented Latin, Cyrillic
and other one-cell scripts are rendered through Windows' installed UI
fonts. Chinese uses SimSun, Japanese uses Yu Gothic UI and Korean uses
Malgun Gothic when present. Each glyph is drawn at twice the final cell
size and reduced back to the overlay grid, which preserves bottom strokes
at the small console-style line height.

Each menu line is limited to 60 display cells and each F3 line to 40 cells.
The F2 box is 68 cells wide; notice lines are 52. Long help text is wrapped
automatically, while dynamic values remain subject to their widget's width.

This first implementation targets left-to-right text and paints characters
individually. Arabic and Hebrew right-to-left shaping, and complex Indic or
combining-mark clusters, need a later shaping pass; a catalog for them will
currently display in logical order. Prefer precomposed characters where the
target language offers them.

## Safety and fallback

- Language files are data only. They cannot name a DLL, run a command or
  change the title's locale.
- Missing keys, an invalid TOML file or an unavailable tag leave the original
  English string in place.
- If the title cannot load, language catalogs are not involved in graphics or
  shader state and can be removed without touching the game or saves.

Translation of commercial game text is out of scope. Only strings supplied
by VIctory are translated, so no title assets need to be copied or
redistributed.
