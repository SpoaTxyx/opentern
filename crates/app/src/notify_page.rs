//! Settings → Notifications (issue #44): the alert sound (tone, repeat,
//! volume), what alerts do while OpenDesk Terminal is closed, mobile
//! notifications through ntfy, and where Telegram and email alerts go.
//! The bot token, the email password and the ntfy channel go to the OS
//! keychain; the rest to settings. An alert turns each on for itself in
//! its dialog, and may pick its own tone and repeat there.

use crate::alerts::{EMAIL_HOST, EMAIL_PASSWORD, EMAIL_PORT, EMAIL_TO, EMAIL_USER, TELEGRAM_CHAT, TELEGRAM_TOKEN};
use crate::app::App;
use crate::dialogs::{form_row, section};
use crate::i18n::{msg, nt, tr, trm};
use crate::icons::ph;
use crate::sound::{self, Repeat, Spec, Tone};
use crate::theme::{self, Theme};
use crate::widgets;
use egui::Ui;
use std::sync::{Arc, Mutex};

const FIELD_W: f32 = 300.0;

pub struct NotifyPage {
    token: String,
    chat: String,
    has_token: bool,
    /// Server, port, your address, send to.
    email: [String; 4],
    email_password: String,
    has_password: bool,
    telegram_status: Arc<Mutex<String>>,
    email_status: Arc<Mutex<String>>,
    /// The ntfy channel as shown for subscribing (kept in the keychain).
    mobile_topic: String,
    mobile_status: Arc<Mutex<String>>,
    /// The external watcher's URL and shared secret as shown for
    /// copying into Cloudflare (the secret lives in the keychain).
    watcher_url: String,
    watcher_secret: String,
    watcher_status: Arc<Mutex<String>>,
}

impl NotifyPage {
    pub fn new(app: &App) -> NotifyPage {
        let get = |k: &str| app.store.value(k).unwrap_or_default();
        NotifyPage {
            token: String::new(),
            chat: get(TELEGRAM_CHAT),
            has_token: opentern_core::secrets::get(TELEGRAM_TOKEN).is_some(),
            email: [get(EMAIL_HOST), get(EMAIL_PORT), get(EMAIL_USER), get(EMAIL_TO)],
            email_password: String::new(),
            has_password: opentern_core::secrets::get(EMAIL_PASSWORD).is_some(),
            telegram_status: Default::default(),
            email_status: Default::default(),
            mobile_topic: opentern_core::secrets::get(crate::mobile::NTFY_TOPIC).unwrap_or_default(),
            mobile_status: Default::default(),
            watcher_url: get(crate::external::URL),
            watcher_secret: opentern_core::secrets::get(crate::external::SECRET).unwrap_or_default(),
            watcher_status: Default::default(),
        }
    }

    /// Makes a fresh ntfy channel on this computer and keeps it in the
    /// keychain. The old channel stops receiving anything.
    fn regenerate_topic(&mut self) {
        let topic = crate::mobile::new_topic();
        match opentern_core::secrets::set(crate::mobile::NTFY_TOPIC, &topic) {
            Ok(()) => self.mobile_topic = topic,
            Err(e) => set(
                &self.mobile_status,
                msg!("Couldn't save the channel in your keychain: {e}"),
            ),
        }
    }

    /// Makes a fresh watcher secret on this computer and keeps it in
    /// the keychain. Cloudflare must be given the new one before
    /// sync works again.
    fn regenerate_secret(&mut self) {
        let secret = crate::external::new_secret();
        match opentern_core::secrets::set(crate::external::SECRET, &secret) {
            Ok(()) => self.watcher_secret = secret,
            Err(e) => set(
                &self.watcher_status,
                msg!("Couldn't save the secret in your keychain: {e}"),
            ),
        }
    }

    /// Keeps the bot token in the OS keychain and the chat id in settings.
    fn save_telegram(&mut self, app: &mut App) -> Result<(), String> {
        let token = self.token.trim();
        if !token.is_empty() {
            opentern_core::secrets::set(TELEGRAM_TOKEN, token)
                .map_err(|e| msg!("Couldn't save the token in your keychain: {e}"))?;
            self.has_token = true;
            self.token.clear();
        } else if !self.has_token {
            return Err(nt!("Paste your Telegram bot token.").into());
        }
        if self.chat.trim().is_empty() {
            return Err(nt!("Enter the Telegram chat id to send alerts to.").into());
        }
        app.store
            .set_value(TELEGRAM_CHAT, self.chat.trim())
            .map_err(|e| msg!("Couldn't save the chat id: {e}"))
    }

    /// Keeps the SMTP password in the OS keychain, the rest in settings.
    fn save_email(&mut self, app: &mut App) -> Result<(), String> {
        let [host, port, user, to] = self.email.clone().map(|s| s.trim().to_string());
        if host.is_empty() || user.is_empty() || to.is_empty() {
            return Err(nt!("Fill in the SMTP server, your address and where to send.").into());
        }
        if port.parse::<u16>().is_err() {
            return Err(nt!("The port should be a number, usually 587 or 465.").into());
        }
        let pw = self.email_password.trim();
        if !pw.is_empty() {
            opentern_core::secrets::set(EMAIL_PASSWORD, pw)
                .map_err(|e| msg!("Couldn't save the password in your keychain: {e}"))?;
            self.has_password = true;
            self.email_password.clear();
        } else if !self.has_password {
            return Err(nt!("Paste the email password (an app password).").into());
        }
        for (k, v) in [
            (EMAIL_HOST, host),
            (EMAIL_PORT, port),
            (EMAIL_USER, user),
            (EMAIL_TO, to),
        ] {
            app.store
                .set_value(k, &v)
                .map_err(|e| msg!("Couldn't save the email settings: {e}"))?;
        }
        Ok(())
    }
}

fn status_line(ui: &mut Ui, t: &Theme, status: &Arc<Mutex<String>>) {
    let s = status.lock().map(|s| s.clone()).unwrap_or_default();
    if !s.is_empty() {
        ui.label(egui::RichText::new(trm(&s)).font(theme::regular(12.5)).color(t.text2));
    }
}

fn set(status: &Arc<Mutex<String>>, s: impl Into<String>) {
    if let Ok(mut m) = status.lock() {
        *m = s.into();
    }
}

impl App {
    pub(crate) fn notifications_page(&mut self, ui: &mut Ui, t: &Theme, page: &mut NotifyPage) {
        section(ui, t, tr("Sound"));
        ui.add_space(4.0);
        self.sound_settings(ui, t);
        ui.add_space(22.0);
        section(ui, t, tr("When OpenDesk Terminal is closed"));
        ui.add_space(4.0);
        self.alert_settings(ui, t);
        ui.add_space(22.0);
        section(ui, t, tr("Mobile (ntfy)"));
        ui.add_space(4.0);
        self.mobile_settings(ui, t, page);
        ui.add_space(22.0);
        section(ui, t, tr("Also with the computer off"));
        ui.add_space(4.0);
        self.watcher_settings(ui, t, page);
        ui.add_space(22.0);
        section(ui, t, tr("Telegram"));
        ui.add_space(4.0);
        self.telegram_settings(ui, t, page);
        ui.add_space(22.0);
        section(ui, t, tr("Email"));
        ui.add_space(4.0);
        self.email_settings(ui, t, page);
    }

    fn sound_settings(&mut self, ui: &mut Ui, t: &Theme) {
        let mut spec = sound::defaults(&self.store);
        let before = spec;
        form_row(ui, t, tr("Tone"), |ui| {
            tone_picker(ui, "settings-tone", &mut spec.tone);
            if widgets::tool_button(ui, t, ph::PLAY, tr("Play"), false, 30.0).clicked() {
                sound::preview(spec);
            }
        });
        form_row(ui, t, tr("Repeat"), |ui| {
            widgets::combo("settings-repeat")
                .width(200.0)
                .selected_text(spec.repeat.label())
                .show_ui(ui, |ui| {
                    for r in Repeat::ALL {
                        widgets::option_value(ui, &mut spec.repeat, r, r.label());
                    }
                });
        });
        form_row(ui, t, tr("Volume"), |ui| {
            let mut v = (spec.volume * 100.0).round() as i32;
            if widgets::slider(ui, t, &mut v, 0..=100, "%").drag_stopped() {
                sound::preview(Spec {
                    volume: v as f32 / 100.0,
                    ..spec
                });
            }
            spec.volume = v as f32 / 100.0;
        });
        if spec.tone != before.tone {
            let _ = self.store.set_value(sound::TONE_KEY, spec.tone.key());
            sound::preview(spec);
        }
        if spec.repeat != before.repeat {
            let _ = self.store.set_value(sound::REPEAT_KEY, &spec.repeat.code().to_string());
        }
        if spec.volume != before.volume {
            let _ = self.store.set_value(sound::VOLUME_KEY, &format!("{:.2}", spec.volume));
        }
        if let Some(p) = sound::problem() {
            ui.add_space(6.0);
            ui.label(egui::RichText::new(trm(&p)).font(theme::regular(12.5)).color(t.warn));
        }
    }

    /// Mobile notifications through ntfy: on/off, the channel to
    /// subscribe to in the phone app, a test notice, the last delivery,
    /// and exactly what leaves this computer.
    fn mobile_settings(&mut self, ui: &mut Ui, t: &Theme, page: &mut NotifyPage) {
        let mut on = crate::mobile::enabled(&self.store);
        if widgets::checkbox(ui, &mut on, tr("Send alerts to my phone")).changed() {
            let _ = self
                .store
                .set_value(crate::mobile::MOBILE_ENABLED, if on { "1" } else { "0" });
            if on && page.mobile_topic.is_empty() {
                page.regenerate_topic();
            }
        }
        ui.add_space(6.0);
        form_row(ui, t, tr("Channel"), |ui| {
            ui.add(
                widgets::field(&mut page.mobile_topic)
                    .interactive(false)
                    .hint_text(tr("Turn it on to make your channel"))
                    .desired_width(FIELD_W),
            );
        });
        ui.add_space(6.0);
        ui.horizontal_wrapped(|ui| {
            ui.spacing_mut().item_spacing = egui::vec2(8.0, 6.0);
            if widgets::secondary(ui, tr("Copy channel")).clicked() && !page.mobile_topic.is_empty() {
                ui.ctx().copy_text(page.mobile_topic.clone());
                set(&page.mobile_status, nt!("Copied."));
            }
            if widgets::secondary(ui, tr("Regenerate channel")).clicked() {
                page.regenerate_topic();
                set(
                    &page.mobile_status,
                    nt!("New channel made. Subscribe to it in the ntfy app; the old one stops working."),
                );
            }
            if widgets::secondary(ui, tr("Send a test notification")).clicked() {
                if !crate::mobile::ready(&self.store) {
                    set(&page.mobile_status, nt!("Turn mobile notifications on first."));
                } else {
                    set(&page.mobile_status, nt!("Sending"));
                    let (status, ctx) = (page.mobile_status.clone(), ui.ctx().clone());
                    let _ = std::thread::Builder::new().name("test-mobile".into()).spawn(move || {
                        let m = crate::mobile::MobileMessage {
                            title: nt!("OpenDesk Terminal test").into(),
                            body: nt!("Mobile alerts work.").into(),
                            priority: opentern_engine::alerts::Priority::Normal,
                            category: "Test".into(),
                        };
                        let r = crate::mobile::send(crate::mobile::MobileChannel::Ntfy, &m);
                        set(
                            &status,
                            match r {
                                Ok(()) => nt!("Sent. Check your phone.").into(),
                                Err(e) => e,
                            },
                        );
                        ctx.request_repaint();
                    });
                }
            }
            status_line(ui, t, &page.mobile_status);
        });
        if let Some(last) = self.store.value(crate::mobile::MOBILE_LAST) {
            let mut parts = last.splitn(3, '|');
            let (kind, at, reason) = (
                parts.next().unwrap_or(""),
                parts.next().and_then(|v| v.parse::<i64>().ok()),
                parts.next().unwrap_or(""),
            );
            let when = at
                .and_then(|ms| jiff::Timestamp::from_millisecond(ms).ok())
                .map(|ts| crate::i18n::date(&ts.to_zoned(jiff::tz::TimeZone::system()), "%-d %b %H:%M"))
                .unwrap_or_default();
            let text = if kind == "ok" {
                crate::i18n::trf!("Last mobile alert delivered · {when}")
            } else {
                crate::i18n::trf!("Last mobile alert failed · {when} · {}", trm(reason))
            };
            ui.add_space(6.0);
            ui.label(
                egui::RichText::new(text)
                    .font(theme::regular(12.5))
                    .color(if kind == "ok" { t.text2 } else { t.warn }),
            );
        }
        ui.add_space(8.0);
        for text in [
            tr(
                "Install the ntfy app on your phone, subscribe to the channel above, then turn on Mobile in each alert that should reach you. The channel name is the only password: anyone who knows it can read these notices, so treat it like one. It is made on this computer and kept in your keychain.",
            ),
            tr(
                "What leaves this computer: the notice's title, its short text, its priority and category, sent to ntfy.sh, which caches it for 12 hours and allows 250 notices a day. With the Google Play app the text can also pass through Google's notification service. There is no end-to-end encryption and no delivery guarantee, so notices never carry balances, addresses, keys or position size. Your alerts, rules and data stay on this computer.",
            ),
        ] {
            ui.label(egui::RichText::new(text).font(theme::regular(12.0)).color(t.text3));
            ui.add_space(4.0);
        }
    }

    /// The external watcher (the user's own free Cloudflare Worker):
    /// on/off, its URL, the shared secret to copy into Cloudflare,
    /// the last sync, and exactly what leaves this computer.
    fn watcher_settings(&mut self, ui: &mut Ui, t: &Theme, page: &mut NotifyPage) {
        let mut on = crate::external::enabled(&self.store);
        if widgets::checkbox(ui, &mut on, tr("Watch my mobile alerts while the computer is off")).changed() {
            if on && !crate::mobile::ready(&self.store) {
                set(&page.watcher_status, nt!("Turn mobile notifications on first."));
            } else {
                let _ = self
                    .store
                    .set_value(crate::external::ENABLED, if on { "1" } else { "0" });
                let _ = self
                    .store
                    .set_value(crate::external::CLEAR_PENDING, if on { "0" } else { "1" });
                if on && !crate::external::valid_secret(&page.watcher_secret) {
                    page.regenerate_secret();
                }
            }
        }
        ui.add_space(6.0);
        form_row(ui, t, tr("Watcher URL"), |ui| {
            ui.add(
                widgets::field(&mut page.watcher_url)
                    .hint_text("https://opendesk-watcher.…workers.dev")
                    .desired_width(FIELD_W),
            );
        });
        form_row(ui, t, tr("Watcher secret"), |ui| {
            ui.add(
                widgets::field(&mut page.watcher_secret)
                    .password(true)
                    .interactive(false)
                    .hint_text(tr("Turn it on to make your secret"))
                    .desired_width(FIELD_W),
            );
        });
        ui.add_space(6.0);
        ui.horizontal_wrapped(|ui| {
            ui.spacing_mut().item_spacing = egui::vec2(8.0, 6.0);
            if widgets::secondary(ui, tr("Save and sync")).clicked() {
                match crate::external::normalize_url(&page.watcher_url) {
                    Some(url) => {
                        page.watcher_url = url.clone();
                        let _ = self.store.set_value(crate::external::URL, &url);
                        set(&page.watcher_status, nt!("Saved. Syncing…"));
                    }
                    None => set(
                        &page.watcher_status,
                        nt!("Paste the watcher URL Cloudflare showed after deploying."),
                    ),
                }
            }
            if widgets::secondary(ui, tr("Copy secret")).clicked() && !page.watcher_secret.is_empty() {
                ui.ctx().copy_text(page.watcher_secret.clone());
                set(&page.watcher_status, nt!("Copied."));
            }
            if widgets::secondary(ui, tr("Regenerate secret")).clicked() {
                page.regenerate_secret();
                set(
                    &page.watcher_status,
                    nt!("New secret made. Put it in Cloudflare as the WATCHER_SECRET secret, then sync again."),
                );
            }
            status_line(ui, t, &page.watcher_status);
        });
        if let Some(last) = self.store.value(crate::external::LAST_SYNC) {
            let mut parts = last.splitn(3, '|');
            let (kind, at, detail) = (
                parts.next().unwrap_or(""),
                parts.next().and_then(|v| v.parse::<i64>().ok()),
                parts.next().unwrap_or(""),
            );
            let when = at
                .and_then(|ms| jiff::Timestamp::from_millisecond(ms).ok())
                .map(|ts| crate::i18n::date(&ts.to_zoned(jiff::tz::TimeZone::system()), "%-d %b %H:%M"))
                .unwrap_or_default();
            let text = if kind == "ok" {
                crate::i18n::trf!("Last watcher sync · {when} · {} rules watched outside", detail)
            } else {
                crate::i18n::trf!("Last watcher sync failed · {when} · {}", trm(detail))
            };
            ui.add_space(6.0);
            ui.label(
                egui::RichText::new(text)
                    .font(theme::regular(12.5))
                    .color(if kind == "ok" { t.text2 } else { t.warn }),
            );
        }
        ui.add_space(8.0);
        for text in [
            tr(
                "Deploy the watcher in your own free Cloudflare account first (the step-by-step guide is watcher/README.md in the project), put the secret above in Cloudflare as its WATCHER_SECRET, then paste the URL it shows here. While this computer is awake it gives the watcher a sign of life every minute and the watcher stays quiet; after about three minutes without one, the watcher checks your rules every minute and sends the notice through the same ntfy channel.",
            ),
            tr(
                "It can watch Binance and Coinbase spot prices and moves, ECB and Eurostat series, Coin Metrics BTC/ETH series, and scheduled macro events (central-bank decisions, big releases, and FRED calendar dates) with the notice before, at or after the event. FRED series, BGeometrics, DeFiLlama, stocks, indices, perpetuals, drawn lines, indicators and scripts stay only with the computer on, and each alert says which it is.",
            ),
            tr(
                "What leaves this computer: only the minimal rule of each covered mobile alert (asset or series, condition, level and timing), the ntfy channel, a series' last public reading, and for a scheduled event its public title, source, your timezone and the next occurrence dates. Cloudflare will know which assets and levels you watch. It never receives your portfolio, balances, addresses, provider keys (the FRED key never leaves), position size, alert names or messages. The secret is made on this computer and kept in your keychain; never paste it in a chat.",
            ),
        ] {
            ui.label(egui::RichText::new(text).font(theme::regular(12.0)).color(t.text3));
            ui.add_space(4.0);
        }
    }

    fn telegram_settings(&mut self, ui: &mut Ui, t: &Theme, page: &mut NotifyPage) {
        form_row(ui, t, tr("Bot token"), |ui| {
            let hint = if page.has_token {
                tr("Saved in your keychain (paste to replace)")
            } else {
                tr("From @BotFather")
            };
            ui.add(
                widgets::field(&mut page.token)
                    .password(true)
                    .hint_text(hint)
                    .desired_width(FIELD_W),
            );
        });
        form_row(ui, t, tr("Chat id"), |ui| {
            ui.add(
                widgets::field(&mut page.chat)
                    .hint_text(tr("Your chat id (e.g. from @userinfobot)"))
                    .desired_width(FIELD_W),
            );
        });
        ui.add_space(6.0);
        ui.horizontal(|ui| {
            ui.spacing_mut().item_spacing.x = 8.0;
            if widgets::secondary(ui, tr("Save")).clicked() {
                match page.save_telegram(self) {
                    Ok(()) => set(&page.telegram_status, nt!("Saved.")),
                    Err(e) => set(&page.telegram_status, e),
                }
            }
            if widgets::secondary(ui, tr("Send a test message")).clicked() {
                match page.save_telegram(self) {
                    Ok(()) => {
                        set(&page.telegram_status, nt!("Sending"));
                        let (status, chat, ctx) = (
                            page.telegram_status.clone(),
                            page.chat.trim().to_string(),
                            ui.ctx().clone(),
                        );
                        let _ = std::thread::Builder::new().name("test-telegram".into()).spawn(move || {
                            let r = crate::alerts::telegram_send(
                                Some(&chat),
                                "OpenDesk Terminal test\nTelegram alerts work.",
                            );
                            set(
                                &status,
                                match r {
                                    Ok(()) => nt!("Sent. Check Telegram.").into(),
                                    Err(e) => e,
                                },
                            );
                            ctx.request_repaint();
                        });
                    }
                    Err(e) => set(&page.telegram_status, e),
                }
            }
            status_line(ui, t, &page.telegram_status);
        });
    }

    fn email_settings(&mut self, ui: &mut Ui, t: &Theme, page: &mut NotifyPage) {
        let rows = [
            (tr("SMTP server"), "smtp.gmail.com"),
            (tr("Port"), "587"),
            (tr("Your address"), "you@example.com"),
            (tr("Send to"), "you@example.com"),
        ];
        for (k, (label, hint)) in rows.iter().enumerate() {
            form_row(ui, t, label, |ui| {
                ui.add(
                    widgets::field(&mut page.email[k])
                        .hint_text(*hint)
                        .desired_width(FIELD_W),
                );
            });
        }
        form_row(ui, t, tr("Password"), |ui| {
            let hint = if page.has_password {
                tr("Saved in your keychain (paste to replace)")
            } else {
                tr("An app password, not your login")
            };
            ui.add(
                widgets::field(&mut page.email_password)
                    .password(true)
                    .hint_text(hint)
                    .desired_width(FIELD_W),
            )
            .on_hover_text(tr(
                "Gmail, Outlook and most providers need an app password: make one in your account's security settings.",
            ));
        });
        ui.add_space(6.0);
        ui.horizontal(|ui| {
            ui.spacing_mut().item_spacing.x = 8.0;
            if widgets::secondary(ui, tr("Save")).clicked() {
                match page.save_email(self) {
                    Ok(()) => set(&page.email_status, nt!("Saved.")),
                    Err(e) => set(&page.email_status, e),
                }
            }
            if widgets::secondary(ui, tr("Send a test email")).clicked() {
                match page.save_email(self) {
                    Ok(()) => match (self.email_to(), opentern_core::secrets::get(EMAIL_PASSWORD)) {
                        (Some(to), Some(pw)) => {
                            set(&page.email_status, nt!("Sending"));
                            let (status, ctx) = (page.email_status.clone(), ui.ctx().clone());
                            let _ = std::thread::Builder::new().name("test-email".into()).spawn(move || {
                                let r =
                                    crate::alerts::send_email(&to, &pw, "OpenDesk Terminal test", "Email alerts work.");
                                set(
                                    &status,
                                    match r {
                                        Ok(()) => nt!("Sent. Check your inbox.").into(),
                                        Err(e) => e.replace(&pw, "…"),
                                    },
                                );
                                ctx.request_repaint();
                            });
                        }
                        _ => set(&page.email_status, nt!("Fill in every field first.")),
                    },
                    Err(e) => set(&page.email_status, e),
                }
            }
            status_line(ui, t, &page.email_status);
        });
    }
}

/// The tones, by name.
pub(crate) fn tone_picker(ui: &mut Ui, id: &str, tone: &mut Tone) -> bool {
    let mut changed = false;
    widgets::combo(id)
        .width(200.0)
        .selected_text(tr(tone.name()))
        .show_ui(ui, |ui| {
            for x in Tone::ALL {
                changed |= widgets::option_value(ui, tone, x, tr(x.name())).changed();
            }
        });
    changed
}

#[cfg(test)]
mod tests {
    use crate::drive::Driver;
    use crate::settings::Cat;

    #[test]
    fn notifications_come_after_shortcuts_and_hold_the_alert_settings() {
        let i = |c: Cat| Cat::ALL.iter().position(|x| *x == c).unwrap();
        assert_eq!(i(Cat::Notifications), i(Cat::Shortcuts) + 1);
        let mut d = Driver::new("settings-notifications");
        d.app.open_settings(Cat::General);
        d.frame(vec![]);
        let texts = d.texts().join("\n");
        assert!(
            !texts.contains("When OpenDesk Terminal is closed"),
            "moved out of General: {texts}"
        );
        d.app.open_settings(Cat::Notifications);
        d.frame(vec![]);
        d.frame(vec![]);
        // The page is taller than the window now (sound, closed, mobile,
        // Telegram, email): gather the texts while scrolling to the
        // bottom. The wheel goes over the empty right side of the page,
        // clear of fields and combos that would keep it for themselves.
        let mut texts = d.texts().join("\n");
        for _ in 0..220 {
            d.scroll(egui::pos2(1100.0, 450.0), -3.0);
            texts.push('\n');
            texts.push_str(&d.texts().join("\n"));
        }
        for want in [
            "Tone",
            "Repeat",
            "Volume",
            "Until I stop it",
            "When OpenDesk Terminal is closed",
            "Keep checking, even after your computer restarts",
            "Mobile (ntfy)",
            "Watcher URL",
            "Send alerts to my phone",
            "Bot token",
            "SMTP server",
        ] {
            assert!(texts.contains(want), "{want} missing: {texts}");
        }
        // The default sound: a calm tone, until stopped.
        let spec = crate::sound::defaults(&d.app.store);
        assert_eq!(spec.tone, crate::sound::Tone::Chime);
        assert_eq!(spec.repeat, crate::sound::Repeat::Until);
    }
}
