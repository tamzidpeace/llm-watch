//! UI module: borderless CodexBar-style overlay, icon-above-label tab strip,
//! overview, provider pages, compact quota rows, and error/status cards.

use gtk4 as gtk;
use gtk::prelude::*;
use libadwaita as adw;

pub mod cards;
pub mod overview;
pub mod position;
pub mod provider_tab;
pub mod quota;
pub mod window;

use std::cell::{Cell, RefCell};
use std::collections::BTreeMap;
use std::rc::Rc;
use std::time::{Duration, Instant};

use crate::config::Config;
use crate::icons;
use crate::poller::PollerCmd;
use crate::providers::{accent_rgb, display_name};
use crate::settings::UiCmd;
use crate::state::Store;

/// CSS progress bar class per provider accent color.
pub fn provider_bar_class(provider: &str) -> &'static str {
    match provider {
        "zai" => "quota-zai",
        "antigravity" => "quota-antigravity",
        "claude" => "quota-claude",
        "gemini" => "quota-gemini",
        _ => "quota-ok",
    }
}

/// App-wide CSS for compact CodexBar-style dark overlay.
pub const APP_CSS: &str = "
.overlay-shell {
  background-color: #1b1b1e;
  color: #f2f2f5;
  border: 1px solid alpha(white, 0.14);
  border-radius: 12px;
}
.drag-grip {
  background-color: alpha(white, 0.24);
  border-radius: 3px;
}
.tab-strip {
  padding: 2px 6px 5px 6px;
}
.tab-btn {
  padding: 4px 4px 3px 4px;
  border-radius: 8px;
  background-color: transparent;
  color: alpha(white, 0.85);
  min-width: 0;
}
.tab-btn:hover {
  background-color: alpha(white, 0.08);
}
.tab-btn-active,
.tab-btn-active:hover {
  background-color: #0a84ff;
  color: #ffffff;
}
.tab-label {
  font-size: 10.5px;
  font-weight: 500;
}
.overlay-title {
  font-size: 13.5px;
  font-weight: 700;
}
.section-caps {
  font-size: 10px;
  font-weight: 700;
  letter-spacing: 0.4px;
  opacity: 0.62;
}
.quota-title {
  font-size: 12px;
  font-weight: 600;
}
.compact-text {
  font-size: 11.5px;
}
.dim {
  opacity: 0.62;
  font-size: 11px;
}
.footer-row {
  padding: 3px 10px;
  min-height: 26px;
  font-size: 12px;
  border-radius: 6px;
}
.footer-row:hover {
  background-color: alpha(white, 0.08);
}
.hairline {
  opacity: 0.25;
}
.overview-row {
  padding: 7px 10px;
  border-radius: 8px;
  background-color: alpha(white, 0.04);
}
.overview-row:hover {
  background-color: alpha(white, 0.08);
}
.quota-ok progress { background-image: none; background-color: alpha(#2ec27e, 0.9); }
.quota-antigravity progress { background-image: none; background-color: alpha(#57cc77, 0.92); }
.quota-zai progress { background-image: none; background-color: alpha(#df5d71, 0.92); }
.quota-claude progress { background-image: none; background-color: alpha(#d98456, 0.92); }
.quota-gemini progress { background-image: none; background-color: alpha(#528feb, 0.92); }
.quota-warn progress { background-image: none; background-color: alpha(#f5c211, 0.95); }
.quota-critical progress { background-image: none; background-color: alpha(#e01b24, 0.95); }
.status-dot-ok { color: #2ec27e; font-size: 10px; }
.status-dot-warn { color: #f5c211; font-size: 10px; }
.status-dot-critical { color: #e01b24; font-size: 10px; }
.status-dot-stale { color: #9a9996; font-size: 10px; }
.status-dot-error { color: #e01b24; font-size: 10px; }
.plan-badge {
  font-size: 10px;
  font-weight: 600;
  border: 1px solid alpha(currentColor, 0.28);
  border-radius: 8px;
  padding: 1px 7px;
  opacity: 0.85;
}
.unpriced-badge {
  font-size: 10px;
  border: 1px solid alpha(currentColor, 0.35);
  border-radius: 8px;
  padding: 1px 6px;
  opacity: 0.8;
}
.metric-pill {
  padding: 2px 9px;
  min-height: 22px;
  font-size: 10.5px;
  font-weight: 500;
  border-radius: 10px;
  background-color: alpha(white, 0.06);
  color: alpha(white, 0.82);
}
.metric-pill:hover {
  background-color: alpha(white, 0.12);
}
.metric-pill-active,
.metric-pill-active:hover {
  background-color: #0a84ff;
  color: #ffffff;
  font-weight: 600;
}
";

pub fn load_css() {
    let provider = gtk::CssProvider::new();
    provider.load_from_data(APP_CSS);
    gtk::style_context_add_provider_for_display(
        &gtk::gdk::Display::default().expect("no default display"),
        &provider,
        gtk::STYLE_PROVIDER_PRIORITY_APPLICATION,
    );
}

type TabButtonEntry = (gtk::Button, gtk::FlowBoxChild);

fn select_tab_in_strip(
    window: &adw::Window,
    stack: &gtk::Stack,
    tab_buttons: &Rc<RefCell<BTreeMap<String, TabButtonEntry>>>,
    name: &str,
) {
    if stack.child_by_name(name).is_some() {
        stack.set_visible_child_name(name);
    }
    for (k, (btn, _child)) in tab_buttons.borrow().iter() {
        if k == name {
            btn.add_css_class("tab-btn-active");
        } else {
            btn.remove_css_class("tab-btn-active");
        }
    }
    window.set_default_size(368, -1);
}

fn update_tab_strip_columns(
    tab_strip: &gtk::FlowBox,
    tab_buttons: &Rc<RefCell<BTreeMap<String, TabButtonEntry>>>,
) {
    let count = tab_buttons.borrow().len().clamp(1, 4) as u32;
    tab_strip.set_min_children_per_line(count);
    tab_strip.set_max_children_per_line(count);
}

fn build_tab_button(
    id: &str,
    label_text: &str,
    underline_rgb: Option<(f64, f64, f64)>,
) -> gtk::Button {
    let inner = gtk::Box::builder()
        .orientation(gtk::Orientation::Vertical)
        .spacing(2)
        .halign(gtk::Align::Center)
        .build();

    let icon = icons::provider_icon_widget(id, 18, None);
    let lbl = gtk::Label::builder()
        .label(label_text)
        .ellipsize(gtk::pango::EllipsizeMode::End)
        .max_width_chars(12)
        .halign(gtk::Align::Center)
        .build();
    lbl.add_css_class("tab-label");

    inner.append(&icon);
    inner.append(&lbl);

    let line = gtk::DrawingArea::builder()
        .content_height(2)
        .hexpand(true)
        .margin_top(1)
        .build();
    if let Some((r, g, b)) = underline_rgb {
        line.set_draw_func(move |_da, cr, w, h| {
            cr.set_source_rgba(r, g, b, 0.95);
            let _ = cr.rectangle(2.0, 0.0, (w as f64 - 4.0).max(0.0), h as f64);
            let _ = cr.fill();
        });
    }
    inner.append(&line);

    let btn = gtk::Button::builder()
        .child(&inner)
        .hexpand(true)
        .build();
    btn.add_css_class("flat");
    btn.add_css_class("tab-btn");
    btn
}

pub struct Ui {
    pub window: adw::Window,
    pub tab_strip: gtk::FlowBox,
    pub stack: gtk::Stack,
    pub overview: overview::OverviewPage,
    pub settings: Option<crate::settings::SettingsPage>,
    pub pages: BTreeMap<String, (provider_tab::ProviderPage, gtk::Widget)>,
    tab_buttons: Rc<RefCell<BTreeMap<String, TabButtonEntry>>>,
    ui_cmd_tx: std::sync::mpsc::Sender<UiCmd>,
    last_shown: Rc<Cell<Option<Instant>>>,
    suppress_blur_hide: Rc<Cell<bool>>,
    saved_pos: Rc<Cell<Option<(i32, i32)>>>,
    on_save_pos: Rc<dyn Fn(i32, i32)>,
}

fn capture_window_pos(
    window: &adw::Window,
    last_shown: &Cell<Option<Instant>>,
    saved_pos: &Cell<Option<(i32, i32)>>,
    on_save_pos: &dyn Fn(i32, i32),
) {
    let settled = last_shown
        .get()
        .is_none_or(|t| t.elapsed() >= Duration::from_millis(120));
    if !settled {
        return;
    }
    if let Some((x, y)) = position::read_window_pos(window) {
        if saved_pos.get() != Some((x, y)) {
            saved_pos.set(Some((x, y)));
            on_save_pos(x, y);
        }
    }
}

fn hide_overlay_window(
    window: &adw::Window,
    last_shown: &Cell<Option<Instant>>,
    suppress_blur_hide: &Cell<bool>,
    saved_pos: &Cell<Option<(i32, i32)>>,
    on_save_pos: &dyn Fn(i32, i32),
) {
    capture_window_pos(window, last_shown, saved_pos, on_save_pos);
    suppress_blur_hide.set(false);
    window.set_visible(false);
}

impl Ui {
    pub fn new(
        app: &adw::Application,
        cfg: &Config,
        settings_env: Option<crate::settings::SettingsEnv>,
        cmd_tx: tokio::sync::mpsc::UnboundedSender<PollerCmd>,
        ui_cmd_tx: std::sync::mpsc::Sender<UiCmd>,
        on_save_pos: Rc<dyn Fn(i32, i32)>,
    ) -> Self {
        load_css();
        let window::OverlayWindowParts {
            window,
            tab_strip,
            stack,
            refresh_btn,
            settings_btn,
            quit_btn,
        } = window::build(app);

        let last_shown: Rc<Cell<Option<Instant>>> = Rc::new(Cell::new(None));
        let suppress_blur_hide: Rc<Cell<bool>> = Rc::new(Cell::new(false));
        let initial_pos = match (cfg.window.x, cfg.window.y) {
            (Some(x), Some(y)) => Some((x, y)),
            _ => None,
        };
        let saved_pos: Rc<Cell<Option<(i32, i32)>>> = Rc::new(Cell::new(initial_pos));
        let tab_buttons: Rc<RefCell<BTreeMap<String, TabButtonEntry>>> =
            Rc::new(RefCell::new(BTreeMap::new()));

        let pos_on_map = Rc::clone(&saved_pos);
        window.connect_map(move |w| {
            let target = position::target_position(w, pos_on_map.get());
            position::move_window(w, target.0, target.1);
            let w_idle = w.clone();
            gtk::glib::idle_add_local_once(move || {
                if w_idle.is_visible() {
                    position::move_window(&w_idle, target.0, target.1);
                }
            });
        });

        // Tray-resident behavior: closing saves position and hides without exiting.
        let shown_for_close = Rc::clone(&last_shown);
        let suppress_for_close = Rc::clone(&suppress_blur_hide);
        let pos_for_close = Rc::clone(&saved_pos);
        let save_for_close = Rc::clone(&on_save_pos);
        window.connect_close_request(move |w| {
            hide_overlay_window(
                w,
                &shown_for_close,
                &suppress_for_close,
                &pos_for_close,
                save_for_close.as_ref(),
            );
            gtk::glib::Propagation::Stop
        });

        // Capture pointer presses on the window so compositor move/resize
        // grabs (which drop `is-active` cleanly on press/cancel) don't trigger auto-dismiss.
        let click_guard = gtk::GestureClick::builder()
            .button(0)
            .propagation_phase(gtk::PropagationPhase::Capture)
            .build();
        let suppress_on_press = Rc::clone(&suppress_blur_hide);
        click_guard.connect_pressed(move |_, _, _, _| {
            suppress_on_press.set(true);
        });
        let suppress_on_release = Rc::clone(&suppress_blur_hide);
        click_guard.connect_released(move |_, _, _, _| {
            suppress_on_release.set(false);
        });
        window.add_controller(click_guard);

        // Auto-dismiss overlay when focus leaves (with 250ms spawn grace
        // and suppression while a pointer/compositor move/resize grab is active).
        let shown_for_focus = Rc::clone(&last_shown);
        let suppress_for_focus = Rc::clone(&suppress_blur_hide);
        let pos_for_focus = Rc::clone(&saved_pos);
        let save_for_focus = Rc::clone(&on_save_pos);
        window.connect_is_active_notify(move |w| {
            if w.is_active() {
                suppress_for_focus.set(false);
                capture_window_pos(w, &shown_for_focus, &pos_for_focus, save_for_focus.as_ref());
                return;
            }
            if w.is_visible() {
                if suppress_for_focus.get() {
                    return;
                }
                let recent = shown_for_focus
                    .get()
                    .map(|t| t.elapsed() < Duration::from_millis(250))
                    .unwrap_or(false);
                if !recent {
                    hide_overlay_window(
                        w,
                        &shown_for_focus,
                        &suppress_for_focus,
                        &pos_for_focus,
                        save_for_focus.as_ref(),
                    );
                }
            }
        });

        let cmd_for_btn = cmd_tx.clone();
        refresh_btn.connect_clicked(move |_| {
            let _ = cmd_for_btn.send(PollerCmd::Refresh(None));
        });

        let win_for_set = window.clone();
        let stack_for_set = stack.clone();
        let btns_for_set = Rc::clone(&tab_buttons);
        settings_btn.connect_clicked(move |_| {
            select_tab_in_strip(&win_for_set, &stack_for_set, &btns_for_set, "settings");
        });

        let app_for_quit = app.clone();
        let win_for_quit = window.clone();
        let shown_for_quit = Rc::clone(&last_shown);
        let pos_for_quit = Rc::clone(&saved_pos);
        let save_for_quit = Rc::clone(&on_save_pos);
        quit_btn.connect_clicked(move |_| {
            capture_window_pos(
                &win_for_quit,
                &shown_for_quit,
                &pos_for_quit,
                save_for_quit.as_ref(),
            );
            app_for_quit.quit();
        });

        let win_for_overview = window.clone();
        let stack_for_overview = stack.clone();
        let btns_for_overview = Rc::clone(&tab_buttons);
        let ui_tx_overview = ui_cmd_tx.clone();
        let on_select: Rc<dyn Fn(&str)> = Rc::new(move |provider: &str| {
            select_tab_in_strip(&win_for_overview, &stack_for_overview, &btns_for_overview, provider);
            let _ = ui_tx_overview.send(UiCmd::SelectTab {
                tab: provider.to_string(),
            });
        });

        let overview = overview::OverviewPage::new(on_select);
        stack.add_named(overview.root(), Some("overview"));
        let ov_btn = build_tab_button("overview", "Overview", None);
        let win_ov = window.clone();
        let stack_ov = stack.clone();
        let btns_ov = Rc::clone(&tab_buttons);
        let ui_tx_ov = ui_cmd_tx.clone();
        ov_btn.connect_clicked(move |_| {
            select_tab_in_strip(&win_ov, &stack_ov, &btns_ov, "overview");
            let _ = ui_tx_ov.send(UiCmd::SelectTab {
                tab: "overview".into(),
            });
        });
        let ov_child = gtk::FlowBoxChild::new();
        ov_child.set_focusable(false);
        ov_child.set_child(Some(&ov_btn));
        tab_strip.insert(&ov_child, -1);
        tab_buttons
            .borrow_mut()
            .insert("overview".into(), (ov_btn, ov_child));
        update_tab_strip_columns(&tab_strip, &tab_buttons);

        let mut ui = Self {
            window: window.clone(),
            tab_strip,
            stack: stack.clone(),
            overview,
            settings: None,
            pages: BTreeMap::new(),
            tab_buttons: Rc::clone(&tab_buttons),
            ui_cmd_tx,
            last_shown,
            suppress_blur_hide: Rc::clone(&suppress_blur_hide),
            saved_pos: Rc::clone(&saved_pos),
            on_save_pos: Rc::clone(&on_save_pos),
        };

        for p in &cfg.providers.enabled {
            ui.ensure_page(p);
        }

        if let Some(env) = settings_env {
            let page = crate::settings::build_settings_page(env);
            stack.add_named(page.widget(), Some("settings"));
            ui.settings = Some(page);
            settings_btn.set_visible(true);
        } else {
            settings_btn.set_visible(false);
        }

        select_tab_in_strip(&window, &stack, &tab_buttons, "overview");

        // Keyboard shortcuts: Escape hide, Ctrl+R refresh all, Ctrl+, settings, Ctrl+Q quit.
        let key_ctrl = gtk::EventControllerKey::new();
        let cmd_for_key = cmd_tx;
        let stack_for_key = stack;
        let btns_for_key = tab_buttons;
        let win_for_key = window.clone();
        let app_for_key = app.clone();
        let shown_for_key = Rc::clone(&ui.last_shown);
        let suppress_for_key = Rc::clone(&ui.suppress_blur_hide);
        let pos_for_key = Rc::clone(&ui.saved_pos);
        let save_for_key = Rc::clone(&ui.on_save_pos);
        key_ctrl.connect_key_pressed(move |_, key, _keycode, state| {
            if key == gtk::gdk::Key::Escape {
                hide_overlay_window(
                    &win_for_key,
                    &shown_for_key,
                    &suppress_for_key,
                    &pos_for_key,
                    save_for_key.as_ref(),
                );
                return gtk::glib::Propagation::Stop;
            }
            if state.contains(gtk::gdk::ModifierType::CONTROL_MASK) {
                match key {
                    gtk::gdk::Key::r | gtk::gdk::Key::R => {
                        let _ = cmd_for_key.send(PollerCmd::Refresh(None));
                        return gtk::glib::Propagation::Stop;
                    }
                    gtk::gdk::Key::comma => {
                        select_tab_in_strip(&win_for_key, &stack_for_key, &btns_for_key, "settings");
                        return gtk::glib::Propagation::Stop;
                    }
                    gtk::gdk::Key::q | gtk::gdk::Key::Q => {
                        capture_window_pos(
                            &win_for_key,
                            &shown_for_key,
                            &pos_for_key,
                            save_for_key.as_ref(),
                        );
                        app_for_key.quit();
                        return gtk::glib::Propagation::Stop;
                    }
                    _ => {}
                }
            }
            gtk::glib::Propagation::Proceed
        });
        window.add_controller(key_ctrl);

        ui
    }

    pub fn ensure_page(&mut self, provider: &str) {
        if self.pages.contains_key(provider) {
            return;
        }
        let ui_tx_metric = self.ui_cmd_tx.clone();
        let on_tray_window: Rc<dyn Fn(&str, Option<String>)> =
            Rc::new(move |prov: &str, window: Option<String>| {
                let _ = ui_tx_metric.send(UiCmd::SetTrayWindow {
                    provider: prov.to_string(),
                    window,
                });
            });
        let page = provider_tab::ProviderPage::with_tray_window(provider, on_tray_window);
        let widget: gtk::Widget = page.root().clone().upcast();
        self.stack.add_named(&widget, Some(provider));

        let btn = build_tab_button(
            provider,
            &display_name(provider),
            Some(accent_rgb(provider)),
        );
        let win_c = self.window.clone();
        let stack_c = self.stack.clone();
        let btns_c = Rc::clone(&self.tab_buttons);
        let ui_tx_tab = self.ui_cmd_tx.clone();
        let prov = provider.to_string();
        btn.connect_clicked(move |_| {
            select_tab_in_strip(&win_c, &stack_c, &btns_c, &prov);
            let _ = ui_tx_tab.send(UiCmd::SelectTab { tab: prov.clone() });
        });
        let child = gtk::FlowBoxChild::new();
        child.set_focusable(false);
        child.set_child(Some(&btn));
        self.tab_strip.insert(&child, -1);
        self.tab_buttons
            .borrow_mut()
            .insert(provider.to_string(), (btn, child));
        update_tab_strip_columns(&self.tab_strip, &self.tab_buttons);
        self.pages.insert(provider.to_string(), (page, widget));
    }

    pub fn remove_page(&mut self, provider: &str) {
        if self.stack.visible_child_name().as_deref() == Some(provider) {
            select_tab_in_strip(&self.window, &self.stack, &self.tab_buttons, "overview");
        }
        if let Some((_btn, child)) = self.tab_buttons.borrow_mut().remove(provider) {
            self.tab_strip.remove(&child);
        }
        update_tab_strip_columns(&self.tab_strip, &self.tab_buttons);
        if let Some((_page, widget)) = self.pages.remove(provider) {
            self.stack.remove(&widget);
        }
    }

    /// Push the whole store into every enabled page + the overview.
    pub fn sync(&mut self, store: &Store, now: chrono::DateTime<chrono::Utc>, cfg: &Config) {
        let max_age = 3 * cfg.general.usage_interval_secs;
        for provider in &cfg.providers.enabled {
            self.ensure_page(provider);
        }
        for (provider, snap) in &store.providers {
            if !cfg.providers.enabled.iter().any(|p| p == provider) {
                continue;
            }
            self.ensure_page(provider);
            if let Some((page, _widget)) = self.pages.get_mut(provider) {
                let selected_tray_window = cfg.providers.tray_window.get(provider).map(String::as_str);
                page.apply(
                    snap,
                    selected_tray_window,
                    now,
                    cfg.general.warn_percent,
                    cfg.general.critical_percent,
                    max_age,
                );
            }
        }
        self.overview.apply(
            store,
            &cfg.providers.enabled,
            &cfg.providers.tray_window,
            now,
            cfg.general.warn_percent,
            cfg.general.critical_percent,
            max_age,
        );
    }

    pub fn mark_refreshing(&mut self, provider: &str) {
        if let Some((page, _widget)) = self.pages.get_mut(provider) {
            page.set_refreshing();
        }
    }

    pub fn set_notice(&self, text: &str) {
        if let Some(s) = &self.settings {
            s.set_notice(text);
        }
    }

    pub fn save_position(&self) {
        capture_window_pos(
            &self.window,
            &self.last_shown,
            &self.saved_pos,
            self.on_save_pos.as_ref(),
        );
    }

    pub fn show(&self) {
        self.suppress_blur_hide.set(false);
        let already_visible = self.window.is_visible();
        if !already_visible {
            self.last_shown.set(Some(Instant::now()));
        }
        self.window.present();
        if !already_visible {
            let target = position::target_position(&self.window, self.saved_pos.get());
            position::move_window(&self.window, target.0, target.1);
            let w = self.window.clone();
            gtk::glib::idle_add_local_once(move || {
                if w.is_visible() {
                    position::move_window(&w, target.0, target.1);
                }
            });
        }
    }

    pub fn hide(&self) {
        hide_overlay_window(
            &self.window,
            &self.last_shown,
            &self.suppress_blur_hide,
            &self.saved_pos,
            self.on_save_pos.as_ref(),
        );
    }

    pub fn toggle(&self) {
        if self.window.is_visible() {
            self.hide();
        } else {
            self.show();
        }
    }

    pub fn select_tab(&self, name: &str) {
        select_tab_in_strip(&self.window, &self.stack, &self.tab_buttons, name);
    }
}
