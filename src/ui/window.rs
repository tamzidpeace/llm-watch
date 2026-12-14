//! Borderless CodexBar-style overlay window: top icon-above-label tab strip,
//! crossfading Stack body, and compact menu-style footer rows.

use gtk4 as gtk;
use gtk::prelude::*;
use libadwaita as adw;

pub struct OverlayWindowParts {
    pub window: adw::Window,
    pub tab_strip: gtk::FlowBox,
    pub stack: gtk::Stack,
    pub refresh_btn: gtk::Button,
    pub settings_btn: gtk::Button,
    pub quit_btn: gtk::Button,
}

/// Compute a responsive max height for the scrollable overlay body (~72% of the
/// primary monitor height, clamped to 460..780 px) so content fits cleanly on
/// laptops and tall desktops alike.
pub fn responsive_max_body_height() -> i32 {
    let monitor_h = gtk::gdk::Display::default()
        .and_then(|d| d.monitors().item(0))
        .and_then(|obj| obj.downcast::<gtk::gdk::Monitor>().ok())
        .map(|m| m.geometry().height())
        .unwrap_or(900);
    ((f64::from(monitor_h) * 0.72).round() as i32).clamp(460, 780)
}

fn footer_row_button(label: &str, shortcut: &str) -> gtk::Button {
    let row = gtk::Box::builder().spacing(8).build();
    let left = gtk::Label::builder()
        .label(label)
        .halign(gtk::Align::Start)
        .hexpand(true)
        .build();
    let right = gtk::Label::builder()
        .label(shortcut)
        .halign(gtk::Align::End)
        .build();
    right.add_css_class("dim");
    row.append(&left);
    row.append(&right);

    let btn = gtk::Button::builder().child(&row).build();
    btn.add_css_class("flat");
    btn.add_css_class("footer-row");
    btn
}

pub fn build(app: &adw::Application) -> OverlayWindowParts {
    let grip_pill = gtk::Box::builder()
        .halign(gtk::Align::Center)
        .valign(gtk::Align::Center)
        .width_request(44)
        .height_request(4)
        .build();
    grip_pill.add_css_class("drag-grip");

    let grip_row = gtk::Box::builder()
        .orientation(gtk::Orientation::Vertical)
        .hexpand(true)
        .height_request(18)
        .valign(gtk::Align::Center)
        .build();
    grip_row.set_cursor_from_name(Some("grab"));
    grip_row.append(&grip_pill);

    let tab_strip = gtk::FlowBox::builder()
        .homogeneous(true)
        .selection_mode(gtk::SelectionMode::None)
        .min_children_per_line(3)
        .max_children_per_line(4)
        .column_spacing(4)
        .row_spacing(4)
        .activate_on_single_click(false)
        .halign(gtk::Align::Fill)
        .build();
    tab_strip.add_css_class("tab-strip");

    let header_box = gtk::Box::builder()
        .orientation(gtk::Orientation::Vertical)
        .spacing(0)
        .build();
    header_box.append(&grip_row);
    header_box.append(&tab_strip);

    let header_handle = gtk::WindowHandle::builder().child(&header_box).build();

    let top_sep = gtk::Separator::new(gtk::Orientation::Horizontal);
    top_sep.add_css_class("hairline");

    let stack = gtk::Stack::builder()
        .vexpand(true)
        .hexpand(true)
        .vhomogeneous(false)
        .transition_type(gtk::StackTransitionType::Crossfade)
        .transition_duration(120)
        .build();

    let bot_sep = gtk::Separator::new(gtk::Orientation::Horizontal);
    bot_sep.add_css_class("hairline");

    let refresh_btn = footer_row_button("Refresh", "Ctrl+R");
    let settings_btn = footer_row_button("Settings…", "Ctrl+,");
    let quit_btn = footer_row_button("Quit", "Ctrl+Q");

    let footer = gtk::Box::builder()
        .orientation(gtk::Orientation::Vertical)
        .spacing(1)
        .margin_top(4)
        .margin_bottom(6)
        .margin_start(6)
        .margin_end(6)
        .build();
    footer.append(&refresh_btn);
    footer.append(&settings_btn);
    footer.append(&quit_btn);

    let shell = gtk::Box::builder()
        .orientation(gtk::Orientation::Vertical)
        .spacing(0)
        .build();
    shell.add_css_class("overlay-shell");
    shell.append(&header_handle);
    shell.append(&top_sep);
    shell.append(&stack);
    shell.append(&bot_sep);
    shell.append(&footer);

    let window = adw::Window::builder()
        .title("LLM Watch")
        .decorated(false)
        .resizable(true)
        .default_width(368)
        .default_height(-1)
        .content(&shell)
        .build();
    window.set_application(Some(app));
    window.set_icon_name(Some("llm-watch"));

    OverlayWindowParts {
        window,
        tab_strip,
        stack,
        refresh_btn,
        settings_btn,
        quit_btn,
    }
}
