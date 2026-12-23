//! The theme of the system. winit does not read it on Linux: the XDG portal gives it, on D-Bus.

use std::sync::mpsc::Receiver;
#[cfg(target_os = "linux")]
use std::sync::mpsc::{
    self,
    Sender,
};
#[cfg(target_os = "linux")]
use std::thread;
use std::time::Duration;

use eframe::egui::{
    self,
    Theme,
};

#[cfg(target_os = "linux")]
use gitkree_exit::OrError as _;
#[cfg(target_os = "linux")]
use serde::Deserialize;
#[cfg(target_os = "linux")]
use zbus::blocking::{
    Connection,
    Proxy,
};
#[cfg(target_os = "linux")]
use zbus::zvariant::{
    OwnedValue,
    Type,
    Value,
};

#[cfg(target_os = "linux")]
use crate::console;

/// The setting of the portal.
#[cfg(target_os = "linux")]
const KEY: &str = "color-scheme";
#[cfg(target_os = "linux")]
const NAMESPACE: &str = "org.freedesktop.appearance";
/// The most time that the start of the app waits for the theme.
const START_WAIT: Duration = Duration::from_millis(200);

/// The last theme that the system gave.
#[derive(Default)]
pub(crate) struct SystemTheme {
    last: Option<Theme>,
    /// The changes. None when egui knows the theme of the system.
    news: Option<Receiver<Theme>>,
}

impl SystemTheme {
    /// Gives the theme to egui.
    pub(crate) fn correct(&mut self, raw_input: &mut egui::RawInput) {
        let newest = self
            .news
            .as_ref()
            .and_then(|news| return news.try_iter().last());
        self.last = newest.or(self.last);
        raw_input.system_theme = self.last.or(raw_input.system_theme);
    }

    /// Follows the theme in a thread.
    #[cfg(target_os = "linux")]
    pub(crate) fn follow(ctx: &egui::Context) -> Self {
        let (sender, news) = mpsc::channel();
        let shown = ctx.clone();
        let started = thread::Builder::new()
            .name("system-theme".to_owned())
            .spawn(move || match watch(&shown, &sender) {
                Err(error) => {
                    console::error(&format!("cannot read the theme of the system: {error}"));
                }
                Ok(()) => {}
            });
        match started {
            Err(error) => {
                console::error(&format!("cannot follow the theme of the system: {error}"));
            }
            Ok(_) => {}
        }
        return Self {
            last: None,
            news: Some(news),
        };
    }

    /// egui knows the theme of the other systems.
    #[cfg(not(target_os = "linux"))]
    pub(crate) fn follow(_ctx: &egui::Context) -> Self {
        return Self::default();
    }

    /// Waits a short time for the first theme: the first frame then has the right colors.
    pub(crate) fn wait(&mut self) {
        self.last = self
            .news
            .as_ref()
            .and_then(|news| return news.recv_timeout(START_WAIT).ok());
    }
}

/// The arguments of the signal `SettingChanged`, in the order of the portal.
#[cfg(target_os = "linux")]
#[derive(Deserialize, Type)]
struct SettingChanged<'message> {
    #[expect(dead_code, reason = "the portal sends it first")]
    namespace: &'message str,
    #[expect(dead_code, reason = "the portal sends it before the value")]
    key: &'message str,
    #[serde(borrow)]
    value: Value<'message>,
}

/// Sends a theme to the app, and wakes it.
#[cfg(target_os = "linux")]
fn send(ctx: &egui::Context, sender: &Sender<Theme>, value: &Value<'_>) {
    match theme_of(value).map(|theme| return sender.send(theme)) {
        // The app is closed, or the value is not a theme
        None | Some(Err(_)) => {}
        Some(Ok(())) => ctx.request_repaint(),
    }
}

/// The theme of a value of the portal: 1 is dark, and 2 is light. GNOME gives 0, no preference, for its
/// light style.
#[cfg(target_os = "linux")]
fn theme_of(value: &Value<'_>) -> Option<Theme> {
    return value.downcast_ref::<u32>().ok().map(|scheme| {
        if scheme == 1 {
            return Theme::Dark;
        }
        return Theme::Light;
    });
}

/// Sends the theme now, then at each change. It ends when the bus closes.
#[cfg(target_os = "linux")]
fn watch(ctx: &egui::Context, sender: &Sender<Theme>) -> zbus::Result<()> {
    let bus = Connection::session().or_error()?;
    let portal = Proxy::new(
        &bus,
        "org.freedesktop.portal.Desktop",
        "/org/freedesktop/portal/desktop",
        "org.freedesktop.portal.Settings",
    )
    .or_error()?;
    // Before the read: no change is lost between the two
    let changes = portal
        .receive_signal_with_args("SettingChanged", &[(0, NAMESPACE), (1, KEY)])
        .or_error()?;
    // `ReadOne` replaces it, but the portal of Debian 12 does not have it
    let now: OwnedValue = portal.call("Read", &(NAMESPACE, KEY)).or_error()?;
    send(ctx, sender, &now);
    for change in changes {
        let body = change.body();
        let setting: SettingChanged<'_> = body.deserialize().or_error()?;
        send(ctx, sender, &setting.value);
    }
    return Ok(());
}

#[cfg(test)]
mod tests {
    use std::sync::mpsc;

    #[cfg(target_os = "linux")]
    use zbus::Message;

    use super::*;

    #[test]
    fn correct_keeps_the_last_theme() {
        let (sender, news) = mpsc::channel();
        let mut system = SystemTheme {
            last: None,
            news: Some(news),
        };
        let mut found = || {
            let mut raw_input = egui::RawInput::default();
            system.correct(&mut raw_input);
            return raw_input.system_theme;
        };
        assert_eq!(found(), None);
        sender.send(Theme::Dark).unwrap();
        sender.send(Theme::Light).unwrap();
        assert_eq!(found(), Some(Theme::Light));
        assert_eq!(found(), Some(Theme::Light), "no change");
    }

    #[test]
    fn correct_keeps_the_theme_that_egui_knows() {
        let mut raw_input = egui::RawInput {
            system_theme: Some(Theme::Light),
            ..egui::RawInput::default()
        };
        SystemTheme::default().correct(&mut raw_input);
        assert_eq!(raw_input.system_theme, Some(Theme::Light));
    }

    #[cfg(target_os = "linux")]
    #[test]
    fn setting_changed_has_the_order_of_the_portal() {
        let path = "/org/freedesktop/portal/desktop";
        let message = Message::signal(path, "org.freedesktop.portal.Settings", "SettingChanged")
            .unwrap()
            .build(&(NAMESPACE, KEY, Value::U32(1)))
            .unwrap();
        let body = message.body();
        let setting: SettingChanged<'_> = body.deserialize().unwrap();
        assert_eq!(theme_of(&setting.value), Some(Theme::Dark));
    }

    #[cfg(target_os = "linux")]
    #[test]
    fn theme_of_reads_the_values_of_the_portal() {
        for (scheme, expected) in [(0_u32, Theme::Light), (1, Theme::Dark), (2, Theme::Light)] {
            let value = Value::U32(scheme);
            assert_eq!(theme_of(&value), Some(expected), "{scheme}");
            // `Read` gives a variant in a variant
            let nested = Value::Value(Box::new(value));
            assert_eq!(theme_of(&nested), Some(expected), "{scheme}");
        }
        assert_eq!(theme_of(&Value::from("dark")), None);
    }
}
