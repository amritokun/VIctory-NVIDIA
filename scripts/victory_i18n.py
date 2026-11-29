"""Read the shared launcher message catalog without external dependencies."""

import json
import locale
import os
from pathlib import Path
import re
import sys
from functools import lru_cache


def _settings_language():
    path = os.environ.get("VICTORY_MENU_FILE")
    if not path:
        home = os.environ.get("VICTORY_HOME")
        if not home:
            local = os.environ.get("LOCALAPPDATA")
            if not local:
                return None
            home = Path(local) / "victory"
        path = Path(home) / "victory-settings.txt"
    try:
        lines = Path(path).read_text(encoding="utf-8-sig").splitlines()
    except (OSError, UnicodeError):
        return None
    for line in reversed(lines):
        key, _, value = line.partition("=")
        if key.strip() == "VICTORY_MENU_LANGUAGE":
            return value.strip()
    return None


def _system_languages():
    if sys.platform == "win32":
        import ctypes
        from ctypes import wintypes

        get_languages = ctypes.windll.kernel32.GetUserPreferredUILanguages
        count = wintypes.ULONG()
        length = wintypes.ULONG()
        mui_language_name = 8
        if get_languages(mui_language_name, ctypes.byref(count), None, ctypes.byref(length)) and length.value:
            buffer = ctypes.create_unicode_buffer(length.value)
            if get_languages(mui_language_name, ctypes.byref(count), buffer, ctypes.byref(length)):
                return buffer[:].split("\0")[:count.value]
    for key in ("LC_ALL", "LC_MESSAGES", "LANGUAGE", "LANG"):
        if os.environ.get(key):
            return os.environ[key].split(":")
    return [locale.getlocale()[0] or "en"]


@lru_cache(maxsize=1)
def _catalog():
    all_messages = json.loads(Path(__file__).with_name("i18n").joinpath("messages.json").read_text(encoding="utf-8"))
    preference = os.environ.get("VICTORY_MENU_LANGUAGE", "").strip() or _settings_language() or "auto"
    candidates = _system_languages() if preference.lower() == "auto" else [preference]
    lookup = {key.lower(): value for key, value in all_messages.items()}
    for candidate in candidates:
        tag = re.split(r"[.@]", candidate.strip())[0].replace("_", "-").lower()
        simplified = tag in {"zh-sg", "zh-hans"} or tag.startswith("zh-hans-")
        while tag:
            if tag in lookup:
                return lookup[tag], all_messages["en"]
            tag = tag.rpartition("-")[0]
        if simplified:
            return all_messages["zh-CN"], all_messages["en"]
    return all_messages["en"], all_messages["en"]


def message(key, **values):
    translated, english = _catalog()
    template = translated.get(key) or english.get(key) or f"[{key}]"
    return re.sub(r"\{([\w-]+)\}", lambda match: str(values[match[1]]), template)


if __name__ == "__main__":
    key, *variables = sys.argv[1:]
    print(message(key, **dict(pair.split("=", 1) for pair in variables)))
