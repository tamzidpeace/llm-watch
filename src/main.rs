//! LLM Watch — macOS CodexBar-style AI usage watch for Linux.

mod chart;
mod cli;
mod config;
mod fmt;
mod icons;
mod models;
mod poller;
mod pricing;
mod providers;
mod settings;
mod state;
mod tray;
mod ui;
mod zai;

use std::cell::RefCell;
use std::path::PathBuf;
use std::rc::Rc;
use std::time::Duration;

use gtk4 as gtk;
use gtk::glib;
use gtk::prelude::*;
use libadwaita as adw;

use ksni::TrayMethods;
use poller::{PollerCfg, PollerCmd, StoreEvent};
use settings::UiCmd;
use state::{EntryStatus, Store};
use tray::{TrayCmd, TrayService, TrayState};

struct DrainCtx {
    ui: Rc<RefCell<Option<ui::Ui>>>,
    store: Rc<RefCell<Store>>,
    cfg: Rc<RefCell<config::Config>>,
    ev_rx: std::sync::mpsc::Receiver<StoreEvent>,
    notice_rx: std::sync::mpsc::Receiver<String>,
    ui_cmd_rx: std::sync::mpsc::Receiver<UiCmd>,
    tray_rx: std::sync::mpsc::Receiver<TrayCmd>,
    cache: PathBuf,
    cmd_tx: tokio::sync::mpsc::UnboundedSender<PollerCmd>,
    tray_upd_tx: tokio::sync::mpsc::UnboundedSender<TrayState>,
    app: adw::Application,
    fake: bool,
}

fn main() -> glib::ExitCode {
    tracing_subscriber::fmt()
        .with_writer(std::io::stderr)
        .with_env_filter(
            tracing_subscriber::EnvFilter::try_from_default_env()
                .unwrap_or_else(|_| tracing_subscriber::EnvFilter::new("info")),
        )
        .init();

    ui::position::prefer_x11_backend();
    adw::init().expect("libadwaita init");

    let args: Vec<String> = std::env::args().collect();
    let capture_dir: Option<PathBuf> = args
        .windows(2)
        .find(|w| w[0] == "--capture-screenshots")
        .map(|w| PathBuf::from(&w[1]));

    let app_flags = if capture_dir.is_some() {
        gtk::gio::ApplicationFlags::NON_UNIQUE
    } else {
        gtk::gio::ApplicationFlags::FLAGS_NONE
    };
    let app = adw::Application::builder()
        .application_id("io.github.tamzidpeace.LLMWatch")
        .flags(app_flags)
        .build();

    let ui = Rc::new(RefCell::new(None::<ui::Ui>));
    let ui_for_activate = Rc::clone(&ui);
    let capture_dir_for_activate = capture_dir.clone();

    app.connect_activate(move |app| {
        if let Some(existing) = ui_for_activate.borrow().as_ref() {
            existing.toggle();
            return;
        }

        migrate_legacy_config(&config_path());
        let config_existed = config_path().exists();
        let cfg = Rc::new(RefCell::new(config::Config::load(&config_path())));
        let store = Rc::new(RefCell::new(Store::load_cache(&cache_path())));

        let (ev_tx, ev_rx) = std::sync::mpsc::channel::<StoreEvent>();
        let (notice_tx, notice_rx) = std::sync::mpsc::channel::<String>();
        let (ui_cmd_tx, ui_cmd_rx) = std::sync::mpsc::channel::<UiCmd>();
        let (cmd_tx, cmd_rx) = tokio::sync::mpsc::unbounded_channel::<PollerCmd>();

        let rt = tokio::runtime::Builder::new_multi_thread()
            .worker_threads(2)
            .enable_all()
            .build()
            .expect("tokio runtime");

        let cli = cli::Cli {
            binary: PathBuf::from(&cfg.borrow().general.codexbar_path),
            timeout: Duration::from_secs(20),
        };

        let fake = std::env::args().any(|a| a == "--fake-data") || capture_dir_for_activate.is_some();
        let start_in_tray = std::env::args().any(|a| a == "--tray");

        if !fake {
            if !config_existed {
                for p in &cfg.borrow().providers.enabled {
                    if p == "zai" {
                        continue;
                    }
                    let cli = cli.clone();
                    let p = p.clone();
                    rt.spawn(async move {
                        if let Err(e) = cli.enable(&p).await {
                            tracing::warn!(provider = %p, error = %e, "codexbar config enable failed");
                        }
                    });
                }
            }

            let poller_cfg = PollerCfg {
                usage_interval: Duration::from_secs(cfg.borrow().general.usage_interval_secs),
                cost_interval: Duration::from_secs(cfg.borrow().general.cost_interval_secs),
                jitter: Duration::from_secs(5),
            };
            let providers_enabled = cfg.borrow().providers.enabled.clone();
            poller::bootstrap(&rt, cli.clone(), &providers_enabled, poller_cfg, cmd_rx, ev_tx);
        } else {
            seed_fake_data(&ev_tx);
        }

        let settings_env = crate::settings::SettingsEnv {
            config: Rc::clone(&cfg),
            cli,
            handle: rt.handle().clone(),
            cmd_tx: cmd_tx.clone(),
            ui_cmd_tx: ui_cmd_tx.clone(),
            notice_tx: notice_tx.clone(),
            config_path: config_path(),
            autostart_dir: home_dir().join(".config/autostart"),
        };
        let cfg_for_pos = Rc::clone(&cfg);
        let on_save_pos: Rc<dyn Fn(i32, i32)> = Rc::new(move |x: i32, y: i32| {
            let mut c_ref = cfg_for_pos.borrow_mut();
            if c_ref.window.x == Some(x) && c_ref.window.y == Some(y) {
                return;
            }
            c_ref.window.x = Some(x);
            c_ref.window.y = Some(y);
            if !fake {
                if let Err(e) = c_ref.save(&config_path()) {
                    tracing::warn!(error = %e, "config save failed");
                }
            }
        });
        let built_ui = ui::Ui::new(
            app,
            &cfg.borrow(),
            Some(settings_env),
            cmd_tx.clone(),
            ui_cmd_tx,
            on_save_pos,
        );
        *ui_for_activate.borrow_mut() = Some(built_ui);

        // Initial render from cached store so the window isn't blank on launch.
        if let Some(u) = ui_for_activate.borrow_mut().as_mut() {
            let c_ref = cfg.borrow();
            u.sync(&store.borrow(), chrono::Utc::now(), &c_ref);
            if let Some(sel) = c_ref.providers.selected.as_deref() {
                if c_ref.providers.enabled.iter().any(|p| p == sel) {
                    u.select_tab(sel);
                }
            }
        }

        let (tray_tx, tray_rx) = std::sync::mpsc::channel::<TrayCmd>();
        let (tray_upd_tx, mut tray_upd_rx) =
            tokio::sync::mpsc::unbounded_channel::<TrayState>();
        if capture_dir_for_activate.is_none() {
            let tray_tx = tray_tx.clone();
            rt.spawn(async move {
                let service = TrayService {
                    cmd_tx: tray_tx,
                    active_provider: None,
                    selected_provider: None,
                    left: None,
                    used: None,
                    label_nudge: false,
                    tooltip_desc: "No live quota data".into(),
                    summaries: Vec::new(),
                };
                match service.spawn().await {
                    Ok(handle) => {
                        while let Some(st) = tray_upd_rx.recv().await {
                            let _ = handle
                                .update(move |s: &mut TrayService| {
                                    s.active_provider = st.active_provider;
                                    s.selected_provider = st.selected_provider;
                                    s.left = st.left;
                                    s.used = st.used;
                                    s.label_nudge = st.label_nudge;
                                    s.tooltip_desc = st.tooltip_desc;
                                    s.summaries = st.summaries;
                                })
                                .await;
                        }
                    }
                    Err(e) => {
                        tracing::warn!(error = %e, "tray unavailable — window remains usable");
                    }
                }
            });
        } else {
            let _ = &mut tray_upd_rx;
        }

        let _ = tray_upd_tx.send(build_tray_state(&store.borrow(), &cfg.borrow(), chrono::Utc::now()));

        if let Some(dir) = capture_dir_for_activate.clone() {
            schedule_screenshot_capture(Rc::clone(&ui_for_activate), app.clone(), dir);
        }

        let ctx = DrainCtx {
            ui: Rc::clone(&ui_for_activate),
            store,
            cfg,
            ev_rx,
            notice_rx,
            ui_cmd_rx,
            tray_rx,
            cache: cache_path(),
            cmd_tx: cmd_tx.clone(),
            tray_upd_tx,
            app: app.clone(),
            fake,
        };
        if !start_in_tray {
            if let Some(u) = ui_for_activate.borrow().as_ref() {
                u.show();
            }
        }
        show_and_drain(ctx);

        std::mem::forget((cmd_tx, rt));
    });

    app.run_with_args::<&str>(&[])
}

fn build_tray_state(store: &Store, cfg: &config::Config, now: chrono::DateTime<chrono::Utc>) -> TrayState {
    let max_age = 3 * cfg.general.usage_interval_secs;
    let mut best: Option<(String, u8, f64)> = None;
    let mut summaries = Vec::new();
    for p in &cfg.providers.enabled {
        let name = providers::display_name(p);
        let pref = cfg.providers.tray_window.get(p).map(String::as_str);
        if let Some(snap) = store.providers.get(p) {
            if let Some((l, u)) = snap.window_metric(pref) {
                if best.is_none() || l < best.as_ref().unwrap().1 {
                    best = Some((p.clone(), l, u));
                }
                summaries.push((p.clone(), name, format!("{l}% left")));
            } else if snap.status(now, max_age) == EntryStatus::Errored {
                summaries.push((p.clone(), name, "unavailable".to_string()));
            } else {
                summaries.push((p.clone(), name, "—".to_string()));
            }
        } else {
            summaries.push((p.clone(), name, "pending".to_string()));
        }
    }

    let selected_provider = cfg
        .providers
        .selected
        .as_ref()
        .filter(|sel| cfg.providers.enabled.iter().any(|p| p == *sel))
        .cloned();

    if let Some(sel) = &selected_provider {
        let pref = cfg.providers.tray_window.get(sel).map(String::as_str);
        let metric = store.providers.get(sel).and_then(|s| s.window_metric(pref));
        let name = providers::display_name(sel);
        let tooltip_desc = match (metric, pref.filter(|s| !s.is_empty() && !s.eq_ignore_ascii_case("auto"))) {
            (Some((l, _)), Some(w)) => format!("{name} ({w}): {l}% left"),
            (Some((l, _)), None) => format!("{name}: {l}% left"),
            (None, _) => format!("{name}: no live quota"),
        };
        TrayState {
            active_provider: Some(sel.clone()),
            selected_provider,
            left: metric.map(|m| m.0),
            used: metric.map(|m| m.1),
            label_nudge: false,
            tooltip_desc,
            summaries,
        }
    } else {
        let tooltip_desc = match best.as_ref() {
            Some((p, l, _)) => format!("Tightest ({}): {l}% left", providers::display_name(p)),
            None => "No live quota data".to_string(),
        };
        TrayState {
            active_provider: best.as_ref().map(|b| b.0.clone()),
            selected_provider: None,
            left: best.as_ref().map(|b| b.1),
            used: best.as_ref().map(|b| b.2),
            label_nudge: false,
            tooltip_desc,
            summaries,
        }
    }
}

fn show_and_drain(ctx: DrainCtx) {
    let DrainCtx {
        ui,
        store,
        cfg,
        ev_rx,
        notice_rx,
        ui_cmd_rx,
        tray_rx,
        cache,
        cmd_tx,
        tray_upd_tx,
        app,
        fake,
    } = ctx;

    let mut label_nudge = false;
    let mut last_nudge = std::time::Instant::now();
    let mut watcher_nudge_at: Option<std::time::Instant> = None;

    glib::timeout_add_local(Duration::from_millis(100), move || {
        let mut batch = false;
        loop {
            match ev_rx.try_recv() {
                Ok(ev) => {
                    batch = true;
                    match ev {
                        StoreEvent::Started { provider } => {
                            if let Some(u) = ui.borrow_mut().as_mut() {
                                u.mark_refreshing(&provider);
                            }
                        }
                        StoreEvent::Usage { provider, result } => {
                            store.borrow_mut().apply_usage(&provider, &result);
                        }
                        StoreEvent::Cost { provider, result } => {
                            store.borrow_mut().apply_cost(&provider, &result);
                        }
                    }
                }
                Err(_) => break,
            }
        }
        loop {
            match notice_rx.try_recv() {
                Ok(text) => {
                    if let Some(u) = ui.borrow().as_ref() {
                        u.set_notice(&text);
                    }
                }
                Err(_) => break,
            }
        }
        loop {
            match ui_cmd_rx.try_recv() {
                Ok(UiCmd::ToggleProvider { provider, enabled }) => {
                    batch = true;
                    if !enabled {
                        let mut c_ref = cfg.borrow_mut();
                        if c_ref.providers.selected.as_deref() == Some(&provider) {
                            c_ref.providers.selected = None;
                            if !fake {
                                let _ = c_ref.save(&config_path());
                            }
                        }
                    }
                    if let Some(u) = ui.borrow_mut().as_mut() {
                        if enabled {
                            u.ensure_page(&provider);
                        } else {
                            u.remove_page(&provider);
                        }
                    }
                }
                Ok(UiCmd::SelectTab { tab }) => {
                    let mut changed = false;
                    {
                        let mut c_ref = cfg.borrow_mut();
                        let next = if tab == "overview" {
                            Some(None)
                        } else if tab == "settings" {
                            None
                        } else {
                            Some(Some(tab))
                        };
                        if let Some(next_sel) = next {
                            if c_ref.providers.selected != next_sel {
                                c_ref.providers.selected = next_sel;
                                if !fake {
                                    if let Err(e) = c_ref.save(&config_path()) {
                                        tracing::warn!(error = %e, "config save failed");
                                    }
                                }
                                changed = true;
                            }
                        }
                    }
                    if changed {
                        batch = true;
                    }
                }
                Ok(UiCmd::SetTrayWindow { provider, window }) => {
                    batch = true;
                    let mut c_ref = cfg.borrow_mut();
                    match window.as_deref().map(str::trim) {
                        Some(w) if !w.is_empty() && !w.eq_ignore_ascii_case("auto") => {
                            c_ref.providers.tray_window.insert(provider, w.to_string());
                        }
                        _ => {
                            c_ref.providers.tray_window.remove(&provider);
                        }
                    }
                    if !fake {
                        if let Err(e) = c_ref.save(&config_path()) {
                            tracing::warn!(error = %e, "config save failed");
                        }
                    }
                }
                Err(_) => break,
            }
        }
        loop {
            match tray_rx.try_recv() {
                Ok(TrayCmd::Toggle) => {
                    if let Some(u) = ui.borrow().as_ref() {
                        u.toggle();
                    }
                }
                Ok(TrayCmd::SelectProvider(sel)) => {
                    batch = true;
                    {
                        let mut c_ref = cfg.borrow_mut();
                        c_ref.providers.selected = sel.clone();
                        if !fake {
                            if let Err(e) = c_ref.save(&config_path()) {
                                tracing::warn!(error = %e, "config save failed");
                            }
                        }
                    }
                    if let Some(u) = ui.borrow().as_ref() {
                        u.select_tab(sel.as_deref().unwrap_or("overview"));
                    }
                }
                Ok(TrayCmd::RefreshAll) => {
                    let _ = cmd_tx.send(PollerCmd::Refresh(None));
                }
                Ok(TrayCmd::WatcherOnline) => {
                    watcher_nudge_at =
                        Some(std::time::Instant::now() + Duration::from_millis(600));
                }
                Ok(TrayCmd::Quit) => {
                    if let Some(u) = ui.borrow().as_ref() {
                        u.save_position();
                    }
                    app.quit();
                }
                Err(_) => break,
            }
        }
        let now_inst = std::time::Instant::now();
        let watcher_due = watcher_nudge_at.is_some_and(|at| now_inst >= at);
        if watcher_due {
            watcher_nudge_at = None;
        }
        let periodic_due = last_nudge.elapsed() >= Duration::from_secs(60);
        let nudge_due = watcher_due || periodic_due;
        if nudge_due {
            label_nudge = !label_nudge;
            last_nudge = now_inst;
        }
        if batch || nudge_due {
            let now = chrono::Utc::now();
            {
                let mut u_ref = ui.borrow_mut();
                let s_ref = store.borrow();
                let c_ref = cfg.borrow();
                if batch {
                    if let Some(u) = u_ref.as_mut() {
                        u.sync(&s_ref, now, &c_ref);
                    }
                }
                let mut st = build_tray_state(&s_ref, &c_ref, now);
                st.label_nudge = label_nudge;
                let _ = tray_upd_tx.send(st);
            }
            if batch && !fake {
                let s_ref = store.borrow();
                if let Err(e) = s_ref.save_cache(&cache) {
                    tracing::warn!(error = %e, "cache save failed");
                }
            }
        }
        glib::ControlFlow::Continue
    });
}

fn config_path() -> PathBuf {
    home_dir().join(".config/llm-watch/config.toml")
}

fn cache_path() -> PathBuf {
    home_dir().join(".cache/llm-watch/last-state.json")
}

fn migrate_legacy_config(dst: &std::path::Path) {
    if dst.exists() {
        return;
    }
    let legacy = home_dir().join(".config/llm-meter/config.toml");
    if !legacy.exists() {
        return;
    }
    if let Some(parent) = dst.parent() {
        let _ = std::fs::create_dir_all(parent);
    }
    if let Err(e) = std::fs::copy(&legacy, dst) {
        tracing::warn!(error = %e, "legacy llm-meter config migration failed");
    } else {
        tracing::info!("migrated legacy llm-meter config to {}", dst.display());
    }
}

fn home_dir() -> PathBuf {
    PathBuf::from(std::env::var("HOME").unwrap_or_else(|_| ".".into()))
}

fn seed_fake_data(ev_tx: &std::sync::mpsc::Sender<StoreEvent>) {
    let ag_usage = include_str!("../samples/antigravity.json");
    let ag_cost = include_str!("../samples/antigravity-cost.json");
    let claude_usage = include_str!("../samples/claude.json");
    let zai_quota = include_str!("../samples/zai-quota-live.json");
    let zai_cost = include_str!("../samples/zai-model-usage-live.json");

    if let Ok(entries) = models::parse_usage(ag_usage) {
        let _ = ev_tx.send(StoreEvent::Usage {
            provider: "antigravity".into(),
            result: Ok(entries),
        });
    }
    if let Ok(entries) = models::parse_cost(ag_cost) {
        let _ = ev_tx.send(StoreEvent::Cost {
            provider: "antigravity".into(),
            result: Ok(entries),
        });
    }
    if let Ok(entries) = models::parse_usage(claude_usage) {
        let _ = ev_tx.send(StoreEvent::Usage {
            provider: "claude".into(),
            result: Ok(entries),
        });
    }
    if let Ok(entries) = zai::parse_quota_response(zai_quota) {
        let _ = ev_tx.send(StoreEvent::Usage {
            provider: "zai".into(),
            result: Ok(entries),
        });
    }
    if let Ok(entries) = zai::parse_cost_responses(None, zai_cost) {
        let _ = ev_tx.send(StoreEvent::Cost {
            provider: "zai".into(),
            result: Ok(entries),
        });
    }
}

fn schedule_screenshot_capture(
    ui: Rc<RefCell<Option<ui::Ui>>>,
    app: adw::Application,
    dir: PathBuf,
) {
    let _ = std::fs::create_dir_all(&dir);
    let step = Rc::new(std::cell::Cell::new(0usize));
    let tabs = ["overview", "antigravity", "zai"];
    glib::timeout_add_local(Duration::from_millis(450), move || {
        let cur = step.get();
        if let Some(u) = ui.borrow_mut().as_mut() {
            u.ensure_page("antigravity");
            u.ensure_page("zai");
            u.show();
            if cur == 0 {
                u.select_tab(tabs[0]);
                step.set(1);
                return glib::ControlFlow::Continue;
            }
            let idx = cur - 1;
            if idx < tabs.len() {
                let win = &u.window;
                let w = win.width().max(368) as f64;
                let h = win.height().max(300) as f64;
                let paintable = gtk::WidgetPaintable::new(Some(win.upcast_ref::<gtk::Widget>()));
                let snapshot = gtk::Snapshot::new();
                paintable.snapshot(&snapshot, w, h);
                if let Some(node) = snapshot.to_node() {
                    if let Some(renderer) = win.renderer() {
                        let tex = renderer.render_texture(&node, None);
                        let out = dir.join(format!("{}.png", tabs[idx]));
                        if let Err(e) = tex.save_to_png(&out) {
                            tracing::warn!(error = %e, path = %out.display(), "screenshot save failed");
                        }
                    }
                }
                if idx + 1 < tabs.len() {
                    u.select_tab(tabs[idx + 1]);
                    step.set(cur + 1);
                    return glib::ControlFlow::Continue;
                }
            }
        }
        app.quit();
        glib::ControlFlow::Break
    });
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn build_tray_state_follows_selected_provider_and_preferred_window() {
        let mut store = Store::default();
        let ag = models::parse_usage(include_str!("../samples/antigravity.json")).unwrap();
        let zai_entries =
            zai::parse_quota_response(include_str!("../samples/zai-quota-live.json")).unwrap();
        store.apply_usage("antigravity", &Ok(ag));
        store.apply_usage("zai", &Ok(zai_entries));

        let mut cfg = config::Config::default();
        cfg.providers.enabled = vec!["antigravity".into(), "zai".into()];
        let now = chrono::Utc::now();

        // Overview (`selected = None`): tightest is antigravity Gemini weekly (94%) vs zai 5-hour (96%).
        let overview = build_tray_state(&store, &cfg, now);
        assert_eq!(overview.active_provider.as_deref(), Some("antigravity"));
        assert_eq!(overview.selected_provider, None);
        assert_eq!(overview.left, Some(94));

        // Selecting zai locks badge & percentage to zai (96%) even though antigravity is tighter.
        cfg.providers.selected = Some("zai".into());
        let zai_sel = build_tray_state(&store, &cfg, now);
        assert_eq!(zai_sel.active_provider.as_deref(), Some("zai"));
        assert_eq!(zai_sel.selected_provider.as_deref(), Some("zai"));
        assert_eq!(zai_sel.left, Some(96));

        // Selecting a specific window on antigravity updates its top-bar metric (Gemini 5-hour = 97%).
        cfg.providers.selected = Some("antigravity".into());
        cfg.providers
            .tray_window
            .insert("antigravity".into(), "Gemini 5-hour".into());
        let ag_5h = build_tray_state(&store, &cfg, now);
        assert_eq!(ag_5h.active_provider.as_deref(), Some("antigravity"));
        assert_eq!(ag_5h.left, Some(97));
    }
}
