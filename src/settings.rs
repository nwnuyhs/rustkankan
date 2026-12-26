//! 选项窗口里的设置，随程序一起保存。

use eframe::Storage;
use eframe::egui::Color32;

/// 旋转图片后，离开这张图片时怎么处理。
#[derive(Clone, Copy, PartialEq, Debug)]
pub enum AfterRotate {
    Ask,
    SaveAs,
    Overwrite,
    Discard,
}

impl AfterRotate {
    pub const ALL: [(Self, &str, &str); 4] = [
        (Self::Ask, "ask", "每次询问"),
        (Self::SaveAs, "copy", "另存为新图片，原图不变"),
        (Self::Overwrite, "overwrite", "直接覆盖原图"),
        (Self::Discard, "discard", "不保存，只改变显示"),
    ];
}

/// 看图区域的背景。
#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Backdrop {
    Auto,
    White,
    Gray,
    Black,
    Custom,
}

impl Backdrop {
    pub const ALL: [(Self, &str, &str); 5] = [
        (Self::Auto, "auto", "跟随界面颜色"),
        (Self::White, "white", "白色"),
        (Self::Gray, "gray", "灰色"),
        (Self::Black, "black", "黑色"),
        (Self::Custom, "custom", "自选颜色"),
    ];
}

#[derive(Clone, Copy, PartialEq, Debug)]
pub struct Settings {
    /// 点关闭按钮时收到托盘，不退出。
    pub to_tray: bool,
    /// 在“支持格式”里勾选的项目，每一位对应 `system::GROUPS` 的一项。
    pub formats: u32,
    pub show_hidden: bool,
    pub auto_orient: bool,
    pub confirm_delete: bool,
    pub wheel_turns_page: bool,
    pub after_rotate: AfterRotate,
    pub backdrop: Backdrop,
    pub custom: [u8; 3],
}

impl Default for Settings {
    fn default() -> Self {
        Self {
            to_tray: false,
            // 常见的六种：JPG、PNG、GIF、BMP、WebP、TIFF
            formats: 0b11_1111,
            show_hidden: false,
            auto_orient: true,
            confirm_delete: true,
            wheel_turns_page: false,
            after_rotate: AfterRotate::Ask,
            backdrop: Backdrop::Auto,
            custom: [0x3a, 0x4a, 0x5c],
        }
    }
}

fn pick<T: Copy + PartialEq>(all: &[(T, &str, &str)], text: Option<String>, default: T) -> T {
    text.and_then(|t| all.iter().find(|(_, key, _)| *key == t))
        .map_or(default, |(v, ..)| *v)
}

fn key_of<T: Copy + PartialEq>(all: &[(T, &'static str, &str)], value: T) -> &'static str {
    all.iter()
        .find(|(v, ..)| *v == value)
        .map_or("", |(_, key, _)| key)
}

impl Settings {
    /// 读取设置；缺少或无法识别的项目用默认值。
    pub fn load(storage: Option<&dyn Storage>) -> Self {
        let d = Self::default();
        let get = |key: &str| storage.and_then(|s| s.get_string(key));
        let flag = |key: &str, default: bool| get(key).map_or(default, |v| v == "1");
        let custom = get("backdrop_color")
            .and_then(|v| u32::from_str_radix(&v, 16).ok())
            .map_or(d.custom, |v| [(v >> 16) as u8, (v >> 8) as u8, v as u8]);
        Self {
            to_tray: flag("to_tray", d.to_tray),
            formats: get("formats")
                .and_then(|v| v.parse().ok())
                .unwrap_or(d.formats),
            show_hidden: flag("show_hidden", d.show_hidden),
            auto_orient: flag("auto_orient", d.auto_orient),
            confirm_delete: flag("confirm_delete", d.confirm_delete),
            wheel_turns_page: flag("wheel_turns_page", d.wheel_turns_page),
            after_rotate: pick(&AfterRotate::ALL, get("after_rotate"), d.after_rotate),
            backdrop: pick(&Backdrop::ALL, get("backdrop"), d.backdrop),
            custom,
        }
    }

    pub fn save(&self, storage: &mut dyn Storage) {
        storage.set_string("formats", self.formats.to_string());
        for (key, on) in [
            ("to_tray", self.to_tray),
            ("show_hidden", self.show_hidden),
            ("auto_orient", self.auto_orient),
            ("confirm_delete", self.confirm_delete),
            ("wheel_turns_page", self.wheel_turns_page),
        ] {
            storage.set_string(key, if on { "1" } else { "0" }.into());
        }
        let rotate = key_of(&AfterRotate::ALL, self.after_rotate);
        storage.set_string("after_rotate", rotate.into());
        let backdrop = key_of(&Backdrop::ALL, self.backdrop);
        storage.set_string("backdrop", backdrop.into());
        let [r, g, b] = self.custom;
        storage.set_string("backdrop_color", format!("{r:02x}{g:02x}{b:02x}"));
    }

    /// 背景颜色；`auto` 是当前界面自带的底色。
    pub fn backdrop_color(&self, auto: Color32) -> Color32 {
        let [r, g, b] = self.custom;
        match self.backdrop {
            Backdrop::Auto => auto,
            Backdrop::White => Color32::WHITE,
            Backdrop::Gray => Color32::from_gray(0x80),
            Backdrop::Black => Color32::BLACK,
            Backdrop::Custom => Color32::from_rgb(r, g, b),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::HashMap;

    #[derive(Default)]
    struct Memory(HashMap<String, String>);

    impl Storage for Memory {
        fn get_string(&self, key: &str) -> Option<String> {
            self.0.get(key).cloned()
        }
        fn set_string(&mut self, key: &str, value: String) {
            self.0.insert(key.into(), value);
        }
        fn remove_string(&mut self, key: &str) {
            self.0.remove(key);
        }
        fn flush(&mut self) {}
    }

    #[test]
    fn settings_survive_restart_and_bad_values() {
        assert_eq!(Settings::load(None), Settings::default());
        let changed = Settings {
            to_tray: true,
            formats: 5,
            show_hidden: true,
            auto_orient: false,
            confirm_delete: false,
            wheel_turns_page: true,
            after_rotate: AfterRotate::Overwrite,
            backdrop: Backdrop::Custom,
            custom: [1, 0xab, 3],
        };
        let mut m = Memory::default();
        changed.save(&mut m);
        assert_eq!(Settings::load(Some(&m)), changed);
        m.set_string("after_rotate", "看不懂".into());
        assert_eq!(Settings::load(Some(&m)).after_rotate, AfterRotate::Ask);
    }
}
