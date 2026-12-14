//! Tray badge (StatusNotifierItem): crisp 64×64 vector provider logo + status dot,
//! paired with GNOME AppIndicator `XAyatanaLabel` ("85%") so the percentage
//! renders in native crisp top-bar typography right beside the icon.

use gtk4 as gtk;

use crate::fmt::{status_color, status_rgba};
use crate::icons::draw_provider_logo;

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum TrayCmd {
    Toggle,
    RefreshAll,
    Quit,
    SelectProvider(Option<String>),
    WatcherOnline,
}

#[derive(Debug, Clone, PartialEq)]
pub struct TrayState {
    pub active_provider: Option<String>,
    pub selected_provider: Option<String>,
    pub left: Option<u8>,
    pub used: Option<f64>,
    pub label_nudge: bool,
    pub tooltip_desc: String,
    /// `(provider_id, display_name, formatted_status)`
    pub summaries: Vec<(String, String, String)>,
}

#[derive(Clone)]
pub struct TrayService {
    pub cmd_tx: std::sync::mpsc::Sender<TrayCmd>,
    pub active_provider: Option<String>,
    pub selected_provider: Option<String>,
    pub left: Option<u8>,
    pub used: Option<f64>,
    pub label_nudge: bool,
    pub tooltip_desc: String,
    pub summaries: Vec<(String, String, String)>,
}

impl ksni::Tray for TrayService {
    fn id(&self) -> String {
        "llm-watch".into()
    }

    fn title(&self) -> String {
        "LLM Watch".into()
    }

    fn x_ayatana_label(&self) -> String {
        let base = match self.left {
            Some(l) => format!("{l}%"),
            None => "–".into(),
        };
        if self.label_nudge {
            format!("{base}\u{200B}")
        } else {
            base
        }
    }

    fn watcher_online(&self) {
        let _ = self.cmd_tx.send(TrayCmd::WatcherOnline);
    }

    fn x_ayatana_label_guide(&self) -> String {
        "100%".into()
    }

    fn tool_tip(&self) -> ksni::ToolTip {
        ksni::ToolTip {
            icon_name: String::new(),
            icon_pixmap: Vec::new(),
            title: "LLM Watch".into(),
            description: if self.tooltip_desc.is_empty() {
                match self.left {
                    Some(l) => format!("Quota: {l}% left"),
                    None => "No live quota data".into(),
                }
            } else {
                self.tooltip_desc.clone()
            },
        }
    }

    fn icon_pixmap(&self) -> Vec<ksni::Icon> {
        vec![render_badge(
            self.active_provider.as_deref(),
            self.left,
            self.used,
        )]
    }

    fn activate(&mut self, _x: i32, _y: i32) {
        let _ = self.cmd_tx.send(TrayCmd::Toggle);
    }

    fn secondary_activate(&mut self, _x: i32, _y: i32) {
        let _ = self.cmd_tx.send(TrayCmd::Toggle);
    }

    fn menu(&self) -> Vec<ksni::MenuItem<Self>> {
        use ksni::menu::StandardItem;
        use ksni::MenuItem::*;
        let mut items: Vec<ksni::MenuItem<Self>> = Vec::new();
        items.push(Standard(StandardItem {
            label: "Open / Hide Overlay".into(),
            activate: Box::new(|s: &mut Self| {
                let _ = s.cmd_tx.send(TrayCmd::Toggle);
            }),
            ..Default::default()
        }));
        items.push(Separator);

        let ov_prefix = if self.selected_provider.is_none() {
            "● "
        } else {
            "  "
        };
        items.push(Standard(StandardItem {
            label: format!("{ov_prefix}Overview (Tightest)"),
            activate: Box::new(|s: &mut Self| {
                let _ = s.cmd_tx.send(TrayCmd::SelectProvider(None));
            }),
            ..Default::default()
        }));

        for (id, name, val) in &self.summaries {
            let selected = self.selected_provider.as_deref() == Some(id.as_str());
            let prefix = if selected { "● " } else { "  " };
            let pid = id.clone();
            items.push(Standard(StandardItem {
                label: format!("{prefix}{name} · {val}"),
                activate: Box::new(move |s: &mut Self| {
                    let _ = s.cmd_tx.send(TrayCmd::SelectProvider(Some(pid.clone())));
                }),
                ..Default::default()
            }));
        }
        items.push(Separator);

        items.push(Standard(StandardItem {
            label: "Refresh all".into(),
            activate: Box::new(|s: &mut Self| {
                let _ = s.cmd_tx.send(TrayCmd::RefreshAll);
            }),
            ..Default::default()
        }));
        items.push(Separator);
        items.push(Standard(StandardItem {
            label: "Quit".into(),
            activate: Box::new(|s: &mut Self| {
                let _ = s.cmd_tx.send(TrayCmd::Quit);
            }),
            ..Default::default()
        }));
        items
    }
}

const BADGE_SIZE: i32 = 64;

/// 64×64 ARGB32 icon: centered white provider vector logo + status dot in the
/// bottom-right corner (never draws tiny unreadable text inside the icon).
pub fn render_badge(
    provider: Option<&str>,
    left: Option<u8>,
    used_of_tightest: Option<f64>,
) -> ksni::Icon {
    use gtk::cairo::Format::ARgb32;

    let size = BADGE_SIZE;
    let surface = gtk::cairo::ImageSurface::create(ARgb32, size, size)
        .expect("badge surface");
    {
        let cr = gtk::cairo::Context::new(&surface).expect("badge context");

        // Provider vector logo centered at ~48px inside 64×64 canvas.
        let logo_id = provider.unwrap_or("meter");
        let logo_size = 48.0;
        let offset = (size as f64 - logo_size) / 2.0;
        let _ = cr.save();
        cr.translate(offset, offset);
        draw_provider_logo(&cr, logo_id, logo_size, 0.94, 0.94, 0.96, 1.0);
        let _ = cr.restore();

        // Status dot in bottom-right corner with dark cutout ring.
        let (r, g, b): (f64, f64, f64) = if left.is_none() && used_of_tightest.is_none() {
            (0.60, 0.60, 0.62)
        } else {
            let used = used_of_tightest.unwrap_or(0.0);
            status_rgba(status_color(used, 80.0, 95.0))
        };
        let cx = size as f64 - 13.0;
        let cy = size as f64 - 13.0;
        cr.set_operator(gtk::cairo::Operator::Clear);
        cr.arc(cx, cy, 11.5, 0.0, 2.0 * std::f64::consts::PI);
        let _ = cr.fill();

        cr.set_operator(gtk::cairo::Operator::Over);
        cr.set_source_rgb(r, g, b);
        cr.arc(cx, cy, 8.5, 0.0, 2.0 * std::f64::consts::PI);
        let _ = cr.fill();
    }

    // Cairo ARGB32 little-endian memory layout is B,G,R,A per pixel;
    // StatusNotifier wants network-order A,R,G,B — reverse each pixel.
    let owned = surface.take_data().expect("surface data");
    let mut data = owned.to_vec();
    for px in data.chunks_exact_mut(4) {
        px.reverse();
    }

    ksni::Icon {
        width: size,
        height: size,
        data,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use ksni::Tray;

    #[test]
    fn badge_dimensions_and_pixels() {
        let icon = render_badge(Some("zai"), Some(85), Some(15.0));
        assert_eq!((icon.width, icon.height), (64, 64));
        assert_eq!(icon.data.len(), 64 * 64 * 4);
        let opaque = icon.data.chunks_exact(4).filter(|p| p[0] > 0).count();
        assert!(opaque >= 300, "logo+dot should cover >=300 px, got {opaque}");
    }

    #[test]
    fn badge_none_state_renders_fallback_and_dot() {
        let icon = render_badge(None, None, None);
        let opaque = icon.data.chunks_exact(4).filter(|p| p[0] > 0).count();
        assert!(opaque >= 200, "fallback+dot should draw, got {opaque}");
    }

    #[test]
    fn ayatana_label_formats_percent_and_empty() {
        let (tx, _rx) = std::sync::mpsc::channel();
        let mut svc = TrayService {
            cmd_tx: tx,
            active_provider: Some("zai".into()),
            selected_provider: Some("zai".into()),
            left: Some(85),
            used: Some(15.0),
            label_nudge: false,
            tooltip_desc: "z.ai / GLM: 85% left".into(),
            summaries: vec![("zai".into(), "z.ai / GLM".into(), "85% left".into())],
        };
        assert_eq!(svc.x_ayatana_label(), "85%");
        svc.label_nudge = true;
        let nudged = svc.x_ayatana_label();
        assert_ne!(nudged, "85%");
        assert_eq!(nudged.trim_end_matches('\u{200B}'), "85%");
        svc.label_nudge = false;
        assert_eq!(svc.x_ayatana_label_guide(), "100%");
        let menu = svc.menu();
        let labels: Vec<String> = menu
            .into_iter()
            .filter_map(|m| match m {
                ksni::MenuItem::Standard(s) => Some(s.label),
                _ => None,
            })
            .collect();
        assert!(labels.iter().any(|l| l == "  Overview (Tightest)"));
        assert!(labels.iter().any(|l| l == "● z.ai / GLM · 85% left"));

        svc.left = None;
        assert_eq!(svc.x_ayatana_label(), "–");
        svc.label_nudge = true;
        let nudged_empty = svc.x_ayatana_label();
        assert_ne!(nudged_empty, "–");
        assert_eq!(nudged_empty.trim_end_matches('\u{200B}'), "–");
    }
}
