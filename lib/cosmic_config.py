#!/usr/bin/python3 -I
"""Small, careful edits to COSMIC's per-user settings files.

  cosmic_config.py keys-set COMMAND     brightness keys run "COMMAND up|down"
  cosmic_config.py keys-remove          back to COSMIC's default keys
  cosmic_config.py keys-check           exit 0 if the keys are ours
  cosmic_config.py panel-add APP_ID     add an applet to the top bar
  cosmic_config.py panel-remove APP_ID
  cosmic_config.py panel-check APP_ID   exit 0 if the applet is in the top bar

Other entries are left alone. A file is copied to NAME.bak-studio-display before
its first change, and replaced in one step because COSMIC reloads it instantly.
"""
import os, re, shutil, sys
from pathlib import Path

USER = Path(os.environ.get("XDG_CONFIG_HOME") or Path.home() / ".config") / "cosmic"
SYSTEM = Path(os.environ.get("COSMIC_SYSTEM_CONFIG") or "/usr/share/cosmic")
KEYS = "com.system76.CosmicSettings.Shortcuts/v1/system_actions"
PANEL = "com.system76.CosmicPanel.Panel/v1/plugins_wings"
STRING = r'"(?:\\.|[^"\\])*"'
KEY_ENTRY = re.compile(r'[ \t]*\b(BrightnessUp|BrightnessDown)\s*:\s*(' + STRING + r')[ \t]*,?[ \t]*\n?')
OURS = re.compile(r'studio-brightness-key|studio-display/brightness-key')


def write(path, text):
    path.parent.mkdir(parents=True, exist_ok=True)
    backup = path.with_name(path.name + ".bak-studio-display")
    if path.exists() and not backup.exists():
        shutil.copy2(path, backup)
    tmp = path.with_name("." + path.name + ".tmp")
    tmp.write_text(text)
    os.replace(tmp, path)


def keys_set(text, command):
    """Return the new text of system_actions."""
    if any(c in command for c in '"\\\n'):
        raise ValueError("unsupported character in the command path")
    text = KEY_ENTRY.sub("", text) if text.strip() else "{\n}\n"
    head, brace, rest = text.partition("{")
    if not brace:
        raise ValueError("unexpected format")
    new = f'\n    BrightnessDown: "{command} down",\n    BrightnessUp: "{command} up",'
    rest = rest.lstrip(" \t")
    return head + brace + new + (rest if rest.startswith("\n") else "\n    " + rest)


def keys_remove(text):
    return KEY_ENTRY.sub(lambda m: "" if OURS.search(m[2]) else m[0], text)


def panel_add(text, app):
    """Insert the applet in the right-hand group, after Input Sources if present."""
    if f'"{app}"' in text:
        return text
    anchor = re.search(r'"com\.system76\.CosmicAppletInputSources"\s*,[ \t]*(\n[ \t]*)?', text)
    if anchor:
        at, gap = anchor.end(), anchor[1] or " "
    else:
        group = re.search(r'\]\s*,\s*\[(\s*)', text)
        if not group:
            raise ValueError("unexpected format")
        at, gap = group.end(), group[1] or " "
    return text[:at] + f'"{app}",{gap}' + text[at:]


def panel_remove(text, app):
    return re.sub(r'"' + re.escape(app) + r'"\s*,?[ \t]*(\n[ \t]*(?="))?', "", text)


def main(args):
    try:
        action, arg = args[0], (args[1] if len(args) > 1 else None)
        if action not in ("keys-remove", "keys-check") and arg is None:
            raise IndexError
    except IndexError:
        sys.exit(__doc__)
    path = USER / (PANEL if action.startswith("panel") else KEYS)
    old = path.read_text() if path.exists() else ""
    if action == "keys-set":
        new = keys_set(old, arg)
    elif action == "keys-remove":
        new = keys_remove(old)
        if old and re.fullmatch(r"\s*\{\s*\}\s*", new):
            path.unlink()  # only ever held our keys
            return
    elif action == "keys-check":
        ours = [m for m in KEY_ENTRY.finditer(old) if OURS.search(m[2])]
        sys.exit(0 if len(ours) == 2 else 1)
    elif action == "panel-add":
        # A fresh account has no file of its own until the panel is customised.
        new = panel_add(old or (SYSTEM / PANEL).read_text(), arg)
    elif action == "panel-remove":
        new = panel_remove(old, arg)
    elif action == "panel-check":
        sys.exit(0 if f'"{arg}"' in old else 1)
    else:
        sys.exit(__doc__)
    if new != old:
        write(path, new)


if __name__ == "__main__":
    try:
        main(sys.argv[1:])
    except (OSError, ValueError) as e:
        sys.exit(f"cosmic_config.py: {e}")
