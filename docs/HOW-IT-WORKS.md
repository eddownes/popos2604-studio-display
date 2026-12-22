# How it works

## Brightness

The Studio Display ignores DDC/CI, the protocol tools like `ddcutil` use. It
takes brightness as a USB HID *feature report* on USB interface 7:

| Byte | Meaning |
|---|---|
| 0 | Report ID, always `1` |
| 1-4 | Brightness, little-endian, 400 to 60000 |
| 5-6 | Transition time; sent as 0 |

`files/studio-brightness` finds the matching `/dev/hidraw*` device in sysfs and
reads or writes that report with the kernel's `HIDIOCGFEATURE` and
`HIDIOCSFEATURE` calls. It is plain Python with no extra packages. 0% is the
display's dimmest level, not off.

By default only root can open the device. `files/70-studio-display.rules` gives
access to the user logged in at the screen (`TAG+="uaccess"`), and only for
interface 7. The display's other control interfaces stay root-only. The file
name must sort before `73-seat-late.rules`, which applies the tag.

## Brightness keys

COSMIC looks up what a hardware key does in its `system_actions` setting, and a
user's file overrides the system's entry by entry. The installer overrides just
`BrightnessUp` and `BrightnessDown` to run `studio-brightness-key`, which:

1. changes the Studio Display by 5%;
2. makes COSMIC's normal D-Bus call for the laptop screen, including the
   on-screen indicator, unless `~/.config/studio-display/keys` says `studio`.

If no Studio Display is connected, step 2 always runs, so the laptop's keys
never stop working.

COSMIC reloads the settings file the instant it changes and logs an error if it
catches the file half-written. `lib/cosmic_config.py` therefore writes a
temporary file and renames it into place.

## The phantom second monitor

To support older connections, the display presents itself as two tiles on two
DisplayPort outputs. One output (here `DP-1`) offers the full 5120x2880
picture, and the other (`DP-2`) only the 2560x2880 half. COSMIC doesn't combine
tiles, so it treats the second as another monitor. The full picture needs only
the first output, so the second is disabled:

```bash
studio-display-applet --fix-phantom
```

It turns off an Apple `StudioDisplay` output that has no 5120x2880 mode, and
only while another one that does is on. Then it moves the remaining screens
together. COSMIC saves this per combination of screens in
`~/.local/state/cosmic-comp/outputs.ron`. A different port or an extra monitor
is a new combination and may need it again. **Settings > Displays** still
lists the second entry, disabled. That's expected.

## The applet

`applet/` is a Rust program using libcosmic.

- **Hiding:** it checks sysfs every 2 seconds for the display's USB ID and draws
  an empty panel item when it's absent. It must stay in the panel's applet list
  to notice the display returning.
- **State:** screens come from `cosmic-randr list --kdl`, laptop brightness from
  COSMIC's settings daemon over D-Bus, and the display's from
  `studio-brightness`. They're read once a second, only while the menu is open.
- **Safe changes:** before applying a mode or scale, it writes the undo commands
  to `$XDG_RUNTIME_DIR/studio-display-pending` and starts a separate `--guard`
  process. If the file is still there after 20 seconds, the guard runs the
  undo. It works even if the panel restarts the applet. **Keep** deletes the file.

Useful when debugging:

```bash
studio-display-applet --status    # everything the menu knows
studio-display-applet --check     # short form used by tools/verify.sh
```

> **Warning:** `cosmic-randr mode --test` **really applied** the change on
> cosmic-comp from December 2026. Don't use it as a dry run.

## Tests

```bash
python3 tests/test_cosmic_config.py
```

```bash
cd applet && cargo test --release --locked
```

Neither changes your settings or screens.
