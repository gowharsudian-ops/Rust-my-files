mod cloud;
mod fsops;

use cloud::{CloudService, PRESETS};
use fsops::{Item, Kind, SortOrder, StorageCategory, StorageReport, FORMAT_OPTIONS};
use macroquad::prelude::*;
use std::{
    fs,
    path::{Path, PathBuf},
    sync::mpsc::{self, Receiver, TryRecvError},
    thread,
};

const BG: Color = Color::from_rgba(0, 0, 0, 255);
const PANEL: Color = Color::from_rgba(24, 24, 26, 255);
const CARD: Color = Color::from_rgba(28, 28, 30, 255);
const BTN: Color = Color::from_rgba(37, 37, 40, 255);
const BTN_HOVER: Color = Color::from_rgba(62, 62, 68, 255);
const SELECTED_ROW: Color = Color::from_rgba(48, 57, 68, 255);
const DIVIDER: Color = Color::from_rgba(52, 52, 57, 255);
const TEXT: Color = Color::from_rgba(245, 245, 247, 255);
const MUTED: Color = Color::from_rgba(160, 160, 164, 255);
const ACCENT: Color = Color::from_rgba(75, 145, 220, 255);
const DANGER: Color = Color::from_rgba(232, 96, 90, 255);
const FOLDER_GOLD: Color = Color::from_rgba(222, 174, 53, 255);
const CAT_RECENT: Color = Color::from_rgba(195, 195, 199, 255);
const CAT_IMAGES: Color = Color::from_rgba(218, 93, 139, 255);
const CAT_VIDEOS: Color = Color::from_rgba(151, 76, 218, 255);
const CAT_AUDIO: Color = Color::from_rgba(128, 112, 222, 255);
const CAT_DOCS: Color = Color::from_rgba(224, 157, 75, 255);
const CAT_DOWNLOADS: Color = Color::from_rgba(92, 190, 170, 255);
const CAT_ARCHIVES: Color = Color::from_rgba(87, 196, 102, 255);
const CAT_APKS: Color = Color::from_rgba(137, 205, 51, 255);
const SYS_CYAN: Color = Color::from_rgba(66, 190, 216, 255);

#[derive(Clone, PartialEq)]
enum Page {
    Home,
    Recent,
    Images,
    Videos,
    Audio,
    Documents,
    Downloads,
    Archives,
    Apks,
    Internal,
    SdCard,
    OneDrive,
    GoogleDrive,
    CustomCloud(String),
    ManageStorage,
}

#[derive(Clone, PartialEq)]
enum Dialog {
    None,
    Rename,
    NewFolder,
    CreateFile,
    Delete,
    Settings,
    AddCloud,
    Trash,
    Duplicates,
    LargeFiles { show_all: bool },
}

fn page_label<'a>(p: &Page, clouds: &'a [CloudService]) -> &'a str {
    match p {
        Page::Home => "My Files",
        Page::Recent => "Recent files",
        Page::Images => "Images",
        Page::Videos => "Videos",
        Page::Audio => "Audio files",
        Page::Documents => "Documents",
        Page::Downloads => "Downloads",
        Page::Archives => "Compressed files",
        Page::Apks => "Installation files",
        Page::Internal => "Internal storage",
        Page::SdCard => "SD card",
        Page::OneDrive => "OneDrive",
        Page::GoogleDrive => "Google Drive",
        Page::CustomCloud(id) => clouds
            .iter()
            .find(|c| &c.id == id)
            .map(|c| c.name.as_str())
            .unwrap_or("Cloud storage"),
        Page::ManageStorage => "Manage storage",
    }
}

fn page_kind(p: &Page) -> Kind {
    match p {
        Page::Images => Kind::Images,
        Page::Videos => Kind::Videos,
        Page::Audio => Kind::Audio,
        Page::Documents => Kind::Documents,
        Page::Archives => Kind::Archives,
        Page::Apks => Kind::Apks,
        _ => Kind::Any,
    }
}

fn is_listing(p: &Page) -> bool {
    !matches!(
        p,
        Page::Home
            | Page::SdCard
            | Page::OneDrive
            | Page::GoogleDrive
            | Page::CustomCloud(_)
            | Page::ManageStorage
    )
}

fn category_color(cat: StorageCategory) -> Color {
    match cat {
        StorageCategory::Documents => CAT_DOCS,
        StorageCategory::Images => CAT_IMAGES,
        StorageCategory::Videos => CAT_VIDEOS,
        StorageCategory::Archives => CAT_ARCHIVES,
        StorageCategory::Audio => CAT_AUDIO,
        StorageCategory::Apks => CAT_APKS,
        StorageCategory::Other => ACCENT,
        StorageCategory::SystemAndApps => SYS_CYAN,
    }
}

fn load_async(page: Page, current: PathBuf, include_android: bool) -> Receiver<Vec<Item>> {
    let (tx, rx) = mpsc::channel();
    thread::spawn(move || {
        let root = Path::new(fsops::ROOT);
        let items = match page {
            Page::Internal => fsops::list_dir(&current),
            Page::Recent => {
                let mut v = fsops::scan(root, Kind::Any, 20_000, include_android);
                fsops::sort_newest(&mut v);
                v.truncate(100);
                v
            }
            Page::Downloads => {
                let mut v = fsops::scan(&root.join("Download"), Kind::Any, 5_000, false);
                fsops::sort_newest(&mut v);
                v
            }
            _ => {
                let mut v = fsops::scan(root, page_kind(&page), 20_000, include_android);
                fsops::sort_newest(&mut v);
                v
            }
        };
        let _ = tx.send(items);
    });
    rx
}

fn analyze_async(root: PathBuf, include_android: bool) -> Receiver<StorageReport> {
    let (tx, rx) = mpsc::channel();
    thread::spawn(move || {
        let report = fsops::analyze_storage(&root, include_android);
        let _ = tx.send(report);
    });
    rx
}

fn draw_round_rect(x: f32, y: f32, w: f32, h: f32, radius: f32, color: Color) {
    if w <= 0.0 || h <= 0.0 {
        return;
    }
    let r = radius.min(w * 0.5).min(h * 0.5);
    if r <= 0.5 {
        draw_rectangle(x, y, w, h, color);
        return;
    }
    draw_rectangle(x + r, y, w - 2.0 * r, h, color);
    draw_rectangle(x, y + r, r, h - 2.0 * r, color);
    draw_rectangle(x + w - r, y + r, r, h - 2.0 * r, color);
    draw_circle(x + r, y + r, r, color);
    draw_circle(x + w - r, y + r, r, color);
    draw_circle(x + r, y + h - r, r, color);
    draw_circle(x + w - r, y + h - r, r, color);
}

fn draw_dotted_line(x1: f32, x2: f32, y: f32, color: Color, s: f32) {
    let step = 7.0 * s;
    let r = 0.9 * s;
    let mut x = x1;
    while x < x2 {
        draw_circle(x, y, r, color);
        x += step;
    }
}

fn draw_icon(kind: usize, x: f32, y: f32, c: Color, s: f32) {
    let cx = x + 11.0 * s;
    let cy = y + 11.0 * s;
    match kind {
        0 => {
            draw_circle_lines(cx, cy, 9.0 * s, 1.8 * s, c);
            draw_line(cx, cy, cx, cy - 5.0 * s, 1.8 * s, c);
            draw_line(cx, cy, cx + 4.0 * s, cy + 2.0 * s, 1.8 * s, c);
        }
        1 => {
            draw_rectangle_lines(x + 2.0 * s, y + 3.0 * s, 18.0 * s, 16.0 * s, 1.8 * s, c);
            draw_circle(cx - 4.0 * s, cy - 3.0 * s, 2.0 * s, c);
            draw_line(x + 4.0 * s, y + 17.0 * s, x + 10.0 * s, y + 11.0 * s, 1.8 * s, c);
        }
        2 => {
            draw_rectangle_lines(x + 2.0 * s, y + 3.0 * s, 18.0 * s, 16.0 * s, 1.8 * s, c);
            draw_triangle(
                vec2(x + 9.0 * s, y + 7.0 * s),
                vec2(x + 9.0 * s, y + 16.0 * s),
                vec2(x + 16.0 * s, y + 11.5 * s),
                c,
            );
        }
        3 => {
            draw_line(x + 5.0 * s, y + 4.0 * s, x + 5.0 * s, y + 16.0 * s, 2.0 * s, c);
            draw_line(x + 5.0 * s, y + 4.0 * s, x + 16.0 * s, y + 2.0 * s, 2.0 * s, c);
            draw_circle(x + 3.0 * s, y + 17.0 * s, 3.0 * s, c);
        }
        4 => {
            draw_rectangle_lines(x + 4.0 * s, y + 2.0 * s, 14.0 * s, 19.0 * s, 1.8 * s, c);
            draw_line(x + 7.0 * s, y + 9.0 * s, x + 15.0 * s, y + 9.0 * s, 1.4 * s, c);
        }
        5 => {
            draw_line(cx, y + 2.0 * s, cx, y + 17.0 * s, 1.8 * s, c);
            draw_line(x + 6.0 * s, y + 11.0 * s, cx, y + 17.0 * s, 1.8 * s, c);
            draw_line(cx, y + 17.0 * s, x + 16.0 * s, y + 11.0 * s, 1.8 * s, c);
            draw_line(x + 3.0 * s, y + 20.0 * s, x + 19.0 * s, y + 20.0 * s, 1.8 * s, c);
        }
        6 => draw_text("APK", x - 2.0 * s, y + 16.0 * s, (12.5 * s).max(10.0), c),
        7 => draw_rectangle_lines(x + 5.0 * s, y + 1.0 * s, 13.0 * s, 21.0 * s, 1.7 * s, c),
        8 => draw_rectangle_lines(x + 3.0 * s, y + 3.0 * s, 17.0 * s, 17.0 * s, 1.7 * s, c),
        9 => {
            // Cloud icon
            draw_circle(x + 8.0 * s, y + 13.0 * s, 5.0 * s, c);
            draw_circle(x + 13.5 * s, y + 10.5 * s, 6.0 * s, c);
            draw_circle(x + 17.5 * s, y + 14.0 * s, 4.0 * s, c);
            draw_rectangle(x + 7.5 * s, y + 13.0 * s, 10.5 * s, 5.0 * s, c);
        }
        10 => {
            // Archive / zip box
            draw_rectangle_lines(x + 2.0 * s, y + 4.0 * s, 18.0 * s, 15.0 * s, 1.8 * s, c);
            draw_line(cx, y + 4.0 * s, cx, y + 19.0 * s, 1.8 * s, c);
            draw_line(x + 2.0 * s, y + 9.0 * s, x + 20.0 * s, y + 9.0 * s, 1.4 * s, c);
        }
        11 => {
            // Data usage ring
            draw_circle_lines(cx, cy, 9.0 * s, 2.4 * s, c);
            draw_line(cx, cy, cx + 6.5 * s, cy - 5.5 * s, 1.8 * s, c);
        }
        12 => {
            // Plus icon
            draw_line(cx, y + 4.0 * s, cx, y + 18.0 * s, 2.0 * s, c);
            draw_line(x + 4.0 * s, cy, x + 18.0 * s, cy, 2.0 * s, c);
        }
        13 => {
            // Google Drive triangle
            draw_triangle(
                vec2(x + 11.0 * s, y + 2.0 * s),
                vec2(x + 2.0 * s, y + 18.0 * s),
                vec2(x + 8.0 * s, y + 18.0 * s),
                Color::from_rgba(15, 157, 88, 255),
            );
            draw_triangle(
                vec2(x + 11.0 * s, y + 2.0 * s),
                vec2(x + 16.0 * s, y + 13.0 * s),
                vec2(x + 20.0 * s, y + 18.0 * s),
                Color::from_rgba(251, 188, 5, 255),
            );
            draw_rectangle(x + 5.0 * s, y + 14.0 * s, 14.0 * s, 5.0 * s, Color::from_rgba(66, 133, 244, 255));
        }
        14 => {
            // Trash can
            draw_line(x + 4.0 * s, y + 5.0 * s, x + 18.0 * s, y + 5.0 * s, 1.8 * s, c);
            draw_rectangle_lines(x + 6.0 * s, y + 5.0 * s, 10.0 * s, 14.0 * s, 1.6 * s, c);
            draw_line(x + 9.0 * s, y + 2.0 * s, x + 13.0 * s, y + 2.0 * s, 1.8 * s, c);
        }
        _ => {
            draw_rectangle_lines(x + 3.0 * s, y + 4.0 * s, 16.0 * s, 14.0 * s, 1.8 * s, c);
        }
    }
}

fn button(text: &str, x: f32, y: f32, w: f32, s: f32, enabled: bool, bg_override: Option<Color>) -> bool {
    let (mx, my) = mouse_position();
    let h = 36.0 * s;
    let hit = mx >= x && mx <= x + w && my >= y && my <= y + h;
    let bg = if let Some(c) = bg_override {
        c
    } else if hit && enabled {
        BTN_HOVER
    } else {
        BTN
    };
    draw_round_rect(x, y, w, h, 9.0 * s, bg);
    draw_text(
        text,
        x + 11.0 * s,
        y + 23.0 * s,
        (15.5 * s).max(11.0),
        if enabled { TEXT } else { Color::from_rgba(95, 95, 100, 255) },
    );
    hit && enabled && is_mouse_button_pressed(MouseButton::Left)
}

fn draw_side_row(
    title: &str,
    sub: Option<&str>,
    y: f32,
    icon: usize,
    c: Color,
    s: f32,
    w: f32,
    selected: bool,
    active: bool,
) -> bool {
    let h = if sub.is_some() { 58.0 * s } else { 48.0 * s };
    let (mx, my) = mouse_position();
    if selected {
        draw_round_rect(10.0 * s, y, w - 20.0 * s, h, 12.0 * s, SELECTED_ROW);
    }
    draw_icon(icon, 28.0 * s, y + if sub.is_some() { 15.0 * s } else { 13.0 * s }, c, s);
    draw_text(
        title,
        70.0 * s,
        y + if sub.is_some() { 26.0 * s } else { 30.0 * s },
        (19.0 * s).max(13.0),
        TEXT,
    );
    if let Some(t) = sub {
        draw_text(t, 70.0 * s, y + 46.0 * s, (13.5 * s).max(10.0), MUTED);
    }
    active && mx < w && my >= y && my < y + h && is_mouse_button_pressed(MouseButton::Left)
}

#[macroquad::main("My Files")]
async fn main() {
    let root = PathBuf::from(fsops::ROOT);
    let mut page = Page::Home;
    let mut current = root.clone();
    let mut selected: Option<PathBuf> = None;
    let mut clipboard: Option<(PathBuf, bool)> = None;
    let mut dialog = Dialog::None;
    let mut input = String::new();
    let mut input_content = String::new();
    let mut format_idx: usize = 0;
    let mut custom_ext = String::new();
    let mut use_custom_ext = false;
    let mut editing_custom_ext = false;
    let mut status = String::new();
    let mut status_at = 0.0f64;

    let mut sidebar = true;
    let mut internal_expanded = false;
    let mut include_android = false;
    let mut sort_order = SortOrder::NameAsc;
    let mut search_open = false;
    let mut search = String::new();
    let mut scroll = 0.0f32;
    let mut side_scroll = 0.0f32;
    let mut last_tap = 0.0f64;
    let mut last_path = PathBuf::new();

    // Custom cloud providers (TeraBox, Dropbox, MEGA, etc.)
    let mut clouds: Vec<CloudService> = cloud::load_custom_clouds(&root);
    let mut cloud_preset_idx: Option<usize> = Some(0);
    let mut cloud_name = PRESETS[0].name.to_string();
    let mut cloud_pkg = PRESETS[0].package_name.to_string();
    let mut cloud_url = PRESETS[0].web_url.to_string();
    let mut cloud_color = PRESETS[0].color_rgb;

    // Async listing state
    let mut items: Vec<Item> = Vec::new();
    let mut rx: Option<Receiver<Vec<Item>>> = None;
    let mut loading = false;
    let mut dirty = false;
    let mut loaded_key: Option<(Page, PathBuf, bool)> = None;

    // Async storage analysis state
    let mut report: Option<StorageReport> = None;
    let mut report_rx: Option<Receiver<StorageReport>> = None;
    let mut show_more_cats = false;
    let mut spotlight_dismissed = false;
    let mut hero_page: usize = 0;

    // Touch drag scroll state
    let mut press_active = false;
    let mut dragging = false;
    let mut press_y = 0.0f32;
    let mut last_y = 0.0f32;

    macro_rules! say {
        ($($a:tt)*) => {{
            status = format!($($a)*);
            status_at = get_time();
        }};
    }

    loop {
        let sw = screen_width();
        let sh = screen_height();
        let s = (sw / 1360.0).clamp(0.68, 1.05);
        let side_w = if sidebar { (sw * 0.265).clamp(240.0, 340.0) } else { 0.0 };
        let was_modal = dialog != Dialog::None;
        let (mx, my) = mouse_position();

        // Poll async storage report
        if let Some(r) = &report_rx {
            match r.try_recv() {
                Ok(val) => {
                    report = Some(val);
                    report_rx = None;
                }
                Err(TryRecvError::Disconnected) => {
                    report_rx = None;
                }
                Err(TryRecvError::Empty) => {}
            }
        }

        clear_background(BG);

        // ---------------- LEFT SIDEBAR ----------------
        let mut next_page: Option<Page> = None;
        let mut open_dialog: Option<Dialog> = None;

        if sidebar {
            draw_round_rect(0.0, 6.0 * s, side_w, sh - 12.0 * s, 20.0 * s, PANEL);
            let (_, wy) = mouse_wheel();
            if mx < side_w && wy != 0.0 && !was_modal {
                side_scroll = (side_scroll - wy * 28.0 * s).clamp(0.0, 260.0 * s);
            }

            // Hamburger menu & Settings gear
            for i in 0..3 {
                draw_line(
                    26.0 * s,
                    (28.0 + i as f32 * 6.5) * s,
                    44.0 * s,
                    (28.0 + i as f32 * 6.5) * s,
                    1.8 * s,
                    TEXT,
                );
            }
            if !was_modal && is_mouse_button_pressed(MouseButton::Left) && mx < 70.0 * s && my < 60.0 * s {
                next_page = Some(Page::Home);
            }

            let gx = side_w - 38.0 * s;
            draw_circle_lines(gx, 34.0 * s, 8.0 * s, 1.8 * s, MUTED);
            draw_circle_lines(gx, 34.0 * s, 3.0 * s, 1.5 * s, MUTED);
            if !was_modal && is_mouse_button_pressed(MouseButton::Left) && mx > side_w - 64.0 * s && mx < side_w && my < 60.0 * s {
                open_dialog = Some(Dialog::Settings);
            }

            let mut y = 72.0 * s - side_scroll;
            if draw_side_row("Recent files", None, y, 0, CAT_RECENT, s, side_w, page == Page::Recent, !was_modal) {
                next_page = Some(Page::Recent);
            }
            y += 50.0 * s;
            draw_dotted_line(22.0 * s, side_w - 18.0 * s, y, DIVIDER, s);
            y += 10.0 * s;

            let cats = [
                (Page::Images, "Images", 1, CAT_IMAGES),
                (Page::Videos, "Videos", 2, CAT_VIDEOS),
                (Page::Audio, "Audio files", 3, CAT_AUDIO),
                (Page::Documents, "Documents", 4, CAT_DOCS),
                (Page::Downloads, "Downloads", 5, CAT_DOWNLOADS),
                (Page::Archives, "Compressed files", 10, CAT_ARCHIVES),
                (Page::Apks, "Installation files", 6, CAT_APKS),
            ];
            for (p, title, ic, col) in cats {
                if draw_side_row(title, None, y, ic, col, s, side_w, page == p, !was_modal) {
                    next_page = Some(p);
                }
                y += 48.0 * s;
            }
            draw_dotted_line(22.0 * s, side_w - 18.0 * s, y + 4.0 * s, DIVIDER, s);
            y += 14.0 * s;

            let int_sub = report
                .as_ref()
                .map(|r| format!("{} / {}", fsops::human_size(r.disk.used_bytes), fsops::human_size(r.disk.total_bytes)))
                .unwrap_or_else(|| "Browse device files".to_string());
            let chev_x = 12.0 * s;
            draw_text(if internal_expanded { "v" } else { ">" }, chev_x, y + 29.0 * s, (15.0 * s).max(11.0), MUTED);
            if !was_modal && is_mouse_button_pressed(MouseButton::Left) && mx < 28.0 * s && my >= y && my < y + 58.0 * s {
                internal_expanded = !internal_expanded;
            }
            if draw_side_row("Internal storage", Some(&int_sub), y, 7, MUTED, s, side_w, page == Page::Internal, !was_modal) {
                current = root.clone();
                next_page = Some(Page::Internal);
            }
            y += 60.0 * s;
            if internal_expanded {
                if draw_side_row("  Android folder", None, y, 15, FOLDER_GOLD, s, side_w, false, !was_modal) {
                    current = root.join("Android");
                    next_page = Some(Page::Internal);
                }
                y += 44.0 * s;
            }

            if draw_side_row("SD card", Some("Check device"), y, 8, MUTED, s, side_w, page == Page::SdCard, !was_modal) {
                next_page = Some(Page::SdCard);
            }
            y += 62.0 * s;

            // Cloud storage header with + icon
            draw_text("Cloud storage", 22.0 * s, y + 20.0 * s, (13.5 * s).max(10.0), MUTED);
            let plus_x = side_w - 42.0 * s;
            draw_icon(12, plus_x, y + 2.0 * s, MUTED, s * 0.9);
            if !was_modal && is_mouse_button_pressed(MouseButton::Left) && mx > side_w - 58.0 * s && mx < side_w && my >= y - 4.0 * s && my <= y + 30.0 * s {
                open_dialog = Some(Dialog::AddCloud);
            }
            y += 30.0 * s;

            if draw_side_row("OneDrive", Some("Browse or link"), y, 9, Color::from_rgba(0, 120, 212, 255), s, side_w, page == Page::OneDrive, !was_modal) {
                next_page = Some(Page::OneDrive);
            }
            y += 60.0 * s;
            if draw_side_row("Google Drive", Some("Browse or link"), y, 13, ACCENT, s, side_w, page == Page::GoogleDrive, !was_modal) {
                next_page = Some(Page::GoogleDrive);
            }
            y += 60.0 * s;

            for c in &clouds {
                let col = Color::from_rgba(c.color_rgb[0], c.color_rgb[1], c.color_rgb[2], 255);
                let target = Page::CustomCloud(c.id.clone());
                if draw_side_row(&c.name, Some("Cloud provider"), y, 9, col, s, side_w, page == target, !was_modal) {
                    next_page = Some(target);
                }
                y += 60.0 * s;
            }

            if draw_side_row("Add cloud storage", Some("TeraBox, Dropbox, MEGA"), y, 12, ACCENT, s, side_w, false, !was_modal) {
                open_dialog = Some(Dialog::AddCloud);
            }
            y += 60.0 * s;
            draw_dotted_line(22.0 * s, side_w - 18.0 * s, y, DIVIDER, s);
            y += 10.0 * s;

            let free_sub = report
                .as_ref()
                .map(|r| format!("{} free", fsops::human_size(r.disk.available_bytes)))
                .unwrap_or_else(|| "Disk usage breakdown".to_string());
            if draw_side_row("Manage storage", Some(&free_sub), y, 11, ACCENT, s, side_w, page == Page::ManageStorage, !was_modal) {
                next_page = Some(Page::ManageStorage);
                if report_rx.is_none() {
                    report_rx = Some(analyze_async(root.clone(), include_android));
                }
            }
        }

        if let Some(np) = next_page {
            page = np;
            selected = None;
            scroll = 0.0;
            search.clear();
            search_open = false;
            if page == Page::ManageStorage && report.is_none() && report_rx.is_none() {
                report_rx = Some(analyze_async(root.clone(), include_android));
            }
        }
        if let Some(d) = open_dialog {
            dialog = d;
        }

        // ---------------- RIGHT MAIN PANE ----------------
        let mx0 = if sidebar { side_w + 2.0 * s } else { 0.0 };
        let mw = sw - mx0;

        if page == Page::ManageStorage {
            // Header: < Manage storage   Rescan
            if !was_modal && is_mouse_button_pressed(MouseButton::Left) && mx >= mx0 && mx < mx0 + 60.0 * s && my < 82.0 * s {
                page = Page::Home;
            }
            draw_text("<", mx0 + 22.0 * s, 54.0 * s, (28.0 * s).max(18.0), TEXT);
            draw_text("Manage storage", mx0 + 54.0 * s, 54.0 * s, (27.0 * s).max(18.0), TEXT);
            if button("Rescan", sw - 110.0 * s, 26.0 * s, 86.0 * s, s, !was_modal && report_rx.is_none(), None) {
                spotlight_dismissed = false;
                report_rx = Some(analyze_async(root.clone(), include_android));
            }

            if let Some(rep) = report.clone() {
                let pad_x = mx0 + 36.0 * s;
                let content_w = (mw - 72.0 * s).max(200.0);
                let total = rep.disk.total_bytes.max(1);
                let used_pct = ((rep.disk.used_bytes as f64 / total as f64) * 100.0).round() as u32;

                let mut cy = 104.0 * s;
                // Hero row: % used + thick rounded pill stacked bar
                if hero_page == 0 {
                    draw_text(&format!("{}%", used_pct), pad_x, cy + 32.0 * s, (40.0 * s).max(24.0), TEXT);
                    draw_text("used", pad_x + 96.0 * s, cy + 32.0 * s, (18.0 * s).max(12.0), MUTED);

                    let bar_x = pad_x + content_w * 0.34;
                    let bar_w = content_w * 0.66;
                    let bar_h = 24.0 * s;
                    let bar_y = cy + 8.0 * s;
                    draw_round_rect(bar_x, bar_y, bar_w, bar_h, bar_h * 0.5, Color::from_rgba(55, 55, 60, 255));

                    let bar_order = [
                        StorageCategory::SystemAndApps,
                        StorageCategory::Videos,
                        StorageCategory::Other,
                        StorageCategory::Images,
                        StorageCategory::Documents,
                        StorageCategory::Archives,
                        StorageCategory::Audio,
                        StorageCategory::Apks,
                    ];
                    let mut sx = bar_x;
                    for cat in bar_order {
                        if let Some(st) = rep.categories.iter().find(|c| c.category == cat && c.bytes > 0) {
                            let seg_w = ((st.bytes as f64 / total as f64) * bar_w as f64) as f32;
                            let clamped = seg_w.min(bar_x + bar_w - sx);
                            if clamped > 2.0 {
                                draw_round_rect(sx, bar_y, clamped, bar_h, (bar_h * 0.5).min(clamped * 0.5), category_color(cat));
                                sx += clamped;
                            }
                        }
                    }

                    cy += 64.0 * s;
                    let shown_cats: Vec<_> = if show_more_cats {
                        rep.categories.clone()
                    } else {
                        [
                            StorageCategory::Documents,
                            StorageCategory::Images,
                            StorageCategory::Videos,
                            StorageCategory::Archives,
                        ]
                        .iter()
                        .filter_map(|t| rep.categories.iter().find(|c| c.category == *t).cloned())
                        .collect()
                    };

                    let col_w = (content_w - 44.0 * s) * 0.5;
                    for (i, st) in shown_cats.iter().enumerate() {
                        let col = i % 2;
                        let row = i / 2;
                        let rx_x = pad_x + col as f32 * (col_w + 44.0 * s);
                        let ry_y = cy + row as f32 * 36.0 * s;
                        draw_circle(rx_x + 6.0 * s, ry_y + 12.0 * s, 4.5 * s, category_color(st.category));
                        draw_text(st.category.label(), rx_x + 20.0 * s, ry_y + 18.0 * s, (18.0 * s).max(12.0), TEXT);
                        let size_s = format!("{} >", fsops::human_size_analysis(st.bytes));
                        let tw = measure_text(&size_s, None, (16.0 * s).max(11.0) as u16, 1.0).width;
                        draw_text(&size_s, rx_x + col_w - tw, ry_y + 18.0 * s, (16.0 * s).max(11.0), MUTED);
                        if !was_modal
                            && is_mouse_button_pressed(MouseButton::Left)
                            && mx >= rx_x
                            && mx <= rx_x + col_w
                            && my >= ry_y
                            && my <= ry_y + 32.0 * s
                        {
                            match st.category {
                                StorageCategory::Documents => page = Page::Documents,
                                StorageCategory::Images => page = Page::Images,
                                StorageCategory::Videos => page = Page::Videos,
                                StorageCategory::Archives => page = Page::Archives,
                                StorageCategory::Audio => page = Page::Audio,
                                StorageCategory::Apks => page = Page::Apks,
                                _ => {}
                            }
                        }
                    }
                    let rows = (shown_cats.len() + 1) / 2;
                    cy += rows as f32 * 36.0 * s + 10.0 * s;

                    let more_lbl = if show_more_cats { "Show less" } else { "Show more" };
                    if button(more_lbl, pad_x + content_w - 110.0 * s, cy, 110.0 * s, s, !was_modal, Some(BG)) {
                        show_more_cats = !show_more_cats;
                    }
                    cy += 42.0 * s;
                } else if hero_page == 1 {
                    draw_text(
                        &format!("{} user files indexed ({})", rep.scanned_count, fsops::human_size_analysis(rep.scanned_bytes)),
                        pad_x,
                        cy + 40.0 * s,
                        (24.0 * s).max(16.0),
                        TEXT,
                    );
                    cy += 116.0 * s;
                } else {
                    draw_text(
                        &format!("{} free of {} total", fsops::human_size_analysis(rep.disk.available_bytes), fsops::human_size_analysis(rep.disk.total_bytes)),
                        pad_x,
                        cy + 40.0 * s,
                        (24.0 * s).max(16.0),
                        TEXT,
                    );
                    cy += 116.0 * s;
                }

                // Centered 3-dot pager
                let dot_cx = pad_x + content_w * 0.5;
                for i in 0..3 {
                    let dx = dot_cx + (i as f32 - 1.0) * 20.0 * s;
                    let col = if i == hero_page { TEXT } else { MUTED };
                    draw_circle(dx, cy, 4.0 * s, col);
                    if !was_modal
                        && is_mouse_button_pressed(MouseButton::Left)
                        && (mx - dx).abs() < 10.0 * s
                        && (my - cy).abs() < 12.0 * s
                    {
                        hero_page = i;
                    }
                }
                cy += 24.0 * s;

                // Top 3 biggest files spotlight card
                if !spotlight_dismissed {
                    let card_h = 108.0 * s;
                    draw_round_rect(pad_x, cy, content_w, card_h, 22.0 * s, CARD);
                    draw_text(
                        if rep.largest_files.is_empty() { "Inspect large files" } else { "Top 3 biggest files" },
                        pad_x + 22.0 * s,
                        cy + 32.0 * s,
                        (17.0 * s).max(12.0),
                        MUTED,
                    );
                    let mut fx = pad_x + 22.0 * s;
                    for f in rep.largest_files.iter().take(3) {
                        let cat = fsops::categorize_file(&f.path);
                        draw_round_rect(fx, cy + 52.0 * s, 30.0 * s, 30.0 * s, 8.0 * s, category_color(cat));
                        let short: String = f.name.chars().take(12).collect();
                        draw_text(&short, fx + 38.0 * s, cy + 72.0 * s, (15.0 * s).max(11.0), TEXT);
                        fx += 165.0 * s;
                    }
                    if button("Not now", pad_x + content_w - 196.0 * s, cy + 58.0 * s, 86.0 * s, s, !was_modal, Some(CARD)) {
                        spotlight_dismissed = true;
                    }
                    if button("View all", pad_x + content_w - 98.0 * s, cy + 58.0 * s, 86.0 * s, s, !was_modal, Some(CARD)) {
                        dialog = Dialog::LargeFiles { show_all: true };
                    }
                    cy += card_h + 24.0 * s;
                }

                // Cleanup rows matching screenshot
                let cleanup_rows = [
                    (
                        "Trash",
                        "Files sitting in My Files trash".to_string(),
                        if rep.trash_bytes > 0 { fsops::human_size_analysis(rep.trash_bytes) } else { String::new() },
                        14usize,
                        0usize,
                    ),
                    (
                        "Installation packages",
                        format!("{} saved APK installer(s)", rep.apk_count),
                        fsops::human_size_analysis(rep.apk_bytes),
                        6usize,
                        1usize,
                    ),
                    (
                        "Duplicate files",
                        "Files you have multiple copies of".to_string(),
                        fsops::human_size_analysis(rep.duplicate_wasted_bytes),
                        8usize,
                        2usize,
                    ),
                    (
                        "Large files",
                        "Files bigger than 25MB".to_string(),
                        fsops::human_size_analysis(rep.large_over_25mb.iter().map(|f| f.size).sum()),
                        5usize,
                        3usize,
                    ),
                ];

                for (title, sub, trail, ic, action_id) in cleanup_rows {
                    let row_h = 66.0 * s;
                    draw_icon(ic, pad_x + 4.0 * s, cy + 20.0 * s, MUTED, s);
                    draw_text(title, pad_x + 52.0 * s, cy + 28.0 * s, (19.0 * s).max(13.0), TEXT);
                    draw_text(&sub, pad_x + 52.0 * s, cy + 49.0 * s, (14.5 * s).max(11.0), MUTED);
                    if !trail.is_empty() {
                        let tw = measure_text(&trail, None, (16.0 * s).max(11.0) as u16, 1.0).width;
                        draw_text(&trail, pad_x + content_w - tw, cy + 36.0 * s, (16.0 * s).max(11.0), MUTED);
                    }
                    draw_line(pad_x + 52.0 * s, cy + row_h, pad_x + content_w, cy + row_h, 0.8 * s, DIVIDER);
                    if !was_modal
                        && is_mouse_button_pressed(MouseButton::Left)
                        && mx >= pad_x
                        && mx <= pad_x + content_w
                        && my >= cy
                        && my < cy + row_h
                    {
                        match action_id {
                            0 => dialog = Dialog::Trash,
                            1 => page = Page::Apks,
                            2 => dialog = Dialog::Duplicates,
                            _ => dialog = Dialog::LargeFiles { show_all: false },
                        }
                    }
                    cy += row_h;
                }
            } else {
                draw_text("Analyzing disk usage...", mx0 + 40.0 * s, sh * 0.5, (20.0 * s).max(14.0), MUTED);
            }
        } else if is_listing(&page) {
            let search_h = if search_open { 48.0 * s } else { 0.0 };
            let tool_y = 92.0 * s + search_h;
            let path_h = if page == Page::Internal { 26.0 * s } else { 0.0 };
            let top = tool_y + 46.0 * s + path_h;

            let key = (
                page.clone(),
                if page == Page::Internal { current.clone() } else { PathBuf::new() },
                include_android,
            );
            if dirty || loaded_key.as_ref() != Some(&key) {
                items.clear();
                rx = Some(load_async(page.clone(), current.clone(), include_android));
                loading = true;
                loaded_key = Some(key);
                dirty = false;
            }
            if let Some(r) = &rx {
                match r.try_recv() {
                    Ok(mut v) => {
                        fsops::sort_items(&mut v, sort_order);
                        items = v;
                        loading = false;
                        rx = None;
                    }
                    Err(TryRecvError::Disconnected) => {
                        loading = false;
                        rx = None;
                    }
                    Err(TryRecvError::Empty) => {}
                }
            }

            let q = search.to_lowercase();
            let view: Vec<usize> = items
                .iter()
                .enumerate()
                .filter(|(_, i)| q.is_empty() || i.name.to_lowercase().contains(&q))
                .map(|(idx, _)| idx)
                .collect();

            let row_h = 56.0 * s;
            let avail = (sh - top - 12.0 * s).max(0.0);
            let max_scroll = (view.len() as f32 * row_h - avail).max(0.0);
            scroll = scroll.clamp(0.0, max_scroll);
            let (_, wy) = mouse_wheel();
            if mx > mx0 && wy != 0.0 && !was_modal {
                scroll = (scroll - wy * 30.0 * s).clamp(0.0, max_scroll);
            }

            let mut tap: Option<(f32, f32)> = None;
            if !was_modal {
                if is_mouse_button_pressed(MouseButton::Left) {
                    press_active = mx > mx0 && my >= top;
                    dragging = false;
                    press_y = my;
                    last_y = my;
                }
                if press_active && is_mouse_button_down(MouseButton::Left) {
                    if !dragging && (my - press_y).abs() > 12.0 * s {
                        dragging = true;
                    }
                    if dragging {
                        scroll = (scroll - (my - last_y)).clamp(0.0, max_scroll);
                    }
                    last_y = my;
                }
                if is_mouse_button_released(MouseButton::Left) {
                    if press_active && !dragging {
                        tap = Some((mx, my));
                    }
                    press_active = false;
                    dragging = false;
                }
            }

            let first = (scroll / row_h).floor().max(0.0) as usize;
            for (slot, &idx) in view.iter().enumerate().skip(first) {
                let ry = top + slot as f32 * row_h - scroll;
                if ry > sh {
                    break;
                }
                let p = &items[idx];
                let chosen = selected.as_ref() == Some(&p.path);
                if chosen {
                    draw_round_rect(mx0 + 18.0 * s, ry, mw - 36.0 * s, row_h, 12.0 * s, SELECTED_ROW);
                }
                let ic = if p.is_dir { FOLDER_GOLD } else { category_color(fsops::categorize_file(&p.path)) };
                draw_round_rect(mx0 + 30.0 * s, ry + 11.0 * s, 34.0 * s, 34.0 * s, 9.0 * s, Color::new(ic.r, ic.g, ic.b, 0.22));
                draw_rectangle(mx0 + 39.0 * s, ry + 20.0 * s, 16.0 * s, 14.0 * s, ic);
                draw_text(&p.name, mx0 + 78.0 * s, ry + 28.0 * s, (17.5 * s).max(12.0), TEXT);
                let detail = if p.is_dir { "Folder".to_string() } else { fsops::human_size(p.size) };
                draw_text(&detail, mx0 + 78.0 * s, ry + 47.0 * s, (12.5 * s).max(10.0), MUTED);
                draw_line(mx0 + 78.0 * s, ry + row_h, sw - 20.0 * s, ry + row_h, 0.6 * s, DIVIDER);

                if let Some((tx, ty)) = tap {
                    if tx > mx0 && ty >= top && ty >= ry && ty < ry + row_h {
                        if chosen && get_time() - last_tap < 0.45 && last_path == p.path && p.is_dir {
                            current = p.path.clone();
                            page = Page::Internal;
                            selected = None;
                            scroll = 0.0;
                            search.clear();
                        } else {
                            selected = Some(p.path.clone());
                            last_tap = get_time();
                            last_path = p.path.clone();
                        }
                    }
                }
            }

            if view.is_empty() {
                let msg = if loading {
                    "Scanning files..."
                } else if page == Page::Internal && fs::read_dir(&current).is_err() {
                    "Storage unavailable — enable All files access in Android Settings"
                } else {
                    "No matching files"
                };
                draw_text(msg, mx0 + 34.0 * s, top + 40.0 * s, (18.0 * s).max(13.0), MUTED);
            }

            // Cover scrolled items beneath header
            draw_rectangle(mx0, 0.0, mw, top, BG);

            if search_open {
                let sy = 88.0 * s;
                draw_round_rect(mx0 + 30.0 * s, sy, mw - 60.0 * s, 40.0 * s, 12.0 * s, CARD);
                draw_text(&format!("Search: {}_", search), mx0 + 44.0 * s, sy + 26.0 * s, (16.0 * s).max(12.0), TEXT);
                if !was_modal {
                    if let Some(c) = get_char_pressed() {
                        if !c.is_control() {
                            search.push(c);
                            scroll = 0.0;
                        }
                    }
                    if is_key_pressed(KeyCode::Backspace) {
                        search.pop();
                        scroll = 0.0;
                    }
                    if is_key_pressed(KeyCode::Enter) {
                        search_open = false;
                    }
                }
            }

            let has = selected.is_some();
            let browsing = page == Page::Internal;
            let actions = [
                ("New file", 82.0),
                ("New folder", 96.0),
                ("Analyze", 80.0),
                ("Rename", 76.0),
                ("Delete", 70.0),
                ("Copy", 62.0),
                ("Cut", 52.0),
                ("Paste", 64.0),
            ];
            let mut ax = mx0 + 30.0 * s;
            for (lbl, w) in actions {
                let enabled = !was_modal
                    && match lbl {
                        "Rename" | "Delete" | "Copy" | "Cut" => has,
                        "Paste" => clipboard.is_some() && browsing,
                        "New file" | "New folder" | "Analyze" => browsing,
                        _ => true,
                    };
                if button(lbl, ax, tool_y, w * s, s, enabled, None) {
                    match lbl {
                        "New file" => {
                            input = "untitled".to_string();
                            input_content.clear();
                            use_custom_ext = false;
                            editing_custom_ext = false;
                            format_idx = 0;
                            dialog = Dialog::CreateFile;
                        }
                        "New folder" => {
                            input.clear();
                            dialog = Dialog::NewFolder;
                        }
                        "Analyze" => {
                            page = Page::ManageStorage;
                            report_rx = Some(analyze_async(root.clone(), include_android));
                        }
                        "Rename" => {
                            input = selected.as_ref().map(|p| fsops::file_name(p)).unwrap_or_default();
                            dialog = Dialog::Rename;
                        }
                        "Delete" => dialog = Dialog::Delete,
                        "Copy" | "Cut" => {
                            if let Some(p) = selected.clone() {
                                clipboard = Some((p, lbl == "Cut"));
                                say!("{} ready — open a folder and tap Paste", lbl);
                            }
                        }
                        "Paste" => {
                            if let Some((src, cut)) = clipboard.clone() {
                                match fsops::paste(&src, &current, cut) {
                                    Ok(d) => {
                                        if cut {
                                            clipboard = None;
                                        }
                                        dirty = true;
                                        say!("Pasted {}", fsops::file_name(&d));
                                    }
                                    Err(e) => say!("Paste failed: {}", e),
                                }
                            }
                        }
                        _ => {}
                    }
                }
                ax += (w + 7.0) * s;
            }

            if page == Page::Internal {
                draw_text(&format!("Path: {}", current.display()), mx0 + 30.0 * s, tool_y + 48.0 * s + 16.0 * s, (14.0 * s).max(10.0), MUTED);
            }

            if !was_modal && is_key_pressed(KeyCode::Escape) {
                if search_open {
                    search_open = false;
                } else if page == Page::Internal && current != root && current.starts_with(&root) {
                    if let Some(parent) = current.parent() {
                        current = parent.to_path_buf();
                        selected = None;
                        scroll = 0.0;
                    }
                } else {
                    page = Page::Home;
                    selected = None;
                    scroll = 0.0;
                }
            }
        } else if page == Page::Home {
            let h = "Select an item from the list on the left.";
            let tw = measure_text(h, None, (22.0 * s).max(14.0) as u16, 1.0).width;
            draw_text(h, mx0 + (mw - tw) * 0.5, sh * 0.54, (22.0 * s).max(14.0), Color::from_rgba(205, 205, 208, 255));
        } else {
            let title = page_label(&page, &clouds).to_string();
            let card_w = (mw - 80.0 * s).min(540.0 * s);
            let cx = mx0 + 40.0 * s;
            let cy = 120.0 * s;
            draw_round_rect(cx, cy, card_w, 160.0 * s, 20.0 * s, CARD);
            draw_text(&title, cx + 22.0 * s, cy + 40.0 * s, (23.0 * s).max(15.0), TEXT);
            let desc = match &page {
                Page::SdCard => "Insert a microSD card or grant folder access from Android Settings.",
                Page::CustomCloud(_) => "Configured cloud provider. Use native Android SAF / provider app on device.",
                _ => "Connect via Android Storage Access Framework or open the provider app.",
            };
            draw_text(desc, cx + 22.0 * s, cy + 74.0 * s, (15.0 * s).max(11.0), MUTED);
            if let Page::CustomCloud(id) = page.clone() {
                if button("Remove provider", cx + 22.0 * s, cy + 106.0 * s, 150.0 * s, s, !was_modal, Some(DANGER)) {
                    clouds.retain(|c| c.id != id);
                    cloud::save_custom_clouds(&root, &clouds);
                    page = Page::Home;
                    say!("Removed cloud provider");
                }
            }
        }

        // Standard top bar for non-ManageStorage pages
        if page != Page::ManageStorage {
            let title = page_label(&page, &clouds).to_string();
            draw_text(&title, mx0 + 36.0 * s, 54.0 * s, (27.0 * s).max(18.0), TEXT);

            if is_listing(&page) {
                let sort_lbl = match sort_order {
                    SortOrder::NameAsc => "Name",
                    SortOrder::NewestFirst => "Newest",
                    SortOrder::LargestFirst => "Size",
                };
                if button(sort_lbl, sw - 188.0 * s, 26.0 * s, 72.0 * s, s, !was_modal, None) {
                    sort_order = match sort_order {
                        SortOrder::NameAsc => SortOrder::NewestFirst,
                        SortOrder::NewestFirst => SortOrder::LargestFirst,
                        SortOrder::LargestFirst => SortOrder::NameAsc,
                    };
                    fsops::sort_items(&mut items, sort_order);
                }
            }

            let bx = sw - 96.0 * s;
            draw_rectangle_lines(bx, 34.0 * s, 18.0 * s, 19.0 * s, 1.7 * s, TEXT);
            draw_line(bx + 9.0 * s, 35.0 * s, bx + 9.0 * s, 52.0 * s, 1.3 * s, TEXT);
            let sx = sw - 42.0 * s;
            draw_circle_lines(sx, 43.0 * s, 8.0 * s, 1.8 * s, TEXT);
            draw_line(sx + 6.0 * s, 49.0 * s, sx + 13.0 * s, 56.0 * s, 1.8 * s, TEXT);
            if !was_modal && is_mouse_button_pressed(MouseButton::Left) && my < 74.0 * s {
                if mx > sw - 62.0 * s {
                    if is_listing(&page) {
                        search_open = !search_open;
                        search.clear();
                        scroll = 0.0;
                    }
                } else if mx > sw - 112.0 * s {
                    sidebar = !sidebar;
                }
            }
        }

        if !status.is_empty() && get_time() - status_at > 4.0 {
            status.clear();
        }
        if !status.is_empty() {
            draw_text(&status, mx0 + 30.0 * s, sh - 20.0 * s, (15.0 * s).max(11.0), ACCENT);
        }

        // ---------------- MODAL DIALOGS ----------------
        if dialog != Dialog::None {
            draw_rectangle(0.0, 0.0, sw, sh, Color::from_rgba(0, 0, 0, 185));
            let dw = (sw * 0.68).min(560.0 * s);
            let dh = match dialog {
                Dialog::CreateFile => 320.0 * s,
                Dialog::AddCloud => 360.0 * s,
                Dialog::Trash | Dialog::Duplicates | Dialog::LargeFiles { .. } => 380.0 * s,
                _ => 210.0 * s,
            };
            let dx = (sw - dw) * 0.5;
            let dy = (sh - dh) * 0.5;
            draw_round_rect(dx, dy, dw, dh, 22.0 * s, Color::from_rgba(34, 34, 38, 255));

            match dialog.clone() {
                Dialog::Rename | Dialog::NewFolder => {
                    let title = if dialog == Dialog::Rename { "Rename item" } else { "Create folder" };
                    draw_text(title, dx + 24.0 * s, dy + 38.0 * s, (22.0 * s).max(15.0), TEXT);
                    draw_round_rect(dx + 22.0 * s, dy + 60.0 * s, dw - 44.0 * s, 44.0 * s, 10.0 * s, PANEL);
                    draw_text(&format!("{}_", input), dx + 34.0 * s, dy + 88.0 * s, (17.0 * s).max(12.0), TEXT);
                    if was_modal {
                        if let Some(c) = get_char_pressed() {
                            if !c.is_control() {
                                input.push(c);
                            }
                        }
                        if is_key_pressed(KeyCode::Backspace) {
                            input.pop();
                        }
                    }
                    if button("Save", dx + dw - 186.0 * s, dy + dh - 56.0 * s, 76.0 * s, s, was_modal, Some(ACCENT)) {
                        if dialog == Dialog::Rename {
                            if let Some(src) = selected.clone() {
                                if fsops::valid_name(&input) {
                                    let dst = src.with_file_name(input.trim());
                                    if dst != src && dst.exists() {
                                        say!("That name already exists");
                                    } else {
                                        match fs::rename(&src, &dst) {
                                            Ok(_) => {
                                                selected = Some(dst);
                                                dirty = true;
                                                say!("Renamed");
                                            }
                                            Err(e) => say!("Rename failed: {}", e),
                                        }
                                    }
                                } else {
                                    say!("Invalid name");
                                }
                            }
                        } else if fsops::valid_name(&input) {
                            match fs::create_dir(current.join(input.trim())) {
                                Ok(_) => {
                                    dirty = true;
                                    say!("Folder created");
                                }
                                Err(e) => say!("Create failed: {}", e),
                            }
                        } else {
                            say!("Invalid folder name");
                        }
                        dialog = Dialog::None;
                    }
                    if button("Cancel", dx + dw - 100.0 * s, dy + dh - 56.0 * s, 78.0 * s, s, was_modal, None) {
                        dialog = Dialog::None;
                    }
                }
                Dialog::CreateFile => {
                    draw_text("Create file — choose format", dx + 24.0 * s, dy + 36.0 * s, (21.0 * s).max(14.0), TEXT);
                    let name_bg = if !editing_custom_ext { SELECTED_ROW } else { PANEL };
                    draw_round_rect(dx + 22.0 * s, dy + 54.0 * s, dw - 44.0 * s, 40.0 * s, 10.0 * s, name_bg);
                    draw_text(
                        &format!("Name: {}{}", input, if !editing_custom_ext { "_" } else { "" }),
                        dx + 34.0 * s,
                        dy + 80.0 * s,
                        (16.0 * s).max(12.0),
                        TEXT,
                    );
                    if was_modal
                        && is_mouse_button_pressed(MouseButton::Left)
                        && mx >= dx + 22.0 * s
                        && mx <= dx + dw - 22.0 * s
                        && my >= dy + 54.0 * s
                        && my <= dy + 94.0 * s
                    {
                        editing_custom_ext = false;
                    }
                    if was_modal {
                        let target = if editing_custom_ext && use_custom_ext {
                            &mut custom_ext
                        } else {
                            &mut input
                        };
                        if let Some(c) = get_char_pressed() {
                            if !c.is_control() {
                                target.push(c);
                            }
                        }
                        if is_key_pressed(KeyCode::Backspace) {
                            target.pop();
                        }
                    }

                    let mut fx = dx + 22.0 * s;
                    let mut fy = dy + 110.0 * s;
                    for (idx, (_, ext)) in FORMAT_OPTIONS.iter().enumerate() {
                        let sel = !use_custom_ext && format_idx == idx;
                        if button(&format!(".{}", ext), fx, fy, 68.0 * s, s, was_modal, if sel { Some(ACCENT) } else { None }) {
                            format_idx = idx;
                            use_custom_ext = false;
                            editing_custom_ext = false;
                        }
                        fx += 75.0 * s;
                        if fx + 68.0 * s > dx + dw - 22.0 * s {
                            fx = dx + 22.0 * s;
                            fy += 44.0 * s;
                        }
                    }
                    if button("Custom", fx, fy, 80.0 * s, s, was_modal, if use_custom_ext { Some(ACCENT) } else { None }) {
                        use_custom_ext = true;
                        editing_custom_ext = true;
                        if custom_ext.is_empty() {
                            custom_ext = "rs".to_string();
                        }
                    }
                    if use_custom_ext {
                        let ext_y = dy + 200.0 * s;
                        let ext_bg = if editing_custom_ext { SELECTED_ROW } else { PANEL };
                        draw_round_rect(dx + 22.0 * s, ext_y, 200.0 * s, 36.0 * s, 9.0 * s, ext_bg);
                        draw_text(
                            &format!("Ext: .{}{}", custom_ext, if editing_custom_ext { "_" } else { "" }),
                            dx + 32.0 * s,
                            ext_y + 23.0 * s,
                            (15.0 * s).max(11.0),
                            TEXT,
                        );
                        if was_modal
                            && is_mouse_button_pressed(MouseButton::Left)
                            && mx >= dx + 22.0 * s
                            && mx <= dx + 222.0 * s
                            && my >= ext_y
                            && my <= ext_y + 36.0 * s
                        {
                            editing_custom_ext = true;
                        }
                    }
                    let chosen_ext = if use_custom_ext { custom_ext.as_str() } else { FORMAT_OPTIONS[format_idx].1 };
                    let preview = fsops::build_file_name_with_ext(&input, chosen_ext);
                    draw_text(&format!("Output: {}", preview), dx + 24.0 * s, dy + dh - 76.0 * s, (15.0 * s).max(11.0), ACCENT);

                    if button("Create", dx + dw - 186.0 * s, dy + dh - 56.0 * s, 80.0 * s, s, was_modal, Some(ACCENT)) {
                        match fsops::create_formatted_file(&current, &input, chosen_ext, &input_content) {
                            Ok(p) => {
                                dirty = true;
                                say!("Saved {}", fsops::file_name(&p));
                            }
                            Err(e) => say!("Save failed: {}", e),
                        }
                        dialog = Dialog::None;
                    }
                    if button("Cancel", dx + dw - 98.0 * s, dy + dh - 56.0 * s, 76.0 * s, s, was_modal, None) {
                        dialog = Dialog::None;
                    }
                }
                Dialog::Delete => {
                    let name = selected.as_ref().map(|p| fsops::file_name(p)).unwrap_or_default();
                    draw_text(&format!("Delete {}?", name), dx + 24.0 * s, dy + 40.0 * s, (21.0 * s).max(14.0), TEXT);
                    draw_text("Move it to Trash or delete permanently.", dx + 24.0 * s, dy + 78.0 * s, (15.5 * s).max(11.0), MUTED);
                    if button("Move to Trash", dx + dw - 306.0 * s, dy + dh - 56.0 * s, 126.0 * s, s, was_modal, None) {
                        if let Some(src) = selected.clone() {
                            match fsops::move_to_trash(&src, &root) {
                                Ok(_) => {
                                    selected = None;
                                    dirty = true;
                                    report = None;
                                    say!("Moved to Trash");
                                }
                                Err(e) => say!("Trash failed: {}", e),
                            }
                        }
                        dialog = Dialog::None;
                    }
                    if button("Delete", dx + dw - 170.0 * s, dy + dh - 56.0 * s, 74.0 * s, s, was_modal, Some(DANGER)) {
                        if let Some(src) = selected.clone() {
                            let res = if src.is_dir() { fs::remove_dir_all(&src) } else { fs::remove_file(&src) };
                            match res {
                                Ok(_) => {
                                    selected = None;
                                    dirty = true;
                                    report = None;
                                    say!("Deleted permanently");
                                }
                                Err(e) => say!("Delete failed: {}", e),
                            }
                        }
                        dialog = Dialog::None;
                    }
                    if button("Cancel", dx + dw - 88.0 * s, dy + dh - 56.0 * s, 72.0 * s, s, was_modal, None) {
                        dialog = Dialog::None;
                    }
                }
                Dialog::Settings => {
                    draw_text("My Files settings", dx + 24.0 * s, dy + 38.0 * s, (22.0 * s).max(15.0), TEXT);
                    let scan_lbl = if include_android { "Include Android/: ON" } else { "Include Android/: OFF" };
                    if button(scan_lbl, dx + 24.0 * s, dy + 68.0 * s, 210.0 * s, s, was_modal, if include_android { Some(ACCENT) } else { None }) {
                        include_android = !include_android;
                        dirty = true;
                    }
                    if button("Open Android/", dx + 24.0 * s, dy + 116.0 * s, 160.0 * s, s, was_modal, None) {
                        current = root.join("Android");
                        page = Page::Internal;
                        dialog = Dialog::None;
                    }
                    if button("Done", dx + dw - 96.0 * s, dy + dh - 56.0 * s, 74.0 * s, s, was_modal, Some(ACCENT)) {
                        dialog = Dialog::None;
                    }
                }
                Dialog::AddCloud => {
                    draw_text("Add cloud storage", dx + 24.0 * s, dy + 36.0 * s, (22.0 * s).max(15.0), TEXT);
                    let mut px = dx + 22.0 * s;
                    let mut py = dy + 56.0 * s;
                    for (idx, preset) in PRESETS.iter().enumerate() {
                        let sel = cloud_preset_idx == Some(idx);
                        if button(preset.name, px, py, 96.0 * s, s, was_modal, if sel { Some(ACCENT) } else { None }) {
                            cloud_preset_idx = Some(idx);
                            cloud_name = preset.name.to_string();
                            cloud_pkg = preset.package_name.to_string();
                            cloud_url = preset.web_url.to_string();
                            cloud_color = preset.color_rgb;
                        }
                        px += 104.0 * s;
                        if px + 96.0 * s > dx + dw - 20.0 * s {
                            px = dx + 22.0 * s;
                            py += 44.0 * s;
                        }
                    }
                    if button("Custom", px, py, 92.0 * s, s, was_modal, if cloud_preset_idx.is_none() { Some(ACCENT) } else { None }) {
                        cloud_preset_idx = None;
                        cloud_name.clear();
                        cloud_pkg.clear();
                        cloud_url.clear();
                        cloud_color = [60, 183, 212];
                    }
                    draw_round_rect(dx + 22.0 * s, dy + 170.0 * s, dw - 44.0 * s, 42.0 * s, 10.0 * s, PANEL);
                    draw_text(&format!("Name: {}_", cloud_name), dx + 34.0 * s, dy + 197.0 * s, (16.0 * s).max(12.0), TEXT);
                    if was_modal {
                        if let Some(c) = get_char_pressed() {
                            if !c.is_control() {
                                cloud_name.push(c);
                            }
                        }
                        if is_key_pressed(KeyCode::Backspace) {
                            cloud_name.pop();
                        }
                    }
                    if !cloud_url.is_empty() {
                        draw_text(&format!("Web: {}", cloud_url), dx + 24.0 * s, dy + 236.0 * s, (13.5 * s).max(10.0), MUTED);
                    }
                    if !cloud_pkg.is_empty() {
                        draw_text(&format!("Package: {}", cloud_pkg), dx + 24.0 * s, dy + 258.0 * s, (13.5 * s).max(10.0), MUTED);
                    }
                    if button("Add", dx + dw - 178.0 * s, dy + dh - 56.0 * s, 72.0 * s, s, was_modal && !cloud_name.trim().is_empty(), Some(ACCENT)) {
                        let svc = cloud::make_custom_cloud(&cloud_name, &cloud_pkg, &cloud_url, cloud_color, clouds.len());
                        let target_id = svc.id.clone();
                        clouds.push(svc);
                        cloud::save_custom_clouds(&root, &clouds);
                        page = Page::CustomCloud(target_id);
                        dialog = Dialog::None;
                        say!("Added {}", cloud_name.trim());
                    }
                    if button("Cancel", dx + dw - 98.0 * s, dy + dh - 56.0 * s, 76.0 * s, s, was_modal, None) {
                        dialog = Dialog::None;
                    }
                }
                Dialog::Trash => {
                    draw_text("Trash", dx + 24.0 * s, dy + 38.0 * s, (22.0 * s).max(15.0), TEXT);
                    if let Some(rep) = &report {
                        if rep.trash_files.is_empty() {
                            draw_text("Trash is empty.", dx + 24.0 * s, dy + 88.0 * s, (16.0 * s).max(12.0), MUTED);
                        } else {
                            let mut ty = dy + 64.0 * s;
                            for f in rep.trash_files.iter().take(6) {
                                draw_text(&format!("{} ({})", f.name, fsops::human_size_analysis(f.size)), dx + 24.0 * s, ty + 20.0 * s, (15.0 * s).max(11.0), TEXT);
                                if button("Restore", dx + dw - 106.0 * s, ty, 82.0 * s, s, was_modal, None) {
                                    let _ = fsops::restore_from_trash(&f.path, &root);
                                    report_rx = Some(analyze_async(root.clone(), include_android));
                                }
                                ty += 42.0 * s;
                            }
                            if button("Empty trash", dx + 24.0 * s, dy + dh - 56.0 * s, 118.0 * s, s, was_modal, Some(DANGER)) {
                                let _ = fsops::empty_trash(&root);
                                report_rx = Some(analyze_async(root.clone(), include_android));
                                dialog = Dialog::None;
                            }
                        }
                    }
                    if button("Close", dx + dw - 96.0 * s, dy + dh - 56.0 * s, 74.0 * s, s, was_modal, None) {
                        dialog = Dialog::None;
                    }
                }
                Dialog::Duplicates => {
                    draw_text("Duplicate files", dx + 24.0 * s, dy + 38.0 * s, (22.0 * s).max(15.0), TEXT);
                    if let Some(rep) = &report {
                        if rep.duplicate_groups.is_empty() {
                            draw_text("No identical duplicate files found.", dx + 24.0 * s, dy + 88.0 * s, (16.0 * s).max(12.0), MUTED);
                        } else {
                            let mut ty = dy + 68.0 * s;
                            for g in rep.duplicate_groups.iter().take(6) {
                                draw_text(
                                    &format!("{} copies x {} ({} wasted)", g.files.len(), fsops::human_size_analysis(g.file_size), fsops::human_size_analysis(g.wasted_bytes())),
                                    dx + 24.0 * s,
                                    ty + 18.0 * s,
                                    (15.0 * s).max(11.0),
                                    TEXT,
                                );
                                ty += 40.0 * s;
                            }
                        }
                    }
                    if button("Done", dx + dw - 96.0 * s, dy + dh - 56.0 * s, 74.0 * s, s, was_modal, Some(ACCENT)) {
                        dialog = Dialog::None;
                    }
                }
                Dialog::LargeFiles { show_all } => {
                    draw_text("Large files", dx + 24.0 * s, dy + 38.0 * s, (22.0 * s).max(15.0), TEXT);
                    if button("> 25 MB", dx + 24.0 * s, dy + 54.0 * s, 88.0 * s, s, was_modal, if !show_all { Some(ACCENT) } else { None }) {
                        dialog = Dialog::LargeFiles { show_all: false };
                    }
                    if button("Top 15", dx + 120.0 * s, dy + 54.0 * s, 80.0 * s, s, was_modal, if show_all { Some(ACCENT) } else { None }) {
                        dialog = Dialog::LargeFiles { show_all: true };
                    }
                    if let Some(rep) = &report {
                        let list = if show_all { &rep.largest_files } else { &rep.large_over_25mb };
                        if list.is_empty() {
                            draw_text("No files match this filter.", dx + 24.0 * s, dy + 126.0 * s, (16.0 * s).max(12.0), MUTED);
                        } else {
                            let mut ty = dy + 104.0 * s;
                            for f in list.iter().take(6) {
                                draw_text(&format!("{} — {}", f.name, fsops::human_size_analysis(f.size)), dx + 24.0 * s, ty + 20.0 * s, (15.0 * s).max(11.0), TEXT);
                                if button("Trash", dx + dw - 96.0 * s, ty, 72.0 * s, s, was_modal, Some(DANGER)) {
                                    let _ = fsops::move_to_trash(&f.path, &root);
                                    report_rx = Some(analyze_async(root.clone(), include_android));
                                }
                                ty += 40.0 * s;
                            }
                        }
                    }
                    if button("Done", dx + dw - 96.0 * s, dy + dh - 56.0 * s, 74.0 * s, s, was_modal, Some(ACCENT)) {
                        dialog = Dialog::None;
                    }
                }
                Dialog::None => {}
            }

            if was_modal && is_key_pressed(KeyCode::Escape) {
                dialog = Dialog::None;
            }
        }

        next_frame().await;
    }
}
