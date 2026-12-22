//! Everything that touches the system: monitors, brightness, saved options.
//! All functions block, so the UI calls them on a worker thread.
use cosmic_randr_shell::List;
use std::os::unix::process::CommandExt;
use std::path::PathBuf;
use std::process::{Command, Stdio};
use std::time::{Duration, SystemTime, UNIX_EPOCH};

pub const CONFIRM_SECS: u64 = 20;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Mode {
    pub w: u32,
    pub h: u32,
    /// Refresh rate in mHz.
    pub rate: u32,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Screen {
    pub name: String,
    pub label: String,
    pub laptop: bool,
    pub modes: Vec<Mode>,
    pub current: Mode,
    pub scale: f64,
    pub pos: (i32, i32),
    pub transform: String,
}

#[derive(Clone, Debug, Default)]
pub struct Snapshot {
    pub screens: Vec<Screen>,
    /// The Studio Display's second half, when COSMIC treats it as a monitor.
    pub phantom: Option<Screen>,
    pub laptop: Option<u32>,
    pub studio: Option<u32>,
    pub keys_both: bool,
    /// Seconds left to confirm a change.
    pub pending: Option<u64>,
}

fn home() -> PathBuf {
    PathBuf::from(std::env::var_os("HOME").unwrap_or_default())
}
fn keys_file() -> PathBuf {
    home().join(".config/studio-display/keys")
}
fn pending_file() -> PathBuf {
    PathBuf::from(std::env::var_os("XDG_RUNTIME_DIR").unwrap_or_else(|| "/tmp".into()))
        .join("studio-display-pending")
}
fn now_ms() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(0, |d| d.as_millis() as u64)
}

/// The panel hands applets a private Wayland socket; children must not use it.
fn command(program: impl AsRef<std::ffi::OsStr>) -> Command {
    let mut c = Command::new(program);
    c.env_remove("WAYLAND_SOCKET")
        .env_remove("X_PRIVILEGED_WAYLAND_SOCKET")
        .stdin(Stdio::null());
    c
}

fn run(program: impl AsRef<std::ffi::OsStr>, args: &[&str]) -> Result<String, String> {
    let out = command(&program)
        .args(args)
        .output()
        .map_err(|e| format!("{}: {e}", program.as_ref().to_string_lossy()))?;
    if out.status.success() {
        Ok(String::from_utf8_lossy(&out.stdout).into_owned())
    } else {
        Err(String::from_utf8_lossy(&out.stderr).trim().to_owned())
    }
}

fn randr(args: &[String]) -> Result<(), String> {
    let args: Vec<&str> = args.iter().map(String::as_str).collect();
    run("cosmic-randr", &args).map(drop)
}

// ---- monitors ----

pub fn parse_outputs(text: &str) -> Result<(Vec<Screen>, Option<Screen>), String> {
    let doc: kdl::KdlDocument = text.parse().map_err(|e| format!("{e}"))?;
    let list = match List::try_from(doc) {
        Ok(list) => list,
        Err(partial) => partial.list,
    };
    let is_studio = |o: &cosmic_randr_shell::Output| {
        o.make.as_deref().is_some_and(|m| m.starts_with("Apple")) && o.model == "StudioDisplay"
    };
    let has = |o: &cosmic_randr_shell::Output, size| {
        o.modes.iter().any(|m| list.modes.get(*m).is_some_and(|m| m.size == size))
    };
    let full_studio = list
        .outputs
        .values()
        .any(|o| is_studio(o) && o.enabled && has(o, (5120, 2880)));

    let mut screens = Vec::new();
    let mut phantom = None;
    for o in list.outputs.values().filter(|o| o.enabled) {
        let half = full_studio && is_studio(o) && !has(o, (5120, 2880)) && has(o, (2560, 2880));
        let conv = |m: &cosmic_randr_shell::Mode| Mode { w: m.size.0, h: m.size.1, rate: m.refresh_rate };
        let mut modes: Vec<Mode> =
            o.modes.iter().filter_map(|k| list.modes.get(*k)).map(conv).collect();
        // The 2560x2880 entry is the half-screen tile, not a usable picture.
        if is_studio(o) && !half {
            modes.retain(|m| (m.w, m.h) != (2560, 2880));
        }
        modes.sort_by(|a, b| (b.w, b.h, b.rate).cmp(&(a.w, a.h, a.rate)));
        modes.dedup();
        let Some(current) = o.current.and_then(|k| list.modes.get(k)).map(conv) else {
            continue;
        };
        let laptop = o.name.starts_with("eDP");
        let screen = Screen {
            label: if laptop {
                "Laptop screen".into()
            } else if is_studio(o) {
                "Studio Display".into()
            } else {
                format!("{} ({})", o.model, o.name)
            },
            name: o.name.clone(),
            laptop,
            modes,
            current,
            scale: o.scale,
            pos: o.position,
            transform: o.transform.map_or_else(|| "normal".into(), |t| t.to_string()),
        };
        if half {
            phantom = Some(screen);
        } else {
            screens.push(screen);
        }
    }
    screens.sort_by(|a, b| (a.laptop, &a.name).cmp(&(b.laptop, &b.name)));
    Ok((screens, phantom))
}

fn logical_width(mode: Mode, scale: f64, transform: &str) -> i32 {
    let w = if transform.contains("90") || transform.contains("270") { mode.h } else { mode.w };
    (f64::from(w) / scale).round() as i32
}

fn mode_args(s: &Screen, mode: Mode, scale: f64) -> Vec<String> {
    [
        "mode", "--refresh", &format!("{}.{:03}", mode.rate / 1000, mode.rate % 1000),
        "--scale", &format!("{scale:.2}"),
        "--pos-x", &s.pos.0.to_string(), "--pos-y", &s.pos.1.to_string(),
        "--transform", &s.transform,
        "--", &s.name, &mode.w.to_string(), &mode.h.to_string(),
    ]
    .map(str::to_owned)
    .to_vec()
}

fn pos_args(name: &str, x: i32, y: i32) -> Vec<String> {
    ["position", "--", name, &x.to_string(), &y.to_string()].map(str::to_owned).to_vec()
}

type Commands = Vec<Vec<String>>;

/// Commands to apply a change and to undo it. Screens to the right move along,
/// so no gap or overlap appears between them.
pub fn plan(screens: &[Screen], name: &str, mode: Mode, scale: f64) -> Option<(Commands, Commands)> {
    let s = screens.iter().find(|s| s.name == name)?;
    let old = logical_width(s.current, s.scale, &s.transform);
    let delta = logical_width(mode, scale, &s.transform) - old;
    let mut apply = vec![mode_args(s, mode, scale)];
    let mut undo = vec![mode_args(s, s.current, s.scale)];
    if delta != 0 {
        for o in screens.iter().filter(|o| o.name != name && o.pos.0 >= s.pos.0 + old) {
            apply.push(pos_args(&o.name, o.pos.0 + delta, o.pos.1));
            undo.push(pos_args(&o.name, o.pos.0, o.pos.1));
        }
    }
    Some((apply, undo))
}

/// Apply a change, with a separate process that undoes it unless confirmed.
pub fn change(name: &str, mode: Mode, scale: f64) -> Result<(), String> {
    let (screens, _) = parse_outputs(&run("cosmic-randr", &["list", "--kdl"])?)?;
    let (apply, undo) = plan(&screens, name, mode, scale).ok_or("That screen is gone")?;
    let mut text = format!("{}\n", now_ms() + CONFIRM_SECS * 1000);
    for c in &undo {
        text += &(c.join("\t") + "\n");
    }
    let file = pending_file();
    std::fs::write(&file, text).map_err(|e| e.to_string())?;
    let exe = std::env::current_exe().map_err(|e| e.to_string());
    let guard = exe.and_then(|exe| {
        command(exe)
            .arg("--guard")
            .stdout(Stdio::null())
            .process_group(0)
            .spawn()
            .map_err(|e| e.to_string())
    });
    let mut child = match guard {
        Ok(child) => child,
        Err(e) => {
            let _ = std::fs::remove_file(&file);
            return Err(format!("Nothing was changed: {e}"));
        }
    };
    std::thread::spawn(move || child.wait());
    for (i, c) in apply.iter().enumerate() {
        if let Err(e) = randr(c) {
            if i == 0 {
                let _ = std::fs::remove_file(&file);
            }
            return Err(e);
        }
    }
    Ok(())
}

pub fn keep() -> Result<(), String> {
    std::fs::remove_file(pending_file()).map_err(|_| "The change was already undone".into())
}

/// Undo the pending change now.
pub fn revert() -> Result<(), String> {
    let file = pending_file();
    let mine = file.with_extension(format!("undo{}", std::process::id()));
    // Renaming claims the file, so only one process ever runs the undo.
    if std::fs::rename(&file, &mine).is_err() {
        return Ok(());
    }
    let text = std::fs::read_to_string(&mine).map_err(|e| e.to_string());
    let _ = std::fs::remove_file(&mine);
    let mut result = Ok(());
    for line in text?.lines().skip(1) {
        let args: Vec<String> = line.split('\t').map(str::to_owned).collect();
        if let Err(e) = randr(&args) {
            result = Err(e);
        }
    }
    result
}

/// Body of the `--guard` process.
pub fn guard() -> Result<(), String> {
    let Ok(text) = std::fs::read_to_string(pending_file()) else { return Ok(()) };
    let deadline: u64 = text.lines().next().and_then(|l| l.parse().ok()).unwrap_or(0);
    while now_ms() < deadline {
        std::thread::sleep(Duration::from_millis(200));
        if std::fs::read_to_string(pending_file()).ok().as_deref() != Some(text.as_str()) {
            return Ok(()); // confirmed, or already undone
        }
    }
    revert()
}

fn pending() -> Option<u64> {
    let text = std::fs::read_to_string(pending_file()).ok()?;
    let deadline: u64 = text.lines().next()?.parse().ok()?;
    Some(deadline.saturating_sub(now_ms()).div_ceil(1000))
}

/// Moves that close the hole the phantom leaves between the real screens.
fn close_gap(screens: &[Screen], phantom: &Screen) -> Commands {
    let width = logical_width(phantom.current, phantom.scale, &phantom.transform);
    screens
        .iter()
        .filter(|s| s.pos.0 >= phantom.pos.0 + width)
        .map(|s| pos_args(&s.name, s.pos.0 - width, s.pos.1))
        .collect()
}

/// Turn off the phantom monitor. Returns its name, or None if there was none.
pub fn fix_phantom() -> Result<Option<String>, String> {
    let (screens, phantom) = parse_outputs(&run("cosmic-randr", &["list", "--kdl"])?)?;
    let Some(phantom) = phantom else { return Ok(None) };
    randr(&["disable".into(), phantom.name.clone()])?;
    for c in close_gap(&screens, &phantom) {
        randr(&c)?;
    }
    Ok(Some(phantom.name))
}

/// Plain-text state for tools/verify.sh.
pub fn check() -> Result<(), String> {
    let (screens, phantom) = parse_outputs(&run("cosmic-randr", &["list", "--kdl"])?)?;
    match screens.iter().find(|s| s.label == "Studio Display") {
        Some(s) => println!("studio-mode {}x{} {}", s.current.w, s.current.h, s.name),
        None => println!("studio-mode none"),
    }
    println!("phantom {}", phantom.map_or_else(|| "none".into(), |p| p.name));
    Ok(())
}

pub fn open_settings() -> Result<(), String> {
    let mut child = command("cosmic-settings")
        .arg("displays")
        .process_group(0)
        .spawn()
        .map_err(|e| e.to_string())?;
    std::thread::spawn(move || child.wait());
    Ok(())
}

/// Is a Studio Display (2022 or 2026) plugged in? Cheap: reads a few sysfs files.
pub fn connected() -> bool {
    connected_in(std::path::Path::new("/sys/bus/usb/devices"))
}

fn connected_in(devices: &std::path::Path) -> bool {
    let read = |p: PathBuf| std::fs::read_to_string(p).unwrap_or_default();
    std::fs::read_dir(devices).into_iter().flatten().flatten().any(|d| {
        read(d.path().join("idVendor")).trim() == "05ac"
            && matches!(read(d.path().join("idProduct")).trim(), "1114" | "1118")
    })
}

// ---- brightness ----

const DAEMON: [&str; 3] = [
    "com.system76.CosmicSettingsDaemon",
    "/com/system76/CosmicSettingsDaemon",
    "com.system76.CosmicSettingsDaemon",
];

fn daemon_get(property: &str) -> Option<i64> {
    let [a, b, c] = DAEMON;
    let out = run("busctl", &["--user", "get-property", a, b, c, property]).ok()?;
    out.trim().strip_prefix("i ")?.parse().ok()
}

fn laptop_get() -> Option<u32> {
    let max = daemon_get("MaxDisplayBrightness").filter(|m| *m > 0)?;
    let value = daemon_get("DisplayBrightness").filter(|v| *v >= 0)?;
    Some(((value * 100 + max / 2) / max) as u32)
}

pub fn laptop_set(percent: u32) -> Result<(), String> {
    let max = daemon_get("MaxDisplayBrightness").ok_or("Laptop brightness is unavailable")?;
    // Never fully off.
    let value = (i64::from(percent.clamp(1, 100)) * max / 100).max(1).to_string();
    let [a, b, c] = DAEMON;
    run("busctl", &["--user", "set-property", a, b, c, "DisplayBrightness", "i", &value]).map(drop)
}

fn studio_tool() -> PathBuf {
    home().join(".local/bin/studio-brightness")
}

fn studio_get() -> Option<u32> {
    run(studio_tool(), &["get"]).ok()?.lines().next()?.trim().parse().ok()
}

pub fn studio_set(percent: u32) -> Result<(), String> {
    run(studio_tool(), &["set", &percent.min(100).to_string()]).map(drop)
}

pub fn set_keys_both(both: bool) -> Result<(), String> {
    let file = keys_file();
    if let Some(dir) = file.parent() {
        std::fs::create_dir_all(dir).map_err(|e| e.to_string())?;
    }
    std::fs::write(file, if both { "both\n" } else { "studio\n" }).map_err(|e| e.to_string())
}

pub fn snapshot() -> Result<Snapshot, String> {
    let (screens, phantom) = parse_outputs(&run("cosmic-randr", &["list", "--kdl"])?)?;
    Ok(Snapshot {
        laptop: screens.iter().any(|s| s.laptop).then(laptop_get).flatten(),
        studio: studio_get(),
        keys_both: std::fs::read_to_string(keys_file()).map_or(true, |s| s.trim() != "studio"),
        pending: pending(),
        screens,
        phantom,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    const BOTH: &str = r##"
output "DP-2" enabled=#true {
  description make="Apple Computer Inc" model="StudioDisplay"
  physical 600 330
  position 2560 0
  scale 2.00
  transform "normal"
  modes {
    mode 2560 2880 60000 current=#true preferred=#true
  }
}
output "eDP-1" enabled=#true {
  description make="LG Display" model="0x07C6"
  physical 300 190
  position 2560 0
  scale 1.75
  transform "normal"
  modes {
    mode 2880 1800 120001 current=#true preferred=#true
    mode 2880 1800 60000
  }
}
output "DP-1" enabled=#true {
  description make="Apple Computer Inc" model="StudioDisplay"
  physical 600 330
  position 0 0
  scale 2.00
  transform "normal"
  modes {
    mode 5120 2880 60000 current=#true preferred=#true
    mode 2560 2880 60000
    mode 2560 1440 60000
  }
}
"##;

    #[test]
    fn detects_only_a_studio_display() {
        let root = std::env::temp_dir().join(format!("sda-test-{}", std::process::id()));
        let add = |name: &str, vendor: &str, product: &str| {
            let dir = root.join(name);
            std::fs::create_dir_all(&dir).unwrap();
            std::fs::write(dir.join("idVendor"), format!("{vendor}\n")).unwrap();
            std::fs::write(dir.join("idProduct"), format!("{product}\n")).unwrap();
        };
        assert!(!connected_in(&root)); // folder missing
        add("3-1", "05ac", "8013"); // another Apple device
        add("3-2", "1234", "1118"); // same product number, another maker
        std::fs::create_dir_all(root.join("3-0:1.0")).unwrap(); // entry without ids
        assert!(!connected_in(&root));
        add("3-3", "05ac", "1118");
        assert!(connected_in(&root));
        std::fs::remove_dir_all(&root).unwrap();
    }

    #[test]
    fn finds_screens_and_phantom() {
        let (screens, phantom) = parse_outputs(BOTH).unwrap();
        assert_eq!(phantom.map(|p| p.name).as_deref(), Some("DP-2"));
        assert_eq!(screens.iter().map(|s| s.name.as_str()).collect::<Vec<_>>(), ["DP-1", "eDP-1"]);
        assert!(!screens[0].modes.iter().any(|m| (m.w, m.h) == (2560, 2880)));
        assert_eq!(screens[1].modes.len(), 2);
    }

    #[test]
    fn disabled_second_half_is_ignored() {
        let text = BOTH.replacen("enabled=#true", "enabled=#false", 1);
        let (screens, phantom) = parse_outputs(&text).unwrap();
        assert_eq!((screens.len(), phantom), (2, None));
    }

    #[test]
    fn removing_the_phantom_closes_the_gap() {
        // As COSMIC lays them out: display 0-2560, phantom 2560-3840, laptop 3840.
        let (mut screens, phantom) = parse_outputs(BOTH).unwrap();
        screens[1].pos.0 = 3840;
        assert_eq!(close_gap(&screens, &phantom.unwrap()), [["position", "--", "eDP-1", "2560", "0"]]);
    }

    #[test]
    fn scaling_moves_the_neighbour_and_undo_restores_it() {
        let (screens, _) = parse_outputs(BOTH).unwrap();
        let (apply, undo) = plan(&screens, "DP-1", screens[0].current, 1.6).unwrap();
        assert_eq!(apply[1], ["position", "--", "eDP-1", "3200", "0"]);
        assert_eq!(undo[1], ["position", "--", "eDP-1", "2560", "0"]);
        assert!(undo[0].contains(&"2.00".to_string()));
        // Changing the right-hand screen moves nothing else.
        let (apply, _) = plan(&screens, "eDP-1", screens[1].modes[1], 1.75).unwrap();
        assert_eq!(apply.len(), 1);
        assert!(apply[0].contains(&"60.000".to_string()));
    }
}
