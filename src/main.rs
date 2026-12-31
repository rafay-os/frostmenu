//! FrostMenu: a frosted-glass replacement for the Windows desktop right-click menu.
//! Shift + right-click (or "More options") still opens the normal Windows menu.
#![windows_subsystem = "windows"]
#![allow(non_snake_case, clippy::upper_case_acronyms)]

mod shell;
mod win;

use std::cell::{Cell, RefCell};
use std::ptr::{null, null_mut};
use win::*;

const MSG_OPEN: u32 = 0x8001;
const MSG_CLOSE: u32 = 0x8002;
const MAGIC: usize = 0x4652_4F53; // marks the clicks we synthesise ourselves

#[derive(Clone)]
enum Action {
    Refresh,
    Paste,
    Undo,
    Code,
    Terminal,
    NewFolder,
    NewText,
    ToggleIcons,
    Settings(&'static str),
    Run(String, String),
    Native,
    Quit,
    Sub(Vec<Item>),
}

#[derive(Clone)]
struct Item {
    glyph: u16, // Segoe MDL2 Assets code point
    label: String,
    hint: &'static str,
    action: Action,
    enabled: bool,
    separator_before: bool,
}

fn item(glyph: u16, label: &str, hint: &'static str, action: Action) -> Item {
    Item { glyph, label: label.into(), hint, action, enabled: true, separator_before: false }
}

fn sep(mut i: Item) -> Item {
    i.separator_before = true;
    i
}

struct Config {
    accent: u32, // 0xRRGGBB
    tint: u32,
    tint_strength: u32, // 0..=100
    blur: usize,
    custom: Vec<(String, String, String)>,
}

fn load_config() -> Config {
    let mut c = Config { accent: 0xD4A84E, tint: 0x0D141D, tint_strength: 62, blur: 16, custom: vec![] };
    let path = std::env::current_exe().ok().map(|p| p.with_file_name("menu.ini"));
    let text = path.and_then(|p| std::fs::read_to_string(p).ok()).unwrap_or_default();
    for line in text.trim_start_matches('\u{feff}').lines() {
        let line = line.trim();
        if line.starts_with('#') {
            continue;
        }
        let Some((k, v)) = line.split_once('=') else { continue };
        let v = v.trim();
        let hex = || u32::from_str_radix(v.trim_start_matches('#'), 16).ok();
        match k.trim() {
            "accent" => c.accent = hex().unwrap_or(c.accent),
            "tint" => c.tint = hex().unwrap_or(c.tint),
            "tint_strength" => c.tint_strength = v.parse().unwrap_or(c.tint_strength).min(100),
            "blur" => c.blur = v.parse().unwrap_or(c.blur).min(60),
            "item" => {
                let mut p = v.split('|').map(str::trim);
                if let (Some(label), Some(prog)) = (p.next(), p.next()) {
                    c.custom.push((label.into(), prog.into(), p.next().unwrap_or("").into()));
                }
            }
            _ => {}
        }
    }
    c
}

fn root_items(cfg: &Config, desktop: bool) -> Vec<Item> {
    let has_files = unsafe { IsClipboardFormatAvailable(15) != 0 };
    let mut paste = item(0xE77F, "Paste", "Ctrl+V", Action::Paste);
    paste.enabled = has_files;
    let mut v = vec![
        item(0xE72C, "Refresh", "F5", Action::Refresh),
        paste,
        item(0xE7A7, "Undo", "Ctrl+Z", Action::Undo),
        sep(item(0xE943, "Open with Code", "", Action::Code)),
        item(0xE756, "Open terminal", "", Action::Terminal),
        item(0xE710, "New", "", Action::Sub(vec![
            item(0xE8B7, "Folder", "", Action::NewFolder),
            item(0xE8A5, "Text document", "", Action::NewText),
        ])),
        item(0xE890, "View", "", Action::Sub(if desktop {
            vec![
                item(0xE7B3, "Show / hide icons", "", Action::ToggleIcons),
                sep(item(0xE711, "Quit FrostMenu", "", Action::Quit)),
            ]
        } else {
            vec![item(0xE711, "Quit FrostMenu", "", Action::Quit)]
        })),
    ];
    for (n, (label, prog, args)) in cfg.custom.iter().enumerate() {
        let i = item(0xE734, label, "", Action::Run(prog.clone(), args.clone()));
        v.push(if n == 0 { sep(i) } else { i });
    }
    if desktop {
        v.push(sep(item(0xE7F4, "Display settings", "", Action::Settings("ms-settings:display"))));
        v.push(item(0xE790, "Personalize", "", Action::Settings("ms-settings:personalization")));
    }
    v.push(sep(item(0xE712, "More options", "Sort, etc.", Action::Native)));
    v
}

struct Menu {
    hwnd: HWND,
    items: Vec<Item>,
    rows: Vec<(i32, i32)>, // top and bottom of each row, inside the panel
    x: i32,                // panel position on screen (without shadow)
    y: i32,
    w: i32,
    h: i32,
    background: Vec<u32>, // blurred and tinted screen behind the panel
    hover: Option<usize>,
    fade: u8,
}

struct App {
    cfg: Config,
    menus: Vec<Menu>, // [0] = main menu, [1] = submenu
    scale: f32,
    click: POINT, // where the menu was opened
    target: HWND, // the file list that was clicked
    folder: String,
}

thread_local! {
    static APP: RefCell<App> = RefCell::new(App {
        cfg: load_config(), menus: vec![], scale: 1.0, click: POINT { x: 0, y: 0 },
        target: null_mut(), folder: String::new(),
    });
    // Panel rectangles, readable by the mouse hook without borrowing APP.
    static RECTS: Cell<[RECT; 2]> = Cell::new([RECT::EMPTY; 2]);
    static OPEN: Cell<bool> = Cell::new(false);
    static SWALLOW_UP: Cell<bool> = Cell::new(false);
}

fn wide(s: &str) -> Vec<u16> {
    s.encode_utf16().chain(Some(0)).collect()
}

// ---------------------------------------------------------------- drawing

/// Three box-blur passes look almost identical to a Gaussian blur.
fn blur(px: &mut [u32], w: usize, h: usize, r: usize) {
    if r == 0 {
        return;
    }
    let mut line = vec![0u32; w.max(h)];
    let mut pass = |px: &mut [u32], start: usize, step: usize, len: usize| {
        for i in 0..len {
            line[i] = px[start + i * step];
        }
        let at = |i: isize| line[i.clamp(0, len as isize - 1) as usize];
        let n = (2 * r + 1) as u32;
        let mut s = [0u32; 3];
        for i in -(r as isize)..=r as isize {
            let p = at(i);
            for c in 0..3 {
                s[c] += (p >> (c * 8)) & 255;
            }
        }
        for i in 0..len as isize {
            px[start + i as usize * step] = (s[0] / n) | (s[1] / n) << 8 | (s[2] / n) << 16;
            let (out, inn) = (at(i - r as isize), at(i + r as isize + 1));
            for c in 0..3 {
                s[c] = s[c] + ((inn >> (c * 8)) & 255) - ((out >> (c * 8)) & 255);
            }
        }
    };
    for _ in 0..3 {
        for y in 0..h {
            pass(px, y * w, 1, w);
        }
        for x in 0..w {
            pass(px, x, w, h);
        }
    }
}

fn mix(a: u32, b: u32, t: f32) -> u32 {
    let t = t.clamp(0.0, 1.0);
    let c = |s: u32| {
        let (x, y) = (((a >> s) & 255) as f32, ((b >> s) & 255) as f32);
        ((x + (y - x) * t) as u32) << s
    };
    c(16) | c(8) | c(0)
}

/// Signed distance from a point to a rounded rectangle (negative = inside).
fn distance(px: f32, py: f32, w: f32, h: f32, r: f32) -> f32 {
    let dx = (px - w / 2.0).abs() - (w / 2.0 - r);
    let dy = (py - h / 2.0).abs() - (h / 2.0 - r);
    (dx.max(0.0).powi(2) + dy.max(0.0).powi(2)).sqrt() + dx.max(dy).min(0.0) - r
}

/// A memory bitmap we can both draw on with GDI and edit pixel by pixel.
struct Canvas {
    dc: HDC,
    bmp: HANDLE,
    old: HANDLE,
    px: *mut u32,
    len: usize,
}

impl Canvas {
    unsafe fn new(w: i32, h: i32) -> Option<Canvas> {
        let info = BITMAPINFOHEADER {
            biSize: 40, biWidth: w, biHeight: -h, biPlanes: 1, biBitCount: 32,
            ..Default::default()
        };
        let dc = CreateCompatibleDC(null_mut());
        let mut bits = null_mut();
        let bmp = CreateDIBSection(dc, &info, 0, &mut bits, null_mut(), 0);
        if bmp.is_null() {
            DeleteDC(dc);
            return None;
        }
        let old = SelectObject(dc, bmp);
        Some(Canvas { dc, bmp, old, px: bits as *mut u32, len: (w * h) as usize })
    }
    fn pixels(&mut self) -> &mut [u32] {
        unsafe {
            GdiFlush();
            std::slice::from_raw_parts_mut(self.px, self.len)
        }
    }
}

impl Drop for Canvas {
    fn drop(&mut self) {
        unsafe {
            SelectObject(self.dc, self.old);
            DeleteObject(self.bmp);
            DeleteDC(self.dc);
        }
    }
}

unsafe fn capture(x: i32, y: i32, w: i32, h: i32, cfg: &Config, scale: f32) -> Vec<u32> {
    let Some(mut c) = Canvas::new(w, h) else { return vec![cfg.tint; (w * h) as usize] };
    let screen = GetDC(null_mut());
    BitBlt(c.dc, 0, 0, w, h, screen, x, y, 0x00CC_0020);
    ReleaseDC(null_mut(), screen);
    let mut px = c.pixels().to_vec();
    blur(&mut px, w as usize, h as usize, (cfg.blur as f32 * scale) as usize);
    let strength = cfg.tint_strength as f32 / 100.0;
    for (i, p) in px.iter_mut().enumerate() {
        // tint, plus a soft light at the top and fine grain, like real frosted glass
        let (col, row) = (i % w as usize, i / w as usize);
        let light = 0.07 * (1.0 - row as f32 / h as f32);
        let grain = ((col * 1619 + row * 31337) ^ (col * row)) % 7;
        *p = mix(mix(*p, cfg.tint, strength), 0xFFFFFF, light + grain as f32 * 0.003);
    }
    px
}

unsafe fn font(px: f32, face: &str, weight: i32) -> HANDLE {
    CreateFontW(-(px as i32), 0, 0, 0, weight, 0, 0, 0, 1, 0, 0, 4, 0, wide(face).as_ptr())
}

unsafe fn text(dc: HDC, s: &[u16], f: HANDLE, color: u32, mut r: RECT, flags: u32) {
    let old = SelectObject(dc, f);
    // GDI wants 0x00BBGGRR
    SetTextColor(dc, (color & 0xFF) << 16 | (color & 0xFF00) | (color >> 16));
    DrawTextW(dc, s.as_ptr(), s.len() as i32, &mut r, flags | 0x24 | 0x800); // one line, centred
    SelectObject(dc, old);
}

unsafe fn paint(m: &Menu, cfg: &Config, scale: f32) {
    let s = |v: f32| (v * scale) as i32;
    let pad = s(18.0); // room for the shadow
    let (ww, wh) = (m.w + 2 * pad, m.h + 2 * pad);
    let (Some(mut panel), Some(mut out)) = (Canvas::new(m.w, m.h), Canvas::new(ww, wh)) else { return };

    // background, hover highlight and separators
    {
        let px = panel.pixels();
        px.copy_from_slice(&m.background);
        for (i, &(top, bottom)) in m.rows.iter().enumerate() {
            if m.items[i].separator_before {
                let y = top - s(5.0);
                for x in s(14.0)..m.w - s(14.0) {
                    let k = (y * m.w + x) as usize;
                    px[k] = mix(px[k], 0xFFFFFF, 0.13);
                }
            }
            if m.hover == Some(i) && m.items[i].enabled {
                let (left, width, height) = (s(6.0), m.w - s(12.0), bottom - top);
                for y in 0..height {
                    for x in 0..width {
                        let d = distance(x as f32 + 0.5, y as f32 + 0.5, width as f32, height as f32, 8.0 * scale);
                        let k = ((top + y) * m.w + left + x) as usize;
                        let base = mix(px[k], 0xFFFFFF, 0.11);
                        let bar = x < s(3.0) && y > height / 4 && y < height * 3 / 4;
                        px[k] = mix(px[k], if bar { cfg.accent } else { base }, 0.5 - d);
                    }
                }
            }
        }
    }

    // icons and labels
    SetBkMode(panel.dc, 1);
    let label = font(14.0 * scale, "Segoe UI", 400);
    let small = font(11.5 * scale, "Segoe UI", 400);
    let icons = font(15.0 * scale, "Segoe MDL2 Assets", 400);
    for (i, &(top, bottom)) in m.rows.iter().enumerate() {
        let it = &m.items[i];
        let (fg, ic) = match (it.enabled, m.hover == Some(i)) {
            (false, _) => (0x6F7884, 0x6F7884),
            (true, true) => (0xFFFFFF, cfg.accent),
            (true, false) => (0xE4E9F0, 0xAEB9C7),
        };
        let r = |l: i32, rr: i32| RECT { left: l, top, right: rr, bottom };
        text(panel.dc, &[it.glyph], icons, ic, r(s(18.0), s(40.0)), 1);
        text(panel.dc, &wide(&it.label)[..wide(&it.label).len() - 1], label, fg, r(s(48.0), m.w - s(40.0)), 0x8000);
        if matches!(it.action, Action::Sub(_)) {
            text(panel.dc, &[0xE76C], icons, ic, r(m.w - s(34.0), m.w - s(14.0)), 2);
        } else if !it.hint.is_empty() {
            let h: Vec<u16> = it.hint.encode_utf16().collect();
            text(panel.dc, &h, small, 0x8591A1, r(m.w / 2, m.w - s(16.0)), 2);
        }
    }
    DeleteObject(label);
    DeleteObject(small);
    DeleteObject(icons);

    // compose: rounded corners, thin glass edge, soft shadow (premultiplied alpha)
    let radius = 14.0 * scale;
    let src = panel.pixels();
    let dst = out.pixels();
    for y in 0..wh {
        for x in 0..ww {
            let (fx, fy) = ((x - pad) as f32 + 0.5, (y - pad) as f32 + 0.5);
            let d = distance(fx, fy, m.w as f32, m.h as f32, radius);
            let cover = (0.5 - d).clamp(0.0, 1.0);
            let sd = distance(fx, fy - 5.0 * scale, m.w as f32, m.h as f32, radius).max(0.0);
            let shadow = 0.45 * (1.0 - sd / (pad as f32 * 0.75)).clamp(0.0, 1.0).powi(2);
            let mut c = 0;
            if cover > 0.0 {
                let p = src[((y - pad).clamp(0, m.h - 1) * m.w + (x - pad).clamp(0, m.w - 1)) as usize];
                let edge = if d > -1.2 { 0.22 } else { 0.0 };
                c = mix(0, mix(p, 0xFFFFFF, edge), cover);
            }
            let alpha = cover + shadow * (1.0 - cover);
            dst[(y * ww + x) as usize] = ((alpha * 255.0) as u32) << 24 | c;
        }
    }

    let slide = (255 - m.fade as i32) * s(8.0) / 255;
    let pos = POINT { x: m.x - pad, y: m.y - pad + slide };
    let size = POINT { x: ww, y: wh };
    let zero = POINT { x: 0, y: 0 };
    let blend = BLENDFUNCTION { op: 0, flags: 0, alpha: m.fade, format: 1 };
    UpdateLayeredWindow(m.hwnd, null_mut(), &pos, &size, out.dc, &zero, 0, &blend, 2);
}

// ---------------------------------------------------------------- menu windows

fn publish_rects(app: &App) {
    let mut r = [RECT::EMPTY; 2];
    for (i, m) in app.menus.iter().take(2).enumerate() {
        r[i] = RECT { left: m.x, top: m.y, right: m.x + m.w, bottom: m.y + m.h };
    }
    RECTS.set(r);
    OPEN.set(!app.menus.is_empty());
}

/// Opens a panel at (x, y). `flip_x` is where its right edge goes if it does not fit.
unsafe fn create_menu(app: &mut App, items: Vec<Item>, x: i32, y: i32, flip_x: i32) {
    let scale = app.scale;
    let s = |v: f32| (v * scale) as i32;
    let (w, mut cy, mut rows) = (s(264.0), s(7.0), vec![]);
    for it in &items {
        if it.separator_before {
            cy += s(10.0);
        }
        rows.push((cy, cy + s(32.0)));
        cy += s(32.0);
    }
    let h = cy + s(7.0);

    let mut mi = MONITORINFO { cbSize: 40, ..Default::default() };
    GetMonitorInfoW(MonitorFromPoint(POINT { x, y }, 2), &mut mi);
    let area = mi.rcWork;
    let x = if x + w > area.right { flip_x - w } else { x };
    let x = x.max(area.left);
    let y = y.min(area.bottom - h).max(area.top);

    let background = capture(x, y, w, h, &app.cfg, scale); // capture BEFORE showing
    // layered | topmost | toolwindow | noactivate
    let hwnd = CreateWindowExW(0x0808_0088, wide("FrostMenu").as_ptr(), null(), 0x8000_0000,
        x, y, 1, 1, null_mut(), null_mut(), GetModuleHandleW(null()), null_mut());
    if hwnd.is_null() {
        return;
    }
    let m = Menu { hwnd, items, rows, x, y, w, h, background, hover: None, fade: 0 };
    paint(&m, &app.cfg, scale);
    ShowWindow(hwnd, 8); // show without activating
    SetTimer(hwnd, 1, 12, null());
    app.menus.push(m);
    publish_rects(app);
}

unsafe fn close_from(app: &mut App, level: usize) {
    while app.menus.len() > level {
        if let Some(m) = app.menus.pop() {
            DestroyWindow(m.hwnd);
        }
    }
    publish_rects(app);
}

unsafe fn open_at(p: POINT) {
    close_all();
    let target = WindowFromPoint(p);
    let explorer = explorer_window(target);
    // These calls talk to Explorer, which is not allowed from inside the mouse hook.
    let folder = match explorer {
        Some(window) if shell::on_background(p) => shell::folder_of(window),
        Some(_) => None,
        None => Some(desktop_dir()),
    };
    // A file, or a place that is not a real folder (This PC): give Windows the click.
    let Some(folder) = folder else { return native_click(p) };
    APP.with_borrow_mut(|app| {
        app.cfg = load_config();
        app.click = p;
        app.target = target;
        app.folder = folder;
        app.scale = GetDpiForSystem() as f32 / 96.0;
        let items = root_items(&app.cfg, explorer.is_none());
        create_menu(app, items, p.x, p.y, p.x);
        RegisterHotKey(null_mut(), 1, 0, 0x1B); // Esc closes
    });
}

/// The File Explorer window that owns this file list, if it is one.
unsafe fn explorer_window(mut h: HWND) -> Option<HWND> {
    let mut in_view = false;
    while !h.is_null() {
        match class_of(h).as_str() {
            "SHELLDLL_DefView" => in_view = true,
            "CabinetWClass" => return in_view.then_some(h),
            _ => {}
        }
        h = GetParent(h);
    }
    None
}

unsafe fn native_click(p: POINT) {
    SetCursorPos(p.x, p.y);
    mouse_event(0x0008, 0, 0, 0, MAGIC); // right down
    mouse_event(0x0010, 0, 0, 0, MAGIC); // right up
}

unsafe fn close_all() {
    UnregisterHotKey(null_mut(), 1);
    APP.with_borrow_mut(|app| close_from(app, 0));
}

unsafe extern "system" fn window_proc(hwnd: HWND, msg: u32, wp: usize, lp: isize) -> isize {
    match msg {
        0x0021 => return 3, // WM_MOUSEACTIVATE: never steal focus
        0x0113 => {
            // fade + slide in
            APP.with_borrow_mut(|app| {
                let (cfg, scale) = (&app.cfg, app.scale);
                if let Some(m) = app.menus.iter_mut().find(|m| m.hwnd == hwnd) {
                    m.fade = m.fade.saturating_add(36);
                    paint(m, cfg, scale);
                    if m.fade == 255 {
                        KillTimer(hwnd, 1);
                    }
                }
            });
            return 0;
        }
        0x0200 | 0x0202 | 0x0205 => {
            let mx = (lp & 0xFFFF) as i16 as i32;
            let my = ((lp >> 16) & 0xFFFF) as i16 as i32;
            let chosen = APP.with_borrow_mut(|app| {
                let level = app.menus.iter().position(|m| m.hwnd == hwnd)?;
                let pad = (18.0 * app.scale) as i32;
                let m = &mut app.menus[level];
                let (px, py) = (mx - pad, my - pad);
                let hit = if px >= 0 && px < m.w {
                    m.rows.iter().position(|&(t, b)| py >= t && py < b)
                } else {
                    None
                };
                if msg == 0x0200 {
                    if hit.is_none() || hit == m.hover {
                        return None;
                    }
                    let i = hit?;
                    m.hover = hit;
                    let it = m.items[i].clone();
                    let (x, y, w, top) = (m.x, m.y, m.w, m.rows[i].0);
                    paint(m, &app.cfg, app.scale);
                    close_from(app, level + 1);
                    if let Action::Sub(sub) = it.action {
                        let gap = (4.0 * app.scale) as i32;
                        create_menu(app, sub, x + w + gap, y + top - gap, x - gap);
                    }
                    None
                } else {
                    let it = &m.items[hit?];
                    (it.enabled && !matches!(it.action, Action::Sub(_))).then(|| it.action.clone())
                }
            });
            if let Some(action) = chosen {
                close_all();
                run(action);
            }
            return 0;
        }
        _ => {}
    }
    DefWindowProcW(hwnd, msg, wp, lp)
}

// ---------------------------------------------------------------- actions

unsafe fn class_of(h: HWND) -> String {
    let mut buf = [0u16; 64];
    let n = GetClassNameW(h, buf.as_mut_ptr(), 64);
    String::from_utf16_lossy(&buf[..n.max(0) as usize])
}

fn desktop_dir() -> String {
    let mut buf = [0u16; 260];
    unsafe { SHGetFolderPathW(null_mut(), 0x10, null_mut(), 0, buf.as_mut_ptr()) };
    let n = buf.iter().position(|&c| c == 0).unwrap_or(0);
    String::from_utf16_lossy(&buf[..n])
}

unsafe fn launch(file: &str, args: &str, dir: &str, show: i32) {
    ShellExecuteW(null_mut(), wide("open").as_ptr(), wide(file).as_ptr(),
        wide(args).as_ptr(), wide(dir).as_ptr(), show);
}

/// The list's parent view, which understands the Refresh and icon commands.
unsafe fn view_of(mut h: HWND) -> HWND {
    while !h.is_null() && class_of(h) != "SHELLDLL_DefView" {
        h = GetParent(h);
    }
    // With icons hidden the click lands on the desktop itself, beside the view.
    if h.is_null() { desktop_view() } else { h }
}

/// The view that hosts the desktop icons.
unsafe fn desktop_view() -> HWND {
    let view = wide("SHELLDLL_DefView");
    let progman = FindWindowW(wide("Progman").as_ptr(), null());
    let mut v = FindWindowExW(progman, null_mut(), view.as_ptr(), null());
    let mut w = null_mut();
    while v.is_null() {
        w = FindWindowExW(null_mut(), w, wide("WorkerW").as_ptr(), null());
        if w.is_null() {
            break;
        }
        v = FindWindowExW(w, null_mut(), view.as_ptr(), null());
    }
    v
}

/// Puts the keyboard focus on the clicked file list, then presses Ctrl + key.
unsafe fn ctrl_key(target: HWND, key: u8) {
    SetForegroundWindow(GetAncestor(target, 2));
    let other = GetWindowThreadProcessId(target, null_mut());
    let me = GetCurrentThreadId();
    AttachThreadInput(me, other, 1);
    SetFocus(target);
    AttachThreadInput(me, other, 0);
    keybd_event(0x11, 0, 0, 0);
    keybd_event(key, 0, 0, 0);
    keybd_event(key, 0, 2, 0);
    keybd_event(0x11, 0, 2, 0);
}

/// Creates "name", "name (2)", ... without ever overwriting anything.
fn create_new(parent: &str, name: &str, ext: &str, folder: bool) {
    let dir = std::path::PathBuf::from(parent);
    for n in 1..100 {
        let suffix = if n == 1 { String::new() } else { format!(" ({n})") };
        let path = dir.join(format!("{name}{suffix}{ext}"));
        if path.exists() {
            continue;
        }
        let _ = if folder {
            std::fs::create_dir(&path)
        } else {
            std::fs::OpenOptions::new().write(true).create_new(true).open(&path).map(drop)
        };
        break;
    }
}

unsafe fn run(action: Action) {
    let (click, target, dir) = APP.with_borrow(|a| (a.click, a.target, a.folder.clone()));
    match action {
        Action::Refresh => {
            PostMessageW(view_of(target), 0x0111, 0x7103, 0);
        }
        Action::ToggleIcons => {
            PostMessageW(view_of(target), 0x0111, 0x7402, 0);
        }
        Action::Paste => ctrl_key(target, b'V'),
        Action::Undo => ctrl_key(target, b'Z'),
        Action::Code => launch("cmd.exe", "/c code .", &dir, 0),
        Action::Terminal => launch("cmd.exe", "", &dir, 1),
        Action::NewFolder => create_new(&dir, "New folder", "", true),
        Action::NewText => create_new(&dir, "New Text Document", ".txt", false),
        Action::Settings(uri) => launch(uri, "", "", 1),
        Action::Run(prog, args) => launch(&prog, &args, &dir, 1),
        Action::Native => native_click(click),
        Action::Quit => PostQuitMessage(0),
        Action::Sub(_) => {}
    }
}

// ---------------------------------------------------------------- mouse hook

/// True only for empty desktop space. Icons keep their normal Windows menu.
unsafe fn on_empty_desktop(p: POINT) -> bool {
    let h = WindowFromPoint(p);
    match class_of(h).as_str() {
        "Progman" | "WorkerW" | "SHELLDLL_DefView" => true,
        "SysListView32" if class_of(GetParent(h)) == "SHELLDLL_DefView" => !over_icon(h, p),
        _ => false,
    }
}

/// The list view lives inside explorer.exe, so the hit-test data must too.
unsafe fn over_icon(list: HWND, mut p: POINT) -> bool {
    ScreenToClient(list, &mut p);
    let mut pid = 0;
    GetWindowThreadProcessId(list, &mut pid);
    let process = OpenProcess(0x38, 0, pid); // VM operation | read | write
    if process.is_null() {
        return true; // unsure: leave the click to Windows
    }
    let info: [i32; 6] = [p.x, p.y, 0, -1, 0, 0]; // LVHITTESTINFO
    let remote = VirtualAllocEx(process, null_mut(), 24, 0x3000, 4);
    let mut over = true;
    if !remote.is_null() {
        let mut result: usize = 0;
        if WriteProcessMemory(process, remote, info.as_ptr().cast(), 24, null_mut()) != 0
            && SendMessageTimeoutW(list, 0x1012, 0, remote as isize, 2, 100, &mut result) != 0
        {
            over = result as i32 != -1;
        }
        VirtualFreeEx(process, remote, 0, 0x8000);
    }
    CloseHandle(process);
    over
}

unsafe extern "system" fn mouse_hook(code: i32, wp: usize, lp: isize) -> isize {
    if code >= 0 {
        let e = &*(lp as *const MSLLHOOKSTRUCT);
        let msg = wp as u32;
        if e.dwExtraInfo != MAGIC {
            if msg == 0x0205 && SWALLOW_UP.replace(false) {
                PostThreadMessageW(GetCurrentThreadId(), MSG_OPEN, e.pt.x as isize as usize, e.pt.y as isize);
                return 1;
            }
            if matches!(msg, 0x0201 | 0x0204 | 0x0207) {
                let inside = OPEN.get() && RECTS.get().iter().any(|r| r.contains(e.pt));
                if !inside {
                    let shift = GetAsyncKeyState(0x10) < 0;
                    if msg == 0x0204
                        && !shift
                        && (on_empty_desktop(e.pt) || explorer_window(WindowFromPoint(e.pt)).is_some()) {
                        SWALLOW_UP.set(true);
                        return 1;
                    }
                    if OPEN.get() {
                        PostThreadMessageW(GetCurrentThreadId(), MSG_CLOSE, 0, 0);
                    }
                }
            }
        }
    }
    CallNextHookEx(null_mut(), code, wp, lp)
}

fn main() {
    unsafe {
        CreateMutexW(null(), 0, wide("FrostMenu-single-instance").as_ptr());
        if GetLastError() == 183 {
            return; // already running
        }
        SetProcessDpiAwarenessContext(-4);
        shell::init();
        let class = WNDCLASSW {
            lpfnWndProc: Some(window_proc),
            hInstance: GetModuleHandleW(null()),
            hCursor: LoadCursorW(null_mut(), 32512 as *const u16),
            ..Default::default()
        };
        let name = wide("FrostMenu");
        RegisterClassW(&WNDCLASSW { lpszClassName: name.as_ptr(), ..class });
        let hook = SetWindowsHookExW(14, Some(mouse_hook), GetModuleHandleW(null()), 0);
        if hook.is_null() {
            return;
        }
        let mut msg = MSG::default();
        while GetMessageW(&mut msg, null_mut(), 0, 0) > 0 {
            match msg.message {
                MSG_OPEN => open_at(POINT { x: msg.wParam as i32, y: msg.lParam as i32 }),
                MSG_CLOSE | 0x0312 => close_all(),
                _ => {
                    DispatchMessageW(&msg);
                }
            }
        }
        UnhookWindowsHookEx(hook);
    }
}
