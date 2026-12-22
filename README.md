# Apple Studio Display on Pop!_OS 26.04 COSMIC

The Studio Display's picture, speakers, microphone, webcam and USB ports work
on **Pop!_OS 26.04 LTS (COSMIC)** without any setup. Three things don't, and
this repo adds them with one script:

| Missing on a fresh install | What this repo adds |
|---|---|
| No brightness control: the display has no buttons, and it doesn't use the standard monitor protocol (DDC/CI) | `studio-brightness`, a small command, plus a permission rule so it works without root |
| The keyboard's brightness keys ignore the display | The keys control the Studio Display and the laptop screen together |
| No quick access to monitor settings | **Monitor Controls**, a top-bar menu that appears only while the display is connected |

It also turns off the **phantom second monitor**: COSMIC lists the display's
two halves as two 27" screens, and windows can get lost on the one that isn't real.

**Status: verified working** (December 2026) with the **2026 Studio Display**
(USB ID `05ac:1118`) on a Dell XPS 14 DA14260 over Thunderbolt, kernel
`7.2.15-76070215-generic`, PipeWire 1.6.11, cosmic-comp from December 2026.

| | Status |
|---|---|
| 5120 x 2880 at 60 Hz | Works |
| Speakers, microphone, webcam (Chrome) | Work |
| Brightness: command, keys, menu | Works |
| USB-C ports on the display | A flash drive was detected at USB 3 speed |
| Laptop charging | Works |
| Unplug and replug, suspend, lid closed | Work |
| 2022 Studio Display (`05ac:1114`) | **Untested**; included because it uses the same brightness protocol |
| Studio Display XDR, Pro Display XDR | Not supported |
| Center Stage, True Tone, automatic brightness, firmware updates | Not available on Linux; firmware updates need a Mac |

---

## Quick start (fresh install)

1. Install Pop!_OS 26.04 COSMIC, **fully update it**, then reboot:

   ```bash
   sudo apt update && sudo apt full-upgrade -y
   ```

   ```bash
   sudo reboot
   ```

2. Connect the Studio Display **directly** to a Thunderbolt/USB-C port with a
   Thunderbolt cable. If you're asked to authorize a Thunderbolt device, approve it.

3. Get this repo and run the installer **as your normal user**. It asks for
   your sudo password when needed:

   ```bash
   sudo apt install -y git
   ```

   ```bash
   git clone https://github.com/eddownes/popos2604-studio-display.git
   ```

   ```bash
   cd popos2604-studio-display && ./install.sh
   ```

   It downloads and compiles the menu, which takes a few minutes and about
   1.4 GB of temporary space.

4. Check everything:

   ```bash
   ./tools/verify.sh --dim
   ```

   All lines should say `PASS`. The display dims for a second during the test.

5. Log out and back in. This makes the `studio-brightness` command available in
   the terminal and the icon appear in the top bar, if they aren't already.

6. In your browser or video app, choose the camera and microphone named
   **Studio Display**.

If the display wasn't connected in step 3, connect it later and run
`studio-display-applet --fix-phantom` once.

On a Dell XPS 14 or XPS 16, set up the laptop's own sound and webcam with
[popos2604-xps16-audio-camera](https://github.com/eddownes/popos2604-xps16-audio-camera).

## Using it

**Brightness keys** change the Studio Display by 5% per press, together with the
laptop screen. On a keyboard in **Mac mode**, use **F1 and F2**. (F5 and F6 are
the keyboard-backlight keys there.)

**Monitor Controls** in the top bar has:

- a brightness slider for each screen (the laptop's is hidden while its lid is closed);
- **Brightness keys control both**: turn it off to make the keys change only the Studio Display;
- resolution, refresh rate and scale for each screen. A change undoes itself
  after 20 seconds unless you click **Keep**. If the menu closes when the screen
  changes, click the icon again to find the button;
- a warning and an off button if the phantom second monitor comes back;
- a link to COSMIC's full display settings.

**In a terminal:**

```bash
studio-brightness get
studio-brightness set 50
studio-brightness up 10
studio-brightness down 10
```

## What the installer does

| Component | Changes |
|---|---|
| `brightness` | `~/.local/bin/studio-brightness`; `/etc/udev/rules.d/70-studio-display.rules` (sudo) |
| `keys` | `~/.local/bin/studio-brightness-key`; the two brightness entries in `~/.config/cosmic/com.system76.CosmicSettings.Shortcuts/v1/system_actions` |
| `applet` | Build tools from apt if missing (sudo): `cargo rustc gcc pkg-config libxkbcommon-dev libwayland-dev`; `~/.local/bin/studio-display-applet`; a menu entry in `~/.local/share/applications`; the top bar's applet list; turns off the phantom monitor |

Your other COSMIC shortcuts and applets are kept. Before the first change to an
existing settings file, a copy is saved next to it as `*.bak-studio-display`.

```text
./install.sh                     everything; safe to run again
./install.sh --only brightness   one component; repeat --only for more:
                                 brightness | keys | applet
./install.sh --no-panel          don't add the applet to the top bar
./install.sh --no-restart        don't restart an applet that is running
./install.sh --keep-build        keep the build files (faster rebuilds)
```

Once installed, nothing runs from this folder. You need it again only to
update, verify or uninstall.

## After COSMIC updates

The brightness command and keys don't depend on COSMIC's internals much. If the
**menu** stops working after an update, rebuild it:

```bash
git pull && ./install.sh --only applet
```

The applet is pinned to a tested version of COSMIC's toolkit. If a rebuild
doesn't help, see [docs/TROUBLESHOOTING.md](docs/TROUBLESHOOTING.md).

## Uninstall

```bash
./uninstall.sh
```

This removes everything above except the apt build tools.

## More

- [docs/HOW-IT-WORKS.md](docs/HOW-IT-WORKS.md): the brightness protocol, the phantom monitor, and how the applet is built
- [docs/TROUBLESHOOTING.md](docs/TROUBLESHOOTING.md): fixes by symptom

## Credits and license

MIT; see [LICENSE](LICENSE). The brightness protocol comes from
[asdbctl](https://github.com/juliuszint/asdbctl) by Julius Zint (MIT). The
applet is built with System76's [libcosmic](https://github.com/pop-os/libcosmic).
Not affiliated with Apple or System76.
