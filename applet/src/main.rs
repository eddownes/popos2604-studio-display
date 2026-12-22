//! COSMIC panel applet: brightness, resolution, refresh rate and scale for the
//! laptop screen and an Apple Studio Display.
mod system;

use cosmic::app::{Core, Task};
use cosmic::iced::{Alignment, Length, Subscription, window};
use cosmic::surface::{self, action::{app_popup, destroy_popup}};
use cosmic::widget::{self, container, icon, text};
use cosmic::{Application, Element};
use std::time::{Duration, Instant};
use system::{Mode, Screen, Snapshot};

const SCALES: [u32; 7] = [100, 125, 150, 175, 200, 225, 250];

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Kind { Laptop, Studio }

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Setting { Resolution, Refresh, Scale }

#[derive(Clone, Debug)]
enum Message {
    Toggle,
    Closed(window::Id),
    Poll,
    CheckConnected,
    Loaded(Result<Snapshot, String>),
    Brightness(Kind, u32),
    BrightnessDone(Kind, Result<(), String>),
    KeysBoth(bool),
    Expand(String, Setting),
    Change(String, Mode, f64),
    Keep,
    Revert,
    FixPhantom,
    Settings,
    Done(Result<(), String>),
}

/// Slider state. Only one write runs at a time; the newest value waits its turn.
#[derive(Default)]
struct Slider { busy: bool, next: Option<u32>, touched: Option<Instant> }

struct App {
    core: Core,
    /// The icon is only shown while a Studio Display is plugged in.
    connected: bool,
    popup: Option<window::Id>,
    state: Snapshot,
    laptop: Slider,
    studio: Slider,
    open: Option<(String, Setting)>,
    error: Option<String>,
    busy: bool,
    polling: bool,
}

/// Run blocking work off the UI thread.
fn work<T: Send + 'static>(
    f: impl FnOnce() -> Result<T, String> + Send + 'static,
    done: impl Fn(Result<T, String>) -> Message + Send + 'static,
) -> Task<Message> {
    Task::perform(
        async move { tokio::task::spawn_blocking(f).await.map_err(|e| e.to_string()).and_then(|r| r) },
        move |r| cosmic::Action::App(done(r)),
    )
}

impl App {
    fn poll(&mut self) -> Task<Message> {
        if self.polling {
            return Task::none();
        }
        self.polling = true;
        work(system::snapshot, Message::Loaded)
    }

    fn act(&mut self, f: impl FnOnce() -> Result<(), String> + Send + 'static) -> Task<Message> {
        self.busy = true;
        self.error = None;
        work(f, Message::Done)
    }

    fn slider(&mut self, kind: Kind) -> &mut Slider {
        match kind { Kind::Laptop => &mut self.laptop, Kind::Studio => &mut self.studio }
    }

    fn send_brightness(&mut self, kind: Kind) -> Task<Message> {
        let slider = self.slider(kind);
        if slider.busy {
            return Task::none();
        }
        let Some(value) = slider.next.take() else { return Task::none() };
        slider.busy = true;
        work(
            move || match kind {
                Kind::Laptop => system::laptop_set(value),
                Kind::Studio => system::studio_set(value),
            },
            move |r| Message::BrightnessDone(kind, r),
        )
    }

    fn brightness_row<'a>(&self, kind: Kind, label: &'a str, value: u32) -> Element<'a, Message> {
        let min = if kind == Kind::Laptop { 1 } else { 0 };
        cosmic::applet::padded_control(
            widget::column::with_capacity(2)
                .push(text::body(label))
                .push(
                    widget::row::with_capacity(3)
                        .push(icon::from_name("display-brightness-symbolic").size(20).symbolic(true))
                        .push(widget::slider(min..=100, value, move |v| Message::Brightness(kind, v)))
                        .push(text::body(format!("{value}%")).width(Length::Fixed(44.0)))
                        .spacing(12)
                        .align_y(Alignment::Center),
                )
                .spacing(4),
        )
        .into()
    }

    fn setting<'a>(
        &self,
        screen: &Screen,
        setting: Setting,
        title: &'a str,
        current: String,
        choices: Vec<(String, Message)>,
    ) -> Element<'a, Message> {
        let open = self.open.as_ref().is_some_and(|(n, s)| *n == screen.name && *s == setting);
        let arrow = if open { "go-up-symbolic" } else { "go-down-symbolic" };
        let mut head = cosmic::applet::menu_button(
            widget::row::with_capacity(3)
                .push(text::body(title).width(Length::Fill))
                .push(text::body(current.clone()))
                .push(icon::from_name(arrow).size(16).symbolic(true))
                .spacing(8)
                .align_y(Alignment::Center),
        );
        if choices.len() > 1 {
            head = head.on_press(Message::Expand(screen.name.clone(), setting));
        }
        let mut column = widget::column::with_capacity(1 + choices.len()).push(head);
        if open {
            let enabled = !self.busy && self.state.pending.is_none();
            for (label, message) in choices {
                let selected = label == current;
                let label = if selected { format!("{label}  ✓") } else { label };
                let mut button = cosmic::applet::menu_button(text::body(label)).padding([6, 48]);
                if enabled && !selected {
                    button = button.on_press(message);
                }
                column = column.push(button);
            }
        }
        column.into()
    }

    fn screen<'a>(&self, s: &Screen) -> Element<'a, Message> {
        let resolution = |m: &Mode| format!("{} × {}", m.w, m.h);
        let hz = |m: &Mode| format!("{:.0} Hz", f64::from(m.rate) / 1000.0);
        let mut sizes: Vec<Mode> = Vec::new();
        for m in &s.modes {
            // Modes are sorted, so this keeps the fastest rate of each size.
            if !sizes.iter().any(|o| (o.w, o.h) == (m.w, m.h)) {
                sizes.push(*m);
            }
        }
        let change = |m: &Mode, scale| Message::Change(s.name.clone(), *m, scale);
        let percent = (s.scale * 100.0).round() as u32;
        widget::column::with_capacity(4)
            .push(cosmic::applet::padded_control(text::heading(s.label.clone())))
            .push(self.setting(
                s, Setting::Resolution, "Resolution", resolution(&s.current),
                sizes.iter().map(|m| (resolution(m), change(m, s.scale))).collect(),
            ))
            .push(self.setting(
                s, Setting::Refresh, "Refresh rate", hz(&s.current),
                s.modes.iter().filter(|m| (m.w, m.h) == (s.current.w, s.current.h))
                    .map(|m| (hz(m), change(m, s.scale))).collect(),
            ))
            .push(self.setting(
                s, Setting::Scale, "Scale", format!("{percent}%"),
                SCALES.iter().map(|p| (format!("{p}%"), change(&s.current, f64::from(*p) / 100.0))).collect(),
            ))
            .into()
    }
}

fn divider<'a>() -> Element<'a, Message> {
    cosmic::applet::padded_control(widget::divider::horizontal::default()).into()
}

impl Application for App {
    type Executor = cosmic::SingleThreadExecutor;
    type Flags = ();
    type Message = Message;
    const APP_ID: &'static str = "com.eddownes.StudioDisplayApplet";

    fn core(&self) -> &Core { &self.core }
    fn core_mut(&mut self) -> &mut Core { &mut self.core }

    fn init(core: Core, _: ()) -> (Self, Task<Message>) {
        (
            Self {
                core, connected: system::connected(), popup: None, state: Snapshot::default(), laptop: Slider::default(),
                studio: Slider::default(), open: None, error: None, busy: false, polling: false,
            },
            Task::none(),
        )
    }

    fn on_close_requested(&self, id: window::Id) -> Option<Message> {
        Some(Message::Closed(id))
    }

    fn subscription(&self) -> Subscription<Message> {
        let mut all = vec![
            cosmic::iced::time::every(Duration::from_secs(2)).map(|_| Message::CheckConnected),
        ];
        // Screens and brightness are only read while the menu is open.
        if self.popup.is_some() {
            all.push(cosmic::iced::time::every(Duration::from_secs(1)).map(|_| Message::Poll));
        }
        Subscription::batch(all)
    }

    fn update(&mut self, message: Message) -> Task<Message> {
        match message {
            Message::Toggle => {
                if let Some(id) = self.popup.take() {
                    return surface::surface_task(destroy_popup(id));
                }
                self.error = None;
                self.open = None;
                let popup = surface::surface_task(app_popup(
                    |_| Default::default(),
                    |app: &mut App| {
                        let id = window::Id::unique();
                        app.popup = Some(id);
                        app.core.applet.get_popup_settings(
                            app.core.main_window_id().unwrap(), id, Some((1, 1)), None, None,
                        )
                    },
                    None,
                ));
                return Task::batch([self.poll(), popup]);
            }
            Message::Closed(id) => {
                if self.popup == Some(id) {
                    self.popup = None;
                }
            }
            Message::Poll => return self.poll(),
            Message::CheckConnected => {
                self.connected = system::connected();
                if !self.connected && let Some(id) = self.popup.take() {
                    return surface::surface_task(destroy_popup(id));
                }
            }
            Message::Loaded(result) => {
                self.polling = false;
                match result {
                    Ok(mut new) => {
                        // Don't let a stale reading move a slider being dragged.
                        let held = |s: &Slider| {
                            s.busy || s.touched.is_some_and(|t| t.elapsed() < Duration::from_millis(1500))
                        };
                        if held(&self.laptop) && new.laptop.is_some() { new.laptop = self.state.laptop; }
                        if held(&self.studio) && new.studio.is_some() { new.studio = self.state.studio; }
                        self.state = new;
                    }
                    Err(e) => self.error = Some(e),
                }
            }
            Message::Brightness(kind, value) => {
                match kind {
                    Kind::Laptop => self.state.laptop = Some(value),
                    Kind::Studio => self.state.studio = Some(value),
                }
                let slider = self.slider(kind);
                slider.next = Some(value);
                slider.touched = Some(Instant::now());
                return self.send_brightness(kind);
            }
            Message::BrightnessDone(kind, result) => {
                self.slider(kind).busy = false;
                if let Err(e) = result { self.error = Some(e); }
                return self.send_brightness(kind);
            }
            Message::KeysBoth(both) => {
                self.state.keys_both = both;
                return self.act(move || system::set_keys_both(both));
            }
            Message::Expand(name, setting) => {
                let this = Some((name, setting));
                self.open = if self.open == this { None } else { this };
            }
            Message::Change(name, mode, scale) => {
                if self.busy || self.state.pending.is_some() {
                    return Task::none();
                }
                self.open = None;
                return self.act(move || system::change(&name, mode, scale));
            }
            Message::Keep => return self.act(system::keep),
            Message::Revert => return self.act(system::revert),
            Message::FixPhantom => return self.act(|| system::fix_phantom().map(drop)),
            Message::Settings => {
                let close = self.popup.take().map_or_else(Task::none, |id| {
                    surface::surface_task(destroy_popup(id))
                });
                return Task::batch([close, self.act(system::open_settings)]);
            }
            Message::Done(result) => {
                self.busy = false;
                self.error = result.err();
                return self.poll();
            }
        }
        Task::none()
    }

    fn view(&self) -> Element<'_, Message> {
        if !self.connected {
            return self
                .core
                .applet
                .autosize_window("")
                .limits(cosmic::iced::Limits::NONE)
                .into();
        }
        self.core
            .applet
            .autosize_window(
                self.core.applet.icon_button("video-display-symbolic").on_press(Message::Toggle),
            )
            .into()
    }

    fn view_window(&self, _: window::Id) -> Element<'_, Message> {
        let st = &self.state;
        let mut col = widget::column::with_capacity(16).width(360).padding([8, 0]);
        if let Some(e) = &self.error {
            col = col.push(cosmic::applet::padded_control(text::caption(e.clone())));
        }
        if let Some(left) = st.pending {
            col = col
                .push(cosmic::applet::padded_control(
                    widget::column::with_capacity(2)
                        .push(text::body(format!("Keep these settings? Undoing in {left} s")))
                        .push(
                            widget::row::with_capacity(2)
                                .push(widget::button::suggested("Keep").on_press(Message::Keep))
                                .push(widget::button::standard("Undo now").on_press(Message::Revert))
                                .spacing(8),
                        )
                        .spacing(8),
                ))
                .push(divider());
        }
        if st.phantom.is_some() {
            col = col
                .push(cosmic::applet::padded_control(
                    widget::column::with_capacity(2)
                        .push(text::body("A phantom second monitor is on. Windows can get lost there."))
                        .push(widget::button::suggested("Turn it off").on_press(Message::FixPhantom))
                        .spacing(8),
                ))
                .push(divider());
        }
        if let Some(v) = st.studio {
            col = col.push(self.brightness_row(Kind::Studio, "Studio Display brightness", v));
        }
        if let Some(v) = st.laptop {
            col = col.push(self.brightness_row(Kind::Laptop, "Laptop brightness", v));
        }
        if st.studio.is_some() {
            col = col.push(cosmic::applet::padded_control(
                widget::row::with_capacity(2)
                    .push(text::body("Brightness keys control both").width(Length::Fill))
                    .push(widget::toggler(st.keys_both).on_toggle(Message::KeysBoth))
                    .align_y(Alignment::Center),
            ));
        }
        for s in &st.screens {
            col = col.push(divider()).push(self.screen(s));
        }
        col = col.push(divider()).push(
            cosmic::applet::menu_button(text::body("Display settings…")).on_press(Message::Settings),
        );
        self.core
            .applet
            .popup_container(container(widget::scrollable(col).height(Length::Shrink)).max_height(700.0))
            .into()
    }

    fn style(&self) -> Option<cosmic::iced::theme::Style> {
        Some(cosmic::applet::style())
    }
}

fn main() -> cosmic::iced::Result {
    let result = match std::env::args().nth(1).as_deref() {
        Some("--guard") => system::guard(),
        Some("--status") => system::snapshot().map(|s| println!("{s:#?}")),
        Some("--check") => system::check(),
        Some("--fix-phantom") => system::fix_phantom().map(|off| match off {
            Some(name) => println!("Turned off the phantom second monitor ({name})"),
            None => println!("No phantom second monitor is on"),
        }),
        _ => return cosmic::applet::run::<App>(()),
    };
    if let Err(e) = result {
        eprintln!("{e}");
        std::process::exit(1);
    }
    Ok(())
}
