# Troubleshooting

Start with `./tools/verify.sh`; each failed line names its fix.

## The keys don't change the display's brightness

1. Run `studio-brightness set 50`.
   - **"no permission"**: run `./install.sh --only brightness`, then unplug and
     replug the display.
   - **"no Studio Display connected"**: check `lsusb | grep 05ac`. You should see
     `05ac:1118` (2026) or `05ac:1114` (2022). If not, use a Thunderbolt cable
     plugged directly into the laptop. A video-only cable or adapter can't carry
     brightness, sound or the webcam.
2. If the command works but the keys don't, run `./install.sh --only keys`.
3. **External keyboard in Mac mode:** use F1/F2, not F5/F6. Linux treats those as
   keyboard-backlight keys.

## Only one screen responds to the keys

Open Monitor Controls and check **Brightness keys control both**.

## The top-bar icon is missing

It shows only while a Studio Display is connected. If one is:

1. Log out and back in.
2. Check that **Monitor Controls** is in **Settings > Desktop > Panel > Applets**.
3. Look for errors: `journalctl --user -b | grep -i studio-display-applet`

## The mouse or windows vanish past the edge of the screen

The phantom second monitor is on:

```bash
studio-display-applet --fix-phantom
```

## Settings lists two 27" displays

Expected. Leave the disabled one off. See
[HOW-IT-WORKS.md](HOW-IT-WORKS.md#the-phantom-second-monitor).

## Sound comes from the laptop

Pick **Studio Display** in the top bar's sound menu, or list the outputs with
`wpctl status` and run `wpctl set-default NUMBER`.

## The picture isn't 5120 x 2880

Connect directly with a Thunderbolt cable, without a dock or hub. Then choose the
resolution in Monitor Controls. `boltctl list` should show the display as
`authorized` at 40 Gb/s.

## The laptop sleeps when the display is unplugged with the lid closed

That's Pop!_OS's default: a closed lid without an external display means suspend.

## The applet doesn't build

- **After a Pop!_OS update:** the versions it needs are locked in
  `applet/Cargo.lock`, so check first that you have internet access and about
  2 GB free.
- **Toolkit too old for the installed COSMIC:** in `applet/Cargo.toml`, change
  the `rev` of `libcosmic` to a newer commit, then run `cargo update` in
  `applet/` and `./install.sh --only applet`. The code may need small changes.

The brightness command and keys work without the applet:
`./install.sh --only brightness --only keys`.

## A COSMIC setting looks wrong after installing

The original is next to the file as `*.bak-studio-display`. Copy it back over the
file to restore it.
