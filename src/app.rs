use crate::decode::{self, Decoded, turned};
use crate::icons::{self, Brand, Icon};
use crate::list::{EXTENSIONS, ImageList, file_name};
use crate::loader::Loader;
use crate::print;
use crate::settings::{AfterRotate, Backdrop, Settings};
use crate::system;
use crate::tray;
use eframe::egui::{
    self, Align2, Color32, ColorImage, FontId, Frame, Id, Key, Mesh, Panel, Pos2, Rect, Sense,
    Shape, Stroke, TextureFilter, TextureHandle, TextureOptions, Theme, Ui, Vec2, ViewportCommand,
    pos2, vec2,
};
use std::path::{Path, PathBuf};
use std::sync::atomic::Ordering;
use std::sync::mpsc::{Receiver, TryRecvError, channel};
use std::time::{Duration, Instant};

const ACCENT: Color32 = Color32::from_rgb(0x1f, 0x5f, 0xe0);
/// eframe 保存窗口位置用的名字。
const PLACE: &str = "window";
const SITE: &str = "https://www.dalao.cc/";
const TILE: usize = 4096;
const THUMB: Vec2 = vec2(78.0, 54.0);
const MIN_ZOOM: f32 = 0.02;
const MAX_ZOOM: f32 = 32.0;

struct Palette {
    bg: Color32,
    panel: Color32,
    ink: Color32,
    mute: Color32,
    line: Color32,
    hover: Color32,
    ring: Color32,
}

fn palette(dark: bool) -> Palette {
    let c = |v: u32| Color32::from_rgb((v >> 16) as u8, (v >> 8) as u8, v as u8);
    if dark {
        Palette {
            bg: c(0x17191c),
            panel: c(0x22252a),
            ink: c(0xe9ebee),
            mute: c(0xadb3bc),
            line: c(0x41464e),
            hover: c(0x363b43),
            ring: c(0x82a9ff),
        }
    } else {
        Palette {
            bg: c(0xeef0f3),
            panel: c(0xffffff),
            ink: c(0x1d2024),
            mute: c(0x5a616a),
            line: c(0xd5d9df),
            hover: c(0xe6eaf0),
            ring: ACCENT,
        }
    }
}

struct Tile {
    texture: TextureHandle,
    /// 在整张图片中的位置，范围 0 到 1。
    area: Rect,
}

struct Shown {
    frames: Vec<(Vec<Tile>, Duration)>,
    size: Vec2,
    info: Vec<(&'static str, String)>,
    camera: Vec<(&'static str, String)>,
}

enum Slot {
    Ready(Box<Decoded>),
    Shown(Box<Shown>),
    Failed(String),
}

enum Thumb {
    Ready(ColorImage),
    Shown(TextureHandle),
    Failed,
}

#[derive(Clone, Copy, PartialEq)]
enum Dialog {
    None,
    Delete,
    About,
    Options,
    /// 图片转过，问要不要保存。
    Rotated,
}

#[derive(Clone, Copy, PartialEq)]
enum Tab {
    General,
    View,
    Formats,
    Look,
}

/// 保存旋转的结果：原图路径和写入的文件。
type Saved = Result<(PathBuf, PathBuf), String>;

pub struct Viewer {
    list: ImageList,
    images: Loader<Slot>,
    thumbs: Loader<Thumb>,
    /// 屏幕像素 / 图片像素；`None` 表示适应窗口。
    zoom: Option<f32>,
    offset: Vec2,
    /// 顺时针旋转的次数，0 到 3。
    turns: u8,
    dark: bool,
    show_info: bool,
    show_strip: bool,
    pinned: bool,
    fullscreen: bool,
    share_open: bool,
    dialog: Dialog,
    toast: Option<(String, Instant)>,
    frame: usize,
    frame_start: Instant,
    scroll_to_current: bool,
    title: String,
    /// 主窗口句柄，供系统打印对话框使用。
    window: isize,
    ctx: egui::Context,
    printing: Option<Receiver<Result<bool, String>>>,
    settings: Settings,
    tab: Tab,
    /// 等用户决定是否保存的图片和旋转次数。
    rotated: Option<(PathBuf, u8)>,
    saving: Vec<Receiver<Saved>>,
    /// 用户点了关闭，处理完旋转就退出。
    closing: bool,
    /// 确实要退出，不收到托盘。
    quitting: bool,
    /// 窗口正收在托盘里，或在等打印窗口关闭。
    hidden: bool,
    /// 显示窗口后弹出“打开图片”。
    pick: bool,
    autostart: bool,
    /// 上次正常记下的窗口位置和大小。
    place: Option<String>,
}

fn window_handle(cc: &eframe::CreationContext<'_>) -> isize {
    use raw_window_handle::{HasWindowHandle, RawWindowHandle};
    match cc.window_handle().map(|h| h.as_raw()) {
        Ok(RawWindowHandle::Win32(h)) => h.hwnd.get(),
        _ => 0,
    }
}

/// 在资源管理器中打开所在文件夹并选中文件。
fn reveal(path: &Path) -> std::io::Result<()> {
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        // 资源管理器要求引号只包住路径，文件名里不可能有引号
        std::process::Command::new("explorer.exe")
            .raw_arg(format!("/select,\"{}\"", path.display()))
            .spawn()
            .map(|_| ())
    }
    #[cfg(not(windows))]
    open::that_detached(path.parent().unwrap_or(path))
}

fn install_fonts(ctx: &egui::Context) {
    let windir = std::env::var("WINDIR").unwrap_or_else(|_| r"C:\Windows".into());
    let candidates = [
        format!(r"{windir}\Fonts\msyh.ttc"),
        format!(r"{windir}\Fonts\msyh.ttf"),
        format!(r"{windir}\Fonts\Deng.ttf"),
        format!(r"{windir}\Fonts\simhei.ttf"),
        "/System/Library/Fonts/PingFang.ttc".into(),
        "/System/Library/Fonts/Hiragino Sans GB.ttc".into(),
        "/System/Library/Fonts/STHeiti Medium.ttc".into(),
        "/usr/share/fonts/opentype/noto/NotoSansCJK-Regular.ttc".into(),
        "/usr/share/fonts/noto-cjk/NotoSansCJK-Regular.ttc".into(),
        "/usr/share/fonts/google-noto-sans-cjk-fonts/NotoSansCJK-Regular.ttc".into(),
        "/usr/share/fonts/truetype/wqy/wqy-zenhei.ttc".into(),
    ];
    let Some(bytes) = candidates.iter().find_map(|p| std::fs::read(p).ok()) else {
        return;
    };
    let mut fonts = egui::FontDefinitions::default();
    fonts
        .font_data
        .insert("cjk".into(), egui::FontData::from_owned(bytes).into());
    for family in [egui::FontFamily::Proportional, egui::FontFamily::Monospace] {
        fonts
            .families
            .entry(family)
            .or_default()
            .insert(0, "cjk".into());
    }
    ctx.set_fonts(fonts);
}

fn install_style(ctx: &egui::Context) {
    for (theme, dark) in [(Theme::Light, false), (Theme::Dark, true)] {
        let p = palette(dark);
        ctx.style_mut_of(theme, |s| {
            s.spacing.button_padding = vec2(12.0, 8.0);
            s.spacing.item_spacing = vec2(8.0, 8.0);
            s.interaction.tooltip_delay = 0.4;
            for f in s.text_styles.values_mut() {
                f.size = f.size.max(14.0);
            }
            let v = &mut s.visuals;
            v.panel_fill = p.panel;
            v.window_fill = p.panel;
            v.window_stroke = Stroke::new(1.0, p.line);
            v.override_text_color = Some(p.ink);
            v.hyperlink_color = p.ring;
            v.selection.bg_fill = ACCENT;
            v.widgets.inactive.weak_bg_fill = p.hover;
            v.widgets.hovered.weak_bg_fill = p.line;
            v.widgets.noninteractive.bg_stroke = Stroke::new(1.0, p.line);
            for w in [
                &mut v.widgets.inactive,
                &mut v.widgets.hovered,
                &mut v.widgets.active,
            ] {
                w.corner_radius = 8.0.into();
                w.expansion = 0.0;
            }
        });
    }
}

fn tiles(ctx: &egui::Context, name: &str, image: &ColorImage) -> Vec<Tile> {
    let side = ctx.input(|i| i.max_texture_side).clamp(256, TILE);
    let [w, h] = image.resolution();
    let options = TextureOptions {
        magnification: TextureFilter::Linear,
        minification: TextureFilter::Linear,
        mipmap_mode: Some(TextureFilter::Linear),
        ..Default::default()
    };
    let mut out = Vec::new();
    for y in (0..h).step_by(side) {
        for x in (0..w).step_by(side) {
            let (tw, th) = (side.min(w - x), side.min(h - y));
            let part = if (tw, th) == (w, h) {
                image.clone()
            } else {
                let mut px = Vec::with_capacity(tw * th);
                for row in y..y + th {
                    px.extend_from_slice(&image.pixels()[row * w + x..row * w + x + tw]);
                }
                ColorImage::new([tw, th], px)
            };
            let area = Rect::from_min_max(
                pos2(x as f32 / w as f32, y as f32 / h as f32),
                pos2((x + tw) as f32 / w as f32, (y + th) as f32 / h as f32),
            );
            out.push(Tile {
                texture: ctx.load_texture(name, part, options),
                area,
            });
        }
    }
    out
}

/// 把未旋转图片中的点（0 到 1）换算到旋转后的位置。
fn turn_point(p: Pos2, turns: u8) -> Pos2 {
    match turns % 4 {
        0 => p,
        1 => pos2(1.0 - p.y, p.x),
        2 => pos2(1.0 - p.x, 1.0 - p.y),
        _ => pos2(p.y, 1.0 - p.x),
    }
}

/// 缩放后保持鼠标下的图片内容不动。
fn zoom_offset(offset: Vec2, from_center: Vec2, ratio: f32) -> Vec2 {
    from_center - (from_center - offset) * ratio
}

fn clamp_offset(offset: Vec2, shown: Vec2, view: Vec2) -> Vec2 {
    let limit = ((shown - view) / 2.0).max(Vec2::ZERO);
    offset.clamp(-limit, limit)
}

impl Viewer {
    pub fn new(
        cc: &eframe::CreationContext<'_>,
        start: Option<PathBuf>,
        first: Option<tray::Event>,
    ) -> Self {
        install_fonts(&cc.egui_ctx);
        install_style(&cc.egui_ctx);
        let flag = |key: &str, default: bool| {
            cc.storage
                .and_then(|s| s.get_string(key))
                .map_or(default, |v| v == "1")
        };
        let dark = flag("dark", false);
        let (a, b) = (cc.egui_ctx.clone(), cc.egui_ctx.clone());
        let mut me = Self {
            list: ImageList::default(),
            images: Loader::new(
                2,
                |p| match decode::load(p) {
                    Ok(d) => Slot::Ready(Box::new(d)),
                    Err(e) => Slot::Failed(e),
                },
                || Slot::Failed("图片已损坏，无法显示".into()),
                move || a.request_repaint(),
            ),
            thumbs: Loader::new(
                2,
                |p| decode::thumbnail(p, 160).map_or(Thumb::Failed, Thumb::Ready),
                || Thumb::Failed,
                move || b.request_repaint(),
            ),
            zoom: None,
            offset: Vec2::ZERO,
            turns: 0,
            dark,
            show_info: flag("info", false),
            show_strip: flag("strip", true),
            pinned: false,
            fullscreen: false,
            share_open: false,
            dialog: Dialog::None,
            toast: None,
            frame: 0,
            frame_start: Instant::now(),
            scroll_to_current: true,
            title: String::new(),
            window: window_handle(cc),
            ctx: cc.egui_ctx.clone(),
            printing: None,
            settings: Settings::load(cc.storage),
            tab: Tab::General,
            rotated: None,
            saving: Vec::new(),
            closing: false,
            quitting: false,
            hidden: false,
            pick: false,
            autostart: system::USER.autostart(),
            place: cc.storage.and_then(|s| s.get_string(PLACE)),
        };
        tray::attach(&cc.egui_ctx);
        if me.settings.to_tray {
            tray::start();
        }
        decode::AUTO_ORIENT.store(me.settings.auto_orient, Ordering::Relaxed);
        me.apply_theme(&cc.egui_ctx);
        if let Some(path) = start {
            me.open_path(&path);
        }
        if let Some(event) = first {
            me.on_tray(event);
        }
        me
    }

    fn apply_theme(&self, ctx: &egui::Context) {
        ctx.set_theme(if self.dark { Theme::Dark } else { Theme::Light });
        ctx.send_viewport_cmd(ViewportCommand::SetTheme(if self.dark {
            egui::SystemTheme::Dark
        } else {
            egui::SystemTheme::Light
        }));
    }

    fn say(&mut self, text: impl Into<String>) {
        self.toast = Some((text.into(), Instant::now()));
    }

    fn open_path(&mut self, path: &Path) {
        let left = self.leaving();
        match ImageList::open(path, self.settings.show_hidden) {
            Ok(l) if l.files.is_empty() => self.say("这个文件夹里没有可以打开的图片"),
            Ok(l) => {
                self.list = l;
                self.images.forget_all();
                self.thumbs.forget_all();
                self.reset_view();
                self.finish_rotation(left);
            }
            Err(e) => self.say(format!("无法打开：{e}")),
        }
    }

    /// 当前图片如果转过且可以保存，返回它的路径和旋转次数。
    fn leaving(&self) -> Option<(PathBuf, u8)> {
        let wanted = self.turns != 0 && self.settings.after_rotate != AfterRotate::Discard;
        let still = self.shown().is_some_and(|s| s.frames.len() == 1);
        let path = self.list.current()?;
        (wanted && still && decode::can_save(path)).then(|| (path.clone(), self.turns))
    }

    /// 已经离开转过的图片，按选项保存或询问。
    fn finish_rotation(&mut self, left: Option<(PathBuf, u8)>) {
        let Some((path, turns)) = left else { return };
        match self.settings.after_rotate {
            AfterRotate::Ask => {
                self.rotated = Some((path, turns));
                self.dialog = Dialog::Rotated;
            }
            AfterRotate::SaveAs => self.save_rotation(path, turns, false),
            AfterRotate::Overwrite => self.save_rotation(path, turns, true),
            AfterRotate::Discard => {}
        }
    }

    fn save_rotation(&mut self, path: PathBuf, turns: u8, overwrite: bool) {
        let (tx, rx) = channel();
        let ctx = self.ctx.clone();
        std::thread::spawn(move || {
            let result = decode::save_turned(&path, turns, overwrite).map(|new| (path, new));
            let _ = tx.send(result);
            ctx.request_repaint();
        });
        self.saving.push(rx);
    }

    /// 处理后台保存的结果。`wait` 为真时等全部写完，返回是否都成功。
    fn check_saving(&mut self, wait: bool) -> bool {
        let mut ok = true;
        for rx in std::mem::take(&mut self.saving) {
            let result = if wait {
                rx.recv().map_err(|_| TryRecvError::Disconnected)
            } else {
                rx.try_recv()
            };
            match result {
                Ok(Ok((old, new))) => {
                    self.images.forget(&new);
                    self.thumbs.forget(&new);
                    self.refresh_list();
                    self.say(if old == new {
                        "旋转已保存".to_owned()
                    } else {
                        format!("已另存为 {}", file_name(&new))
                    });
                }
                Ok(Err(e)) => {
                    ok = false;
                    self.say(format!("旋转没有保存：{e}"));
                }
                Err(TryRecvError::Empty) => self.saving.push(rx),
                Err(TryRecvError::Disconnected) => {
                    ok = false;
                    self.say("旋转没有保存：处理图片时出错");
                }
            }
        }
        ok
    }

    /// 重新读取文件夹，停留在当前图片。
    fn refresh_list(&mut self) {
        if let Some(path) = self.list.current().cloned()
            && let Ok(list) = ImageList::open(&path, self.settings.show_hidden)
        {
            self.list = list;
            self.scroll_to_current = true;
        }
    }

    /// 点了关闭按钮：先处理好没保存的旋转再退出。
    fn check_close(&mut self, ctx: &egui::Context) {
        if !ctx.input(|i| i.viewport().close_requested()) {
            return;
        }
        if self.closing {
            // 旋转已经处理完
            self.leave(ctx);
            return;
        }
        let left = self.leaving();
        if left.is_some() && self.settings.after_rotate == AfterRotate::Ask {
            ctx.send_viewport_cmd(ViewportCommand::CancelClose);
            self.rotated = left;
            self.dialog = Dialog::Rotated;
            self.closing = true;
            return;
        }
        self.finish_rotation(left);
        if !self.check_saving(true) {
            // 没存成功就留在窗口里，让用户看到原因
            ctx.send_viewport_cmd(ViewportCommand::CancelClose);
            self.turns = 0;
            self.quitting = false;
            return;
        }
        self.leave(ctx);
    }

    /// 真正关闭窗口：退出，或收到托盘。
    fn leave(&mut self, ctx: &egui::Context) {
        self.closing = false;
        let to_tray = !self.quitting && self.settings.to_tray && tray::start();
        if !to_tray && self.printing.is_none() {
            return;
        }
        // 正在打印时先藏起窗口，打印完再退出，免得打到一半中断
        self.quitting = !to_tray;
        self.hidden = true;
        ctx.send_viewport_cmd(ViewportCommand::CancelClose);
        if self.fullscreen {
            self.set_fullscreen(ctx, false);
        }
        ctx.send_viewport_cmd(ViewportCommand::Visible(false));
        // 释放内存，再打开时重新加载
        self.images.forget_all();
        self.thumbs.forget_all();
        self.reset_view();
        self.dialog = Dialog::None;
        self.share_open = false;
        tray::set_hidden(to_tray);
    }

    fn on_tray(&mut self, event: tray::Event) {
        let ctx = self.ctx.clone();
        if event == tray::Event::Quit {
            self.quitting = true;
            ctx.send_viewport_cmd(ViewportCommand::Close);
            // 窗口藏着时不会自动处理命令，需要再唤醒一次
            ctx.request_repaint();
            return;
        }
        self.hidden = false;
        tray::set_hidden(false);
        ctx.send_viewport_cmd(ViewportCommand::Visible(true));
        ctx.send_viewport_cmd(ViewportCommand::Minimized(false));
        ctx.send_viewport_cmd(ViewportCommand::Focus);
        ctx.request_repaint();
        // 正在问要不要保存旋转时，不能换掉那个询问框
        let free = self.dialog != Dialog::Rotated;
        match event {
            tray::Event::Open(path) => self.open_path(&path),
            tray::Event::Pick if free => self.pick = true,
            tray::Event::Options if free => self.dialog = Dialog::Options,
            _ => {}
        }
    }

    /// 用户在询问框里做了选择；`None` 表示不保存。
    fn answer_rotation(&mut self, overwrite: Option<bool>) {
        self.dialog = Dialog::None;
        if let (Some((path, turns)), Some(overwrite)) = (self.rotated.take(), overwrite) {
            self.save_rotation(path, turns, overwrite);
        }
        if self.closing {
            self.turns = 0;
            if self.check_saving(true) {
                self.ctx.send_viewport_cmd(ViewportCommand::Close);
            } else {
                self.closing = false;
            }
        }
    }

    fn ask_delete(&mut self) {
        if self.settings.confirm_delete {
            self.dialog = Dialog::Delete;
        } else {
            self.delete_current();
        }
    }

    fn reset_view(&mut self) {
        self.zoom = None;
        self.offset = Vec2::ZERO;
        self.turns = 0;
        self.frame = 0;
        self.frame_start = Instant::now();
        self.scroll_to_current = true;
    }

    fn step(&mut self, delta: isize) {
        let left = self.leaving();
        if self.list.step(delta) {
            self.reset_view();
            self.finish_rotation(left);
        } else if self.list.files.len() > 1 {
            self.say(if delta < 0 {
                "已经是第一张"
            } else {
                "已经是最后一张"
            });
        }
    }

    fn go(&mut self, index: usize) {
        let left = self.leaving();
        if self.list.go(index) {
            self.reset_view();
            self.finish_rotation(left);
        }
    }

    fn choose_file(&mut self) {
        let mut dialog = rfd::FileDialog::new()
            .set_title("打开图片")
            .add_filter("图片", EXTENSIONS);
        if let Some(dir) = self.list.current().and_then(|p| p.parent()) {
            dialog = dialog.set_directory(dir);
        }
        if let Some(path) = dialog.pick_file() {
            self.open_path(&path);
        }
    }

    fn set_fullscreen(&mut self, ctx: &egui::Context, on: bool) {
        self.fullscreen = on;
        self.offset = Vec2::ZERO;
        ctx.send_viewport_cmd(ViewportCommand::Fullscreen(on));
    }

    fn rotate(&mut self, clockwise: bool) {
        self.turns = (self.turns + if clockwise { 1 } else { 3 }) % 4;
        self.offset = Vec2::ZERO;
    }

    /// 把当前图片（含旋转）放进剪贴板。
    fn copy_image(&mut self) -> bool {
        let Some(path) = self.list.current().cloned() else {
            return false;
        };
        let result = decode::open_image(&path).and_then(|(img, _)| {
            let img = turned(img, self.turns).into_rgba8();
            let data = arboard::ImageData {
                width: img.width() as usize,
                height: img.height() as usize,
                bytes: img.into_raw().into(),
            };
            arboard::Clipboard::new()
                .and_then(|mut c| c.set_image(data))
                .map_err(|e| e.to_string())
        });
        match result {
            Ok(()) => {
                self.say("图片已复制");
                true
            }
            Err(e) => {
                self.say(format!("复制失败：{e}"));
                false
            }
        }
    }

    /// 在后台打开系统打印对话框，界面不会卡住。
    fn print(&mut self, ctx: &egui::Context) {
        if self.printing.is_some() {
            self.say("打印窗口已经打开，请先完成或关闭它");
            return;
        }
        let Some(path) = self.list.current().cloned() else {
            return;
        };
        let (tx, rx) = channel();
        let (turns, window, ctx) = (self.turns, self.window, ctx.clone());
        std::thread::spawn(move || {
            // 系统的打印向导用不了时，改用普通打印对话框
            let result = decode::for_printing(&path, turns).and_then(|file| {
                if print::wizard(&file).is_ok() {
                    return Ok(false);
                }
                let (img, _) = decode::open_image(&path)?;
                print::print(&turned(img, turns), &file_name(&path), window)
            });
            let _ = tx.send(result);
            ctx.request_repaint();
        });
        self.printing = Some(rx);
    }

    fn check_printing(&mut self) {
        let Some(rx) = &self.printing else { return };
        let result = match rx.try_recv() {
            Ok(r) => r,
            Err(TryRecvError::Empty) => return,
            Err(TryRecvError::Disconnected) => Err("打印程序意外中断".into()),
        };
        self.printing = None;
        if self.hidden && self.quitting {
            self.ctx.send_viewport_cmd(ViewportCommand::Close);
            self.ctx.request_repaint();
        }
        match result {
            Ok(true) => self.say("已发送到打印机"),
            Ok(false) => {}
            Err(e) => self.say(format!("打印失败：{e}")),
        }
    }

    fn context_menu(&mut self, ui: &mut Ui) {
        ui.set_min_width(210.0);
        ui.spacing_mut().item_spacing.y = 2.0;
        let item = |ui: &mut Ui, text: &str, key: &str| {
            ui.add(egui::Button::new(text).shortcut_text(key)).clicked()
        };
        if item(ui, "打开图片…", "Ctrl+O") {
            self.choose_file();
        }
        let Some(path) = self.list.current().cloned() else {
            return;
        };
        if item(ui, "打开所在文件夹", "")
            && let Err(e) = reveal(&path)
        {
            self.say(format!("打不开文件夹：{e}"));
        }
        ui.separator();
        if item(ui, "上一张", "←") {
            self.step(-1);
        }
        if item(ui, "下一张", "→") {
            self.step(1);
        }
        ui.separator();
        if item(ui, "适应窗口", "\\") {
            self.zoom = None;
            self.offset = Vec2::ZERO;
        }
        if item(ui, "实际尺寸", "\\") {
            self.zoom = Some(1.0);
            self.offset = Vec2::ZERO;
        }
        if item(ui, "向左旋转", "") {
            self.rotate(false);
        }
        if item(ui, "向右旋转", "") {
            self.rotate(true);
        }
        let full = if self.fullscreen {
            "退出全屏"
        } else {
            "全屏"
        };
        if item(ui, full, "F11") {
            self.set_fullscreen(ui.ctx(), !self.fullscreen);
        }
        ui.separator();
        if item(ui, "复制图片", "Ctrl+C") {
            self.copy_image();
        }
        if cfg!(windows) && item(ui, "打印…", "Ctrl+P") {
            self.print(ui.ctx());
        }
        if item(ui, "图片信息", "F2") {
            self.show_info = !self.show_info;
        }
        ui.separator();
        if item(ui, "删除", "Delete") {
            self.ask_delete();
        }
        ui.separator();
        if item(ui, "选项…", "Alt+O") {
            self.dialog = Dialog::Options;
        }
    }

    fn share(&mut self, name: &str, target: &str) {
        self.share_open = false;
        if self.copy_image() {
            match open::that_detached(target) {
                Ok(()) => self.say(format!("图片已复制，在{name}里按 Ctrl+V 发送")),
                Err(_) => self.say(format!(
                    "图片已复制，但没能打开{name}，请手动打开后按 Ctrl+V"
                )),
            }
        }
    }

    fn delete_current(&mut self) {
        let Some(path) = self.list.current().cloned() else {
            return;
        };
        match trash::delete(&path) {
            Ok(()) => {
                self.list.remove_current();
                self.reset_view();
                self.say("已移到回收站");
            }
            Err(e) => self.say(format!("删除失败：{e}")),
        }
    }

    fn sync_loaders(&mut self, ctx: &egui::Context) {
        let near = self.list.nearby();
        self.images.want(&near, |p| near.iter().any(|n| n == p));
        let Some(path) = self.list.current().cloned() else {
            return;
        };
        if let Some(slot) = self.images.get_mut(&path)
            && let Slot::Ready(d) = slot
        {
            let name = file_name(&path);
            let frames = d
                .frames
                .iter()
                .map(|f| (tiles(ctx, &name, &f.image), f.delay))
                .collect();
            *slot = Slot::Shown(Box::new(Shown {
                frames,
                size: vec2(d.size[0] as f32, d.size[1] as f32),
                info: std::mem::take(&mut d.info),
                camera: std::mem::take(&mut d.camera),
            }));
            self.frame = 0;
            self.frame_start = Instant::now();
        }
        let title = format!("{} - RustKanKan", file_name(&path));
        if title != self.title {
            ctx.send_viewport_cmd(ViewportCommand::Title(title.clone()));
            self.title = title;
        }
    }

    fn shown(&self) -> Option<&Shown> {
        match self.images.get(self.list.current()?)? {
            Slot::Shown(s) => Some(s),
            _ => None,
        }
    }

    fn turned_size(&self, s: &Shown) -> Vec2 {
        if self.turns % 2 == 1 {
            vec2(s.size.y, s.size.x)
        } else {
            s.size
        }
    }

    fn fit_zoom(&self, view: Vec2, ppp: f32) -> f32 {
        let Some(s) = self.shown() else { return 1.0 };
        let r = view * ppp / self.turned_size(s);
        r.x.min(r.y).clamp(0.0001, 1.0)
    }

    fn zoom_by(&mut self, factor: f32, anchor: Vec2, view: Vec2, ppp: f32) {
        if self.shown().is_none() {
            return;
        }
        let fit = self.fit_zoom(view, ppp);
        let old = self.zoom.unwrap_or(fit);
        let new = (old * factor).clamp(MIN_ZOOM.min(fit), MAX_ZOOM);
        self.offset = zoom_offset(self.offset, anchor, new / old);
        self.zoom = Some(new);
    }

    fn keys(&mut self, ctx: &egui::Context, view: Vec2) {
        let ppp = ctx.pixels_per_point();
        if self.dialog != Dialog::None {
            return;
        }
        let hit = |keys: &[Key]| {
            ctx.input(|i| i.modifiers.is_none() && keys.iter().any(|k| i.key_pressed(*k)))
        };
        let ctrl = |key: Key| ctx.input(|i| i.modifiers.command_only() && i.key_pressed(key));
        if hit(&[Key::ArrowLeft, Key::PageUp, Key::Backspace]) {
            self.step(-1);
        }
        if hit(&[Key::ArrowRight, Key::PageDown, Key::Space]) {
            self.step(1);
        }
        if hit(&[Key::Home]) {
            self.go(0);
        }
        if hit(&[Key::End]) {
            self.go(self.list.files.len().saturating_sub(1));
        }
        let plus = ctx.input(|i| {
            !i.modifiers.command && (i.key_pressed(Key::Plus) || i.key_pressed(Key::Equals))
        });
        if plus || hit(&[Key::ArrowUp]) {
            self.zoom_by(1.25, Vec2::ZERO, view, ppp);
        }
        if hit(&[Key::ArrowDown, Key::Minus]) {
            self.zoom_by(0.8, Vec2::ZERO, view, ppp);
        }
        if hit(&[Key::Backslash]) {
            self.toggle_actual();
        }
        if hit(&[Key::F2]) {
            self.show_info = !self.show_info;
        }
        if hit(&[Key::F11]) {
            self.set_fullscreen(ctx, !self.fullscreen);
        }
        if hit(&[Key::Escape]) {
            if self.share_open {
                self.share_open = false;
            } else if self.fullscreen {
                self.set_fullscreen(ctx, false);
            }
        }
        if hit(&[Key::Delete]) && self.list.current().is_some() {
            self.ask_delete();
        }
        if ctx.input(|i| i.modifiers.alt && i.key_pressed(Key::O)) {
            self.dialog = Dialog::Options;
        }
        if ctrl(Key::O) || ctrl(Key::F) {
            self.choose_file();
        }
        if ctrl(Key::P) {
            self.print(ctx);
        }
        // Windows 下 Ctrl+C 会被转换成复制事件
        if ctx.input(|i| i.events.iter().any(|e| matches!(e, egui::Event::Copy))) {
            self.copy_image();
        }
    }

    fn wheel_pages(&mut self, ctx: &egui::Context) {
        let turns = ctx.input(|i| {
            let wheel = i.events.iter().filter_map(|e| match e {
                egui::Event::MouseWheel {
                    delta, modifiers, ..
                } if !modifiers.command => Some(delta.y),
                _ => None,
            });
            wheel.sum::<f32>()
        });
        if turns != 0.0 {
            self.step(if turns > 0.0 { -1 } else { 1 });
        }
    }

    fn toggle_actual(&mut self) {
        self.zoom = if self.zoom.is_none() { Some(1.0) } else { None };
        self.offset = Vec2::ZERO;
    }

    fn header(&mut self, ui: &mut Ui) {
        let p = palette(self.dark);
        ui.horizontal_centered(|ui| {
            ui.spacing_mut().item_spacing.x = 4.0;
            if tool(
                ui,
                &p,
                Some(Icon::Open),
                "打开",
                false,
                "打开图片（Ctrl+O）",
            )
            .clicked()
            {
                self.choose_file();
            }
            ui.add_space(8.0);
            let text = match (self.list.current(), self.shown()) {
                (Some(_), shown) => {
                    let mut t = format!(
                        "第 {} 张，共 {} 张",
                        self.list.index + 1,
                        self.list.files.len()
                    );
                    if let Some(s) = shown {
                        t = format!("{} × {}　{}　{t}", s.size.x, s.size.y, s.info[2].1);
                    }
                    t
                }
                _ => String::new(),
            };
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                if tool(ui, &p, Some(Icon::About), "", false, "关于").clicked() {
                    self.dialog = Dialog::About;
                }
                if tool(ui, &p, Some(Icon::Options), "", false, "选项（Alt+O）").clicked() {
                    self.dialog = Dialog::Options;
                }
                if tool(ui, &p, Some(Icon::Full), "", false, "全屏（F11）").clicked() {
                    self.set_fullscreen(ui.ctx(), true);
                }
                if tool(ui, &p, Some(Icon::Pin), "", self.pinned, "窗口总在最前").clicked() {
                    self.pinned = !self.pinned;
                    ui.ctx()
                        .send_viewport_cmd(ViewportCommand::WindowLevel(if self.pinned {
                            egui::WindowLevel::AlwaysOnTop
                        } else {
                            egui::WindowLevel::Normal
                        }));
                }
                let (icon, tip) = if self.dark {
                    (Icon::Sun, "切换到浅色")
                } else {
                    (Icon::Moon, "切换到深色")
                };
                if tool(ui, &p, Some(icon), "", false, tip).clicked() {
                    self.dark = !self.dark;
                    self.apply_theme(ui.ctx());
                }
                ui.add_space(8.0);
                ui.with_layout(egui::Layout::left_to_right(egui::Align::Center), |ui| {
                    if let Some(path) = self.list.current() {
                        let room = (ui.available_width() - 330.0).max(90.0);
                        ui.allocate_ui(vec2(room, 24.0), |ui| {
                            ui.add(
                                egui::Label::new(egui::RichText::new(file_name(path)).strong())
                                    .truncate(),
                            );
                        });
                        ui.add_space(6.0);
                        ui.add(
                            egui::Label::new(egui::RichText::new(text).color(p.mute).size(13.0))
                                .truncate(),
                        );
                    }
                });
            });
        });
    }

    /// 返回用户是否点了关闭。
    fn info_panel(&self, ui: &mut Ui) -> bool {
        let p = palette(self.dark);
        let closed = close_button(ui, &p, "关闭图片信息");
        let Some(s) = self.shown() else {
            ui.colored_label(p.mute, "没有可显示的信息");
            return closed;
        };
        egui::ScrollArea::vertical().show(ui, |ui| {
            for (title, rows) in [("图片信息", &s.info), ("拍摄参数", &s.camera)] {
                if rows.is_empty() {
                    continue;
                }
                ui.label(egui::RichText::new(title).strong().size(15.0));
                ui.add_space(4.0);
                for (k, v) in rows {
                    ui.horizontal_top(|ui| {
                        ui.allocate_ui_with_layout(
                            vec2(56.0, 18.0),
                            egui::Layout::left_to_right(egui::Align::Min),
                            |ui| {
                                ui.set_min_width(56.0);
                                ui.label(egui::RichText::new(*k).color(p.mute).size(13.0));
                            },
                        );
                        ui.add(egui::Label::new(egui::RichText::new(v).size(13.0)).wrap());
                    });
                }
                ui.add_space(16.0);
            }
        });
        closed
    }

    fn strip(&mut self, ui: &mut Ui) {
        let p = palette(self.dark);
        let count = self.list.files.len();
        let gap = 7.0;
        let cell = THUMB.x + gap;
        let width = ui.available_width();
        let pad = ((width - cell * count as f32 + gap) / 2.0).max(4.0);
        let mut area = egui::ScrollArea::horizontal()
            .scroll_bar_visibility(egui::scroll_area::ScrollBarVisibility::AlwaysHidden);
        if self.scroll_to_current {
            let x = pad + cell * self.list.index as f32 + THUMB.x / 2.0 - width / 2.0;
            area = area.scroll_offset(vec2(x.max(0.0), 0.0));
            self.scroll_to_current = false;
        }
        let mut clicked = None;
        area.show_viewport(ui, |ui, view| {
            let total = vec2(pad * 2.0 + cell * count as f32 - gap, 70.0);
            let (rect, _) = ui.allocate_exact_size(total, Sense::hover());
            let first = (((view.min.x - pad) / cell).floor().max(0.0) as usize).min(count);
            let last = (((view.max.x - pad) / cell).ceil().max(0.0) as usize).min(count);
            let files = &self.list.files;
            // 先加载离当前图片最近的缩略图
            let mut order: Vec<usize> = (first..last).collect();
            order.sort_by_key(|i| i.abs_diff(self.list.index));
            let wanted: Vec<PathBuf> = order.iter().map(|&i| files[i].clone()).collect();
            let keep = &files[first.saturating_sub(60)..(last + 60).min(count)];
            self.thumbs.want(&wanted, |t| keep.iter().any(|k| k == t));
            for (i, path) in files.iter().enumerate().take(last).skip(first) {
                let r = Rect::from_min_size(rect.min + vec2(pad + cell * i as f32, 8.0), THUMB);
                let resp = ui
                    .interact(r, Id::unique(("thumb", i)), Sense::click())
                    .on_hover_text(file_name(path));
                ui.painter().rect_filled(r, 6.0, p.hover);
                if let Some(t) = self.thumbs.get_mut(path) {
                    if let Thumb::Ready(img) = t {
                        *t = Thumb::Shown(ui.ctx().load_texture(
                            "thumb",
                            std::mem::take(img),
                            TextureOptions::LINEAR,
                        ));
                    }
                    match t {
                        Thumb::Shown(tex) => {
                            let s = tex.resolution_vec2();
                            let part = (THUMB / s) / (THUMB / s).max_elem();
                            let uv = Rect::from_center_size(pos2(0.5, 0.5), part);
                            ui.painter().add(
                                egui::epaint::RectShape::filled(r, 6.0, Color32::WHITE)
                                    .with_texture(tex.id(), uv),
                            );
                        }
                        _ => {
                            ui.painter().text(
                                r.center(),
                                Align2::CENTER_CENTER,
                                "无预览",
                                FontId::proportional(12.0),
                                p.mute,
                            );
                        }
                    }
                }
                if i == self.list.index {
                    ui.painter().rect_stroke(
                        r,
                        6.0,
                        Stroke::new(3.0, p.ring),
                        egui::StrokeKind::Outside,
                    );
                } else if resp.hovered() {
                    ui.painter().rect_stroke(
                        r,
                        6.0,
                        Stroke::new(1.5, p.mute),
                        egui::StrokeKind::Outside,
                    );
                }
                if resp.clicked() {
                    clicked = Some(i);
                }
            }
        });
        if let Some(i) = clicked {
            self.go(i);
            // 点到的缩略图已在眼前，不必再滚动
            self.scroll_to_current = false;
        }
    }

    fn canvas(&mut self, ui: &mut Ui) -> Rect {
        let p = palette(self.dark);
        let rect = ui.available_rect_before_wrap();
        let resp = ui.allocate_rect(rect, Sense::click_and_drag());
        let ppp = ui.ctx().pixels_per_point();
        // 给底部工具条留出位置，全屏时用满屏幕
        let view = if self.fullscreen {
            rect
        } else {
            Rect::from_min_max(rect.min + vec2(16.0, 16.0), rect.max - vec2(16.0, 76.0))
        };
        ui.painter().rect_filled(
            rect,
            0.0,
            if self.fullscreen {
                Color32::BLACK
            } else {
                self.settings.backdrop_color(p.bg)
            },
        );
        // 菜单打开时按键只用来操作菜单
        if !resp.context_menu_opened() {
            self.keys(ui.ctx(), view.size());
        }

        if resp.hovered() && self.dialog == Dialog::None {
            let (scroll, pinch, pos) = ui.input(|i| {
                (
                    i.smooth_scroll_delta.y,
                    i.zoom_delta(),
                    i.pointer.hover_pos(),
                )
            });
            // 滚轮翻页时，按住 Ctrl 仍可缩放
            let scroll = if self.settings.wheel_turns_page {
                self.wheel_pages(ui.ctx());
                0.0
            } else {
                scroll
            };
            let factor = pinch * (scroll * 0.004).exp();
            if factor != 1.0
                && let Some(pos) = pos
            {
                self.zoom_by(factor, pos - view.center(), view.size(), ppp);
            }
        }
        if resp.dragged() {
            self.offset += resp.drag_delta();
        }
        if resp.clicked() {
            self.share_open = false;
        }
        if resp.double_clicked() {
            self.set_fullscreen(ui.ctx(), !self.fullscreen);
        }
        if resp.middle_clicked() {
            self.toggle_actual();
        }
        if resp.secondary_clicked() {
            self.share_open = false;
        }
        resp.context_menu(|ui| self.context_menu(ui));

        let center_text = |t: &str| {
            // 自选背景可能很深或很浅，文字颜色跟着换
            let back = self.settings.backdrop_color(p.bg);
            let color = if self.fullscreen || back.intensity() < 0.45 {
                Color32::LIGHT_GRAY
            } else {
                Color32::from_gray(0x40)
            };
            ui.painter().text(
                view.center(),
                Align2::CENTER_CENTER,
                t,
                FontId::proportional(16.0),
                color,
            );
        };
        let Some(path) = self.list.current().cloned() else {
            center_text("把图片拖到这里，或点左上角“打开”");
            return rect;
        };
        let zoom = self.zoom.unwrap_or_else(|| self.fit_zoom(view.size(), ppp));
        match self.images.get(&path) {
            None => {
                egui::Spinner::new()
                    .paint_at(ui, Rect::from_center_size(view.center(), Vec2::splat(32.0)));
            }
            Some(Slot::Failed(e)) => center_text(e),
            Some(Slot::Ready(_)) => ui.ctx().request_repaint(),
            Some(Slot::Shown(s)) => {
                let size = self.turned_size(s) * zoom / ppp;
                self.offset = clamp_offset(self.offset, size, view.size());
                if size.x > view.width() + 1.0 || size.y > view.height() + 1.0 {
                    let icon = if resp.dragged() {
                        egui::CursorIcon::Grabbing
                    } else {
                        egui::CursorIcon::Grab
                    };
                    resp.on_hover_cursor(icon);
                }
                let area = Rect::from_center_size(view.center() + self.offset, size);
                if s.frames.len() > 1 {
                    let mut left = self.frame_start.elapsed();
                    let mut i = self.frame % s.frames.len();
                    if left >= s.frames[i].1 {
                        i = (i + 1) % s.frames.len();
                        self.frame_start = Instant::now();
                        left = Duration::ZERO;
                    }
                    self.frame = i;
                    ui.ctx()
                        .request_repaint_after(s.frames[i].1.saturating_sub(left));
                }
                for t in &s.frames[self.frame % s.frames.len()].0 {
                    let mut mesh = Mesh::with_texture(t.texture.id());
                    let (a, b) = (t.area.min, t.area.max);
                    for (q, uv) in [
                        (a, pos2(0.0, 0.0)),
                        (pos2(b.x, a.y), pos2(1.0, 0.0)),
                        (b, pos2(1.0, 1.0)),
                        (pos2(a.x, b.y), pos2(0.0, 1.0)),
                    ] {
                        let q = turn_point(q, self.turns);
                        let pos = area.min + q.to_vec2() * area.size();
                        // 对齐到屏幕像素，避免文字截图发虚和分块接缝
                        let pos = pos2((pos.x * ppp).round() / ppp, (pos.y * ppp).round() / ppp);
                        mesh.vertices.push(egui::epaint::Vertex {
                            pos,
                            uv,
                            color: Color32::WHITE,
                        });
                    }
                    mesh.add_triangle(0, 1, 2);
                    mesh.add_triangle(0, 2, 3);
                    ui.painter().with_clip_rect(rect).add(Shape::mesh(mesh));
                }
            }
        }
        rect
    }

    fn toolbar(&mut self, ctx: &egui::Context, canvas: Rect) {
        if self.list.files.is_empty() {
            return;
        }
        // 全屏时，鼠标移到下方才显示
        let near = ctx
            .input(|i| i.pointer.hover_pos())
            .is_some_and(|m| m.y > canvas.max.y - 130.0);
        if self.fullscreen && !near && !self.share_open {
            return;
        }
        let p = palette(self.dark);
        let ppp = ctx.pixels_per_point();
        let view = if self.fullscreen {
            canvas.size()
        } else {
            canvas.size() - vec2(32.0, 92.0)
        };
        let zoom = self.zoom.unwrap_or_else(|| self.fit_zoom(view, ppp));
        // 空间不够时先收起文字，再收起次要按钮，避免盖住信息面板
        let labels = canvas.width() >= 740.0;
        let compact = canvas.width() < 660.0;
        let base = pos2(canvas.center().x, canvas.max.y - 12.0);
        let bar = egui::Area::new(Id::unique("toolbar"))
            .pivot(Align2::CENTER_BOTTOM)
            .fixed_pos(base)
            .show(ctx, |ui| {
                card(&p).inner_margin(5.0).show(ui, |ui| {
                    ui.horizontal(|ui| {
                        ui.spacing_mut().item_spacing.x = 2.0;
                        if tool(ui, &p, Some(Icon::Prev), "", false, "上一张（←）").clicked()
                        {
                            self.step(-1);
                        }
                        if tool(ui, &p, Some(Icon::Next), "", false, "下一张（→）").clicked()
                        {
                            self.step(1);
                        }
                        if !compact {
                            divider(ui, &p);
                        }
                        if tool(ui, &p, Some(Icon::Minus), "", false, "缩小（↓）").clicked() {
                            self.zoom_by(0.8, Vec2::ZERO, view, ppp);
                        }
                        if !compact {
                            let (r, _) = ui.allocate_exact_size(vec2(48.0, 40.0), Sense::hover());
                            ui.painter().text(
                                r.center(),
                                Align2::CENTER_CENTER,
                                format!("{:.0}%", zoom * 100.0),
                                FontId::proportional(13.0),
                                p.ink,
                            );
                        }
                        if tool(ui, &p, Some(Icon::Plus), "", false, "放大（↑）").clicked() {
                            self.zoom_by(1.25, Vec2::ZERO, view, ppp);
                        }
                        if tool(
                            ui,
                            &p,
                            Some(Icon::Fit),
                            "",
                            self.zoom.is_none(),
                            "适应窗口（\\）",
                        )
                        .clicked()
                        {
                            self.zoom = None;
                            self.offset = Vec2::ZERO;
                        }
                        if !compact
                            && tool(
                                ui,
                                &p,
                                None,
                                "1:1",
                                self.zoom == Some(1.0),
                                "实际尺寸（\\）",
                            )
                            .clicked()
                        {
                            self.zoom = Some(1.0);
                            self.offset = Vec2::ZERO;
                        }
                        if !compact {
                            divider(ui, &p);
                        }
                        if !compact
                            && tool(ui, &p, Some(Icon::Left), "", false, "向左旋转").clicked()
                        {
                            self.rotate(false);
                        }
                        if tool(ui, &p, Some(Icon::Right), "", false, "向右旋转").clicked() {
                            self.rotate(true);
                        }
                        if !compact
                            && tool(ui, &p, Some(Icon::Trash), "", false, "删除（Delete）")
                                .clicked()
                        {
                            self.ask_delete();
                        }
                        if cfg!(windows)
                            && tool(ui, &p, Some(Icon::Print), "", false, "打印（Ctrl+P）")
                                .clicked()
                        {
                            self.print(ui.ctx());
                        }
                        if !compact {
                            divider(ui, &p);
                        }
                        if tool(
                            ui,
                            &p,
                            Some(Icon::Share),
                            if labels { "分享" } else { "" },
                            self.share_open,
                            "分享图片",
                        )
                        .clicked()
                        {
                            self.share_open = !self.share_open;
                        }
                        if tool(
                            ui,
                            &p,
                            Some(Icon::Info),
                            if labels { "信息" } else { "" },
                            self.show_info,
                            "图片信息（F2）",
                        )
                        .clicked()
                        {
                            self.show_info = !self.show_info;
                        }
                        if tool(
                            ui,
                            &p,
                            Some(Icon::Strip),
                            "",
                            self.show_strip,
                            "显示或隐藏缩略图",
                        )
                        .clicked()
                        {
                            self.show_strip = !self.show_strip;
                        }
                    });
                });
            });
        if self.share_open {
            let at = bar.response.rect.right_top() - vec2(0.0, 10.0);
            egui::Area::new(Id::unique("share"))
                .pivot(Align2::RIGHT_BOTTOM)
                .fixed_pos(at)
                .show(ctx, |ui| {
                    card(&p).inner_margin(14.0).show(ui, |ui| {
                        ui.set_width(240.0);
                        ui.label(egui::RichText::new("分享到").strong());
                        ui.spacing_mut().item_spacing = vec2(6.0, 6.0);
                        for row in [
                            [
                                ("微信", "weixin://", Brand::WeChat),
                                ("QQ", "tencent://", Brand::Qq),
                            ],
                            [
                                ("Facebook", "https://www.facebook.com/", Brand::Facebook),
                                ("X", "https://x.com/compose/post", Brand::X),
                            ],
                        ] {
                            ui.horizontal(|ui| {
                                for (name, target, brand) in row {
                                    let size = vec2(117.0, 40.0);
                                    let b = labeled(ui, &p, size, name, |ui, r, ink| {
                                        icons::draw_brand(ui.painter(), r, brand, ink);
                                    });
                                    if b.clicked() {
                                        self.share(name, target);
                                    }
                                }
                            });
                        }
                        let size = vec2(240.0, 40.0);
                        let b = labeled(ui, &p, size, "只复制图片", |ui, r, ink| {
                            icons::draw(ui.painter(), r, Icon::Copy, Stroke::new(1.6, ink));
                        });
                        if b.clicked() {
                            self.share_open = false;
                            self.copy_image();
                        }
                        ui.label(
                            egui::RichText::new("图片会自动复制，打开后按 Ctrl+V 发送。")
                                .size(12.0)
                                .color(p.mute),
                        );
                    });
                });
        }
    }

    /// 鼠标靠近左右边缘时浮出的翻页按钮；到头的一侧不显示。
    fn side_arrows(&mut self, ctx: &egui::Context, canvas: Rect) {
        if self.dialog != Dialog::None {
            return;
        }
        let Some(mouse) = ctx.input(|i| i.pointer.hover_pos()) else {
            return;
        };
        // 底部留给工具条
        let zone = Rect::from_min_max(canvas.min, canvas.max - vec2(0.0, 80.0));
        if !zone.contains(mouse) {
            return;
        }
        let reach = (canvas.width() * 0.2).min(110.0);
        if mouse.x > canvas.min.x + reach && mouse.x < canvas.max.x - reach {
            return;
        }
        let p = palette(self.dark);
        for (id, icon, tip, x, delta) in [
            ("prev", Icon::Prev, "上一张（←）", canvas.min.x + 40.0, -1),
            ("next", Icon::Next, "下一张（→）", canvas.max.x - 40.0, 1),
        ] {
            egui::Area::new(Id::unique(("side", id)))
                .pivot(Align2::CENTER_CENTER)
                .fixed_pos(pos2(x, canvas.center().y))
                .show(ctx, |ui| {
                    let (rect, resp) = ui.allocate_exact_size(Vec2::splat(52.0), Sense::click());
                    resp.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Button, true, tip));
                    let (bg, fg) = if resp.hovered() {
                        (ACCENT, Color32::WHITE)
                    } else {
                        (p.panel, p.ink)
                    };
                    let c = rect.center();
                    let shade = Color32::from_black_alpha(50);
                    ui.painter().circle_filled(c + vec2(0.0, 1.5), 25.0, shade);
                    ui.painter().circle(c, 24.0, bg, Stroke::new(1.0, p.line));
                    let area = Rect::from_center_size(c, Vec2::splat(26.0));
                    icons::draw(ui.painter(), area, icon, Stroke::new(2.2, fg));
                    if resp.on_hover_text(tip).clicked() {
                        self.step(delta);
                    }
                });
        }
    }

    fn options(&mut self, ui: &mut Ui) {
        let p = palette(self.dark);
        let before = self.settings;
        let heading = |ui: &mut Ui, text: &str| {
            ui.label(egui::RichText::new(text).strong().size(15.0));
        };
        let (mut autostart, mut register) = (None, false);
        ui.set_width(556.0);
        if close_button(ui, &p, "关闭选项") {
            self.dialog = Dialog::None;
        }
        ui.label(egui::RichText::new("选项").strong().size(20.0));
        ui.add_space(8.0);
        ui.horizontal_top(|ui| {
            ui.vertical(|ui| {
                ui.set_width(124.0);
                for (tab, name, icon) in [
                    (Tab::General, "常规", Icon::Options),
                    (Tab::View, "看图窗口", Icon::Strip),
                    (Tab::Formats, "支持格式", Icon::Formats),
                    (Tab::Look, "外观", Icon::Look),
                ] {
                    let on = self.tab == tab;
                    // 支持格式的登记目前只在 Windows 上有
                    if tab == Tab::Formats && !cfg!(windows) {
                        continue;
                    }
                    if tool(ui, &p, Some(icon), name, on, "").clicked() {
                        self.tab = tab;
                    }
                }
            });
            ui.add_space(16.0);
            ui.vertical(|ui| {
                ui.set_min_size(vec2(380.0, 400.0));
                // 让勾选框和单选圆点在深浅两种界面里都看得清
                let w = &mut ui.visuals_mut().widgets;
                for v in [&mut w.inactive, &mut w.hovered, &mut w.active] {
                    v.bg_fill = p.panel;
                    v.bg_stroke = Stroke::new(1.2, p.mute);
                    v.fg_stroke = Stroke::new(2.0, p.ring);
                }
                let s = &mut self.settings;
                match self.tab {
                    Tab::General => {
                        if cfg!(windows) {
                            heading(ui, "启动和关闭");
                            let auto = ui.checkbox(&mut self.autostart, "开机时启动，在托盘里待命");
                            if auto.changed() {
                                autostart = Some(self.autostart);
                            }
                            ui.horizontal(|ui| {
                                ui.label("点关闭按钮时");
                                ui.radio_value(&mut s.to_tray, false, "退出程序");
                                ui.radio_value(&mut s.to_tray, true, "收到系统托盘");
                            });
                            ui.add_space(12.0);
                        }
                        heading(ui, "图片");
                        ui.checkbox(&mut s.auto_orient, "按拍摄方向自动摆正照片");
                        ui.checkbox(&mut s.show_hidden, "显示隐藏的图片");
                        ui.checkbox(&mut s.confirm_delete, "删除前先确认");
                        ui.add_space(12.0);
                        heading(ui, "旋转图片后");
                        for (value, _, name) in AfterRotate::ALL {
                            ui.radio_value(&mut s.after_rotate, value, name);
                        }
                        let note = "翻到别的图片或关闭窗口时保存。动图和图标不保存。";
                        ui.label(egui::RichText::new(note).size(12.0).color(p.mute));
                    }
                    Tab::View => {
                        heading(ui, "鼠标滚轮");
                        ui.radio_value(&mut s.wheel_turns_page, false, "放大和缩小");
                        ui.radio_value(&mut s.wheel_turns_page, true, "翻页，按住 Ctrl 时缩放");
                        ui.add_space(12.0);
                        heading(ui, "显示");
                        ui.checkbox(&mut self.show_strip, "缩略图条");
                        ui.checkbox(&mut self.show_info, "图片信息");
                    }
                    Tab::Formats => {
                        heading(ui, "用 RustKanKan 打开这些图片");
                        ui.add_space(4.0);
                        egui::Grid::new("formats")
                            .num_columns(2)
                            .spacing([24.0, 8.0])
                            .show(ui, |ui| {
                                for (i, (name, extensions)) in system::GROUPS.iter().enumerate() {
                                    let mut on = s.formats & (1 << i) != 0;
                                    if ui.checkbox(&mut on, *name).changed() {
                                        s.formats ^= 1 << i;
                                    }
                                    let text = if system::USER.is_default(i) {
                                        egui::RichText::new("已是默认").color(p.ring)
                                    } else {
                                        egui::RichText::new(extensions.join("、")).color(p.mute)
                                    };
                                    ui.label(text.size(12.0));
                                    ui.end_row();
                                }
                            });
                        ui.add_space(8.0);
                        ui.horizontal(|ui| {
                            let all = (1 << system::GROUPS.len()) - 1;
                            if ui.button("全选").clicked() {
                                s.formats = all;
                            }
                            if ui.button("全不选").clicked() {
                                s.formats = 0;
                            }
                            let b = egui::RichText::new("应用并设为默认…").color(Color32::WHITE);
                            if ui.add(egui::Button::new(b).fill(ACCENT)).clicked() {
                                register = true;
                            }
                        });
                        let note = "Windows 要求由你本人确认：点“应用”后会打开系统设置，\
                                    在那里把 RustKanKan 设为默认。";
                        ui.add(
                            egui::Label::new(egui::RichText::new(note).size(12.0).color(p.mute))
                                .wrap(),
                        );
                    }
                    Tab::Look => {
                        heading(ui, "界面颜色");
                        let old = self.dark;
                        ui.radio_value(&mut self.dark, false, "浅色");
                        ui.radio_value(&mut self.dark, true, "深色");
                        if self.dark != old {
                            self.apply_theme(ui.ctx());
                        }
                        ui.add_space(12.0);
                        heading(ui, "看图背景");
                        let s = &mut self.settings;
                        for (value, _, name) in Backdrop::ALL {
                            ui.horizontal(|ui| {
                                ui.radio_value(&mut s.backdrop, value, name);
                                if value == Backdrop::Custom
                                    && ui.color_edit_button_srgb(&mut s.custom).changed()
                                {
                                    s.backdrop = Backdrop::Custom;
                                }
                            });
                        }
                    }
                }
            });
        });
        ui.add_space(8.0);
        ui.horizontal(|ui| {
            if ui
                .add_sized([120.0, 38.0], egui::Button::new("恢复默认设置"))
                .clicked()
            {
                self.settings = Settings::default();
                (self.dark, self.show_info, self.show_strip) = (false, false, true);
                if self.autostart {
                    autostart = Some(false);
                }
                self.apply_theme(ui.ctx());
            }
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                let b = egui::Button::new(egui::RichText::new("完成").color(Color32::WHITE));
                if ui.add_sized([84.0, 38.0], b.fill(ACCENT)).clicked() {
                    self.dialog = Dialog::None;
                }
            });
        });
        if let Some(on) = autostart {
            if let Err(e) = system::USER.set_autostart(on) {
                self.say(format!("开机启动没有设置成功：{e}"));
            }
            self.autostart = system::USER.autostart();
        }
        if register {
            let picked = self.settings.formats;
            let done = system::USER.register(picked).and_then(|()| {
                if picked == 0 {
                    return Ok(());
                }
                system::open_default_apps()
            });
            match done {
                Ok(()) if picked == 0 => self.say("已取消全部格式"),
                Ok(()) => {}
                Err(e) => self.say(format!("没有设置成功：{e}")),
            }
        }
        if self.settings.to_tray != before.to_tray {
            if self.settings.to_tray {
                tray::start();
            } else {
                tray::stop();
            }
        }
        if self.settings.auto_orient != before.auto_orient {
            decode::AUTO_ORIENT.store(self.settings.auto_orient, Ordering::Relaxed);
            self.images.forget_all();
            self.thumbs.forget_all();
        }
        if self.settings.show_hidden != before.show_hidden {
            self.refresh_list();
        }
    }

    fn dialogs(&mut self, ctx: &egui::Context) {
        let p = palette(self.dark);
        match self.dialog {
            Dialog::None => {}
            Dialog::Options => {
                let r = egui::Modal::new(Id::unique("options"))
                    .frame(card(&p).inner_margin(20.0))
                    .show(ctx, |ui| self.options(ui));
                if r.should_close() {
                    self.dialog = Dialog::None;
                }
            }
            Dialog::Rotated => {
                let name = self.rotated.as_ref().map(|(p, _)| file_name(p));
                let r = egui::Modal::new(Id::unique("rotated"))
                    .frame(card(&p).inner_margin(20.0))
                    .show(ctx, |ui| {
                        ui.set_width(380.0);
                        ui.label(
                            egui::RichText::new("保存旋转后的图片？")
                                .strong()
                                .size(17.0),
                        );
                        let name = egui::RichText::new(name.unwrap_or_default()).color(p.mute);
                        ui.add(egui::Label::new(name).wrap());
                        ui.label("可以在“选项”里设为自动处理。");
                        ui.add_space(8.0);
                        ui.horizontal(|ui| {
                            let main = egui::RichText::new("另存为新图片").color(Color32::WHITE);
                            let main = egui::Button::new(main).fill(ACCENT);
                            if ui.add_sized([130.0, 38.0], main).clicked() {
                                self.answer_rotation(Some(false));
                            }
                            let b = egui::Button::new("覆盖原图");
                            if ui.add_sized([110.0, 38.0], b).clicked() {
                                self.answer_rotation(Some(true));
                            }
                            let b = egui::Button::new("不保存");
                            if ui.add_sized([100.0, 38.0], b).clicked() {
                                self.answer_rotation(None);
                            }
                        });
                    });
                if r.should_close() && self.dialog == Dialog::Rotated {
                    if self.closing {
                        // 取消关闭，回到这张图片
                        (self.closing, self.quitting) = (false, false);
                        self.rotated = None;
                        self.dialog = Dialog::None;
                    } else {
                        self.answer_rotation(None);
                    }
                }
            }
            Dialog::Delete => {
                let name = self
                    .list
                    .current()
                    .map(|p| file_name(p))
                    .unwrap_or_default();
                let r = egui::Modal::new(Id::unique("delete"))
                    .frame(card(&p).inner_margin(20.0))
                    .show(ctx, |ui| {
                        ui.set_width(320.0);
                        ui.label(egui::RichText::new("删除这张图片？").strong().size(17.0));
                        ui.add(egui::Label::new(egui::RichText::new(name).color(p.mute)).wrap());
                        ui.label("图片会移到回收站，可以还原。");
                        ui.add_space(8.0);
                        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                            let b = egui::Button::new(
                                egui::RichText::new("删除").color(Color32::WHITE),
                            )
                            .fill(ACCENT);
                            let enter = ui.input(|i| i.key_pressed(Key::Enter));
                            if ui.add_sized([84.0, 38.0], b).clicked() || enter {
                                self.dialog = Dialog::None;
                                self.delete_current();
                            }
                            if ui
                                .add_sized([84.0, 38.0], egui::Button::new("取消"))
                                .clicked()
                            {
                                self.dialog = Dialog::None;
                            }
                        });
                    });
                if r.should_close() {
                    self.dialog = Dialog::None;
                }
            }
            Dialog::About => {
                let r = egui::Modal::new(Id::unique("about"))
                    .frame(card(&p).inner_margin(20.0))
                    .show(ctx, |ui| {
                        ui.set_width(340.0);
                        ui.label(egui::RichText::new("RustKanKan").strong().size(24.0));
                        ui.colored_label(p.mute, format!("版本 {}", env!("CARGO_PKG_VERSION")));
                        ui.add_space(8.0);
                        ui.label("开发者：大佬AI论坛");
                        ui.hyperlink(SITE);
                        ui.add_space(12.0);
                        ui.horizontal(|ui| {
                            for name in ["检查更新", "意见反馈"] {
                                if ui
                                    .add_sized([96.0, 38.0], egui::Button::new(name))
                                    .clicked()
                                    && open::that_detached(SITE).is_err()
                                {
                                    self.say("没能打开浏览器");
                                }
                            }
                            if ui
                                .add_sized([84.0, 38.0], egui::Button::new("关闭"))
                                .clicked()
                            {
                                self.dialog = Dialog::None;
                            }
                        });
                    });
                if r.should_close() {
                    self.dialog = Dialog::None;
                }
            }
        }
    }

    fn show_toast(&mut self, ctx: &egui::Context, canvas: Rect) {
        let Some((text, since)) = &self.toast else {
            return;
        };
        let life = Duration::from_millis(2600);
        let Some(left) = life.checked_sub(since.elapsed()) else {
            self.toast = None;
            return;
        };
        ctx.request_repaint_after(left);
        egui::Area::new(Id::unique("toast"))
            .order(egui::Order::Tooltip)
            .interactable(false)
            .pivot(Align2::CENTER_TOP)
            .fixed_pos(pos2(canvas.center().x, canvas.min.y + 18.0))
            .show(ctx, |ui| {
                Frame::new()
                    .fill(Color32::from_rgb(0x24, 0x27, 0x2c))
                    .corner_radius(10.0)
                    .inner_margin(12.0)
                    .show(ui, |ui| {
                        ui.add(
                            egui::Label::new(egui::RichText::new(text).color(Color32::WHITE))
                                .extend(),
                        );
                    });
            });
    }
}

fn card(p: &Palette) -> Frame {
    Frame::new()
        .fill(p.panel)
        .stroke(Stroke::new(1.0, p.line))
        .corner_radius(14.0)
        .shadow(egui::Shadow {
            offset: [0, 6],
            blur: 22,
            spread: 0,
            color: Color32::from_black_alpha(50),
        })
}

fn divider(ui: &mut Ui, p: &Palette) {
    let (r, _) = ui.allocate_exact_size(vec2(11.0, 40.0), Sense::hover());
    ui.painter().vline(
        r.center().x,
        r.center().y - 11.0..=r.center().y + 11.0,
        Stroke::new(1.0, p.line),
    );
}

/// 放在面板右上角的关闭按钮，不占排版位置。
fn close_button(ui: &mut Ui, p: &Palette, tip: &str) -> bool {
    let area = ui.max_rect();
    let center = pos2(area.max.x - 10.0, area.min.y + 10.0);
    let rect = Rect::from_center_size(center, Vec2::splat(30.0));
    let resp = ui
        .interact(rect, ui.scope_id().with("close"), Sense::click())
        .on_hover_text(tip);
    resp.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Button, true, tip));
    if resp.hovered() || resp.has_focus() {
        ui.painter().rect_filled(rect, 8.0, p.hover);
    }
    let icon = Rect::from_center_size(center, Vec2::splat(18.0));
    icons::draw(ui.painter(), icon, Icon::Close, Stroke::new(1.6, p.ink));
    resp.clicked()
}

/// 有底色的按钮，图标和文字一起居中。
fn labeled(
    ui: &mut Ui,
    p: &Palette,
    size: Vec2,
    label: &str,
    draw: impl FnOnce(&Ui, Rect, Color32),
) -> egui::Response {
    let (rect, resp) = ui.allocate_exact_size(size, Sense::click());
    resp.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Button, true, label));
    let ink = p.ink;
    ui.painter().rect_filled(rect, 8.0, p.hover);
    if resp.hovered() || resp.has_focus() {
        ui.painter().rect_stroke(
            rect,
            8.0,
            Stroke::new(1.5, p.ring),
            egui::StrokeKind::Inside,
        );
    }
    let text = ui
        .painter()
        .layout_no_wrap(label.into(), FontId::proportional(14.0), ink);
    let left = rect.center().x - (20.0 + 8.0 + text.size().x) / 2.0;
    let icon = Rect::from_center_size(pos2(left + 10.0, rect.center().y), Vec2::splat(20.0));
    draw(ui, icon, ink);
    let y = rect.center().y - text.size().y / 2.0;
    ui.painter().galley(pos2(left + 28.0, y), text, ink);
    resp
}

fn tool(
    ui: &mut Ui,
    p: &Palette,
    icon: Option<Icon>,
    label: &str,
    on: bool,
    tip: &str,
) -> egui::Response {
    let font = FontId::proportional(14.0);
    let text = (!label.is_empty()).then(|| {
        ui.painter()
            .layout_no_wrap(label.into(), font, Color32::PLACEHOLDER)
    });
    let text_w = text.as_ref().map_or(0.0, |t| t.size().x);
    let width = match (icon.is_some(), text.is_some()) {
        (true, true) => 12.0 + 20.0 + 6.0 + text_w + 12.0,
        _ => (text_w + 16.0).max(40.0),
    };
    let (rect, resp) = ui.allocate_exact_size(vec2(width, 40.0), Sense::click());
    let name = if label.is_empty() { tip } else { label };
    resp.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Button, true, name));
    let (bg, fg) = match (on, resp.hovered()) {
        (true, _) => (ACCENT, Color32::WHITE),
        (false, true) => (p.hover, p.ink),
        _ => (Color32::TRANSPARENT, p.ink),
    };
    ui.painter().rect_filled(rect, 10.0, bg);
    if resp.has_focus() {
        ui.painter().rect_stroke(
            rect,
            10.0,
            Stroke::new(2.0, p.ring),
            egui::StrokeKind::Inside,
        );
    }
    let mut x = rect.min.x + 12.0;
    if let Some(icon) = icon {
        let cx = if text.is_some() {
            x + 10.0
        } else {
            rect.center().x
        };
        let r = Rect::from_center_size(pos2(cx, rect.center().y), Vec2::splat(20.0));
        icons::draw(ui.painter(), r, icon, Stroke::new(1.6, fg));
        x += 26.0;
    } else {
        x = rect.center().x - text_w / 2.0;
    }
    if let Some(t) = text {
        let y = rect.center().y - t.size().y / 2.0;
        ui.painter().galley(pos2(x, y), t, fg);
    }
    if tip.is_empty() {
        resp
    } else {
        resp.on_hover_text(tip)
    }
}

impl eframe::App for Viewer {
    /// 窗口收在托盘里时也会运行。
    fn logic(&mut self, ctx: &egui::Context, _frame: &mut eframe::Frame) {
        for event in tray::take() {
            self.on_tray(event);
        }
        self.check_printing();
        self.check_close(ctx);
    }

    fn ui(&mut self, ui: &mut Ui, _frame: &mut eframe::Frame) {
        let ctx = ui.ctx().clone();
        let dropped = ctx.input(|i| i.raw.dropped_files.first().map(|f| f.path().to_path_buf()));
        if let Some(path) = dropped {
            self.open_path(&path);
        }
        if std::mem::take(&mut self.pick) {
            self.choose_file();
        }
        self.check_saving(false);
        self.sync_loaders(&ctx);
        let p = palette(self.dark);
        let bar = |margin: f32| {
            Frame::new()
                .fill(p.panel)
                .inner_margin(egui::Margin::symmetric(margin as i8, 0))
        };
        if !self.fullscreen {
            Panel::top("header")
                .exact_size(48.0)
                .frame(bar(10.0))
                .show(ui, |ui| self.header(ui));
            if self.show_info {
                Panel::right("info")
                    .exact_size(260.0)
                    .resizable(false)
                    .frame(Frame::new().fill(p.panel).inner_margin(18.0))
                    .show(ui, |ui| {
                        if self.info_panel(ui) {
                            self.show_info = false;
                        }
                    });
            }
            if self.show_strip && self.list.files.len() > 1 {
                Panel::bottom("strip")
                    .exact_size(76.0)
                    .frame(bar(8.0))
                    .show(ui, |ui| self.strip(ui));
            }
        }
        let canvas = egui::CentralPanel::default()
            .frame(Frame::NONE)
            .show(ui, |ui| self.canvas(ui))
            .inner;
        self.side_arrows(&ctx, canvas);
        self.toolbar(&ctx, canvas);
        self.dialogs(&ctx);
        self.show_toast(&ctx, canvas);
    }

    fn save(&mut self, storage: &mut dyn eframe::Storage) {
        for (key, on) in [
            ("dark", self.dark),
            ("info", self.show_info),
            ("strip", self.show_strip),
        ] {
            storage.set_string(key, if on { "1" } else { "0" }.into());
        }
        self.settings.save(storage);
        // 最小化时 eframe 会把窗口记成 0 大小，下次打开就只剩一小块，所以换回之前的
        let small = self.ctx.input(|i| i.viewport().minimized == Some(true));
        if small || self.hidden {
            match &self.place {
                Some(place) => storage.set_string(PLACE, place.clone()),
                None => storage.remove_string(PLACE),
            }
        } else {
            self.place = storage.get_string(PLACE);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn rotation_maps_corners() {
        // 顺时针转一次：左上角到右上角
        assert_eq!(turn_point(pos2(0.0, 0.0), 1), pos2(1.0, 0.0));
        assert_eq!(turn_point(pos2(0.0, 0.0), 2), pos2(1.0, 1.0));
        assert_eq!(turn_point(pos2(0.0, 0.0), 3), pos2(0.0, 1.0));
        let p = pos2(0.2, 0.7);
        let back = turn_point(turn_point(p, 1), 3);
        assert!((back - p).length() < 1e-5);
    }

    #[test]
    fn zoom_keeps_point_under_cursor() {
        let (offset, cursor, ratio) = (vec2(10.0, -5.0), vec2(120.0, 40.0), 1.5);
        let before = cursor - offset;
        let after = (cursor - zoom_offset(offset, cursor, ratio)) / ratio;
        assert!((before - after).length() < 1e-3);
    }

    #[test]
    fn offset_is_limited_to_edges() {
        let view = vec2(100.0, 100.0);
        assert_eq!(
            clamp_offset(vec2(500.0, 500.0), vec2(300.0, 50.0), view),
            vec2(100.0, 0.0)
        );
    }
}
