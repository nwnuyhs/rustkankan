//! 在 Windows 里登记开机启动和支持的格式。只写当前用户的设置，不需要管理员权限。

/// 选项里“支持格式”的一项：名称和包含的扩展名。
pub const GROUPS: [(&str, &[&str]); 10] = [
    ("JPG", &["jpg", "jpeg", "jpe", "jfif"]),
    ("PNG", &["png"]),
    ("GIF", &["gif"]),
    ("BMP", &["bmp", "dib"]),
    ("WebP", &["webp"]),
    ("TIFF", &["tif", "tiff"]),
    ("ICO", &["ico"]),
    ("TGA", &["tga"]),
    ("PNM", &["pnm", "pbm", "pgm", "ppm"]),
    ("QOI", &["qoi"]),
];

#[cfg(windows)]
pub use imp::*;

#[cfg(windows)]
mod imp {
    use super::GROUPS;
    use windows::Win32::System::Registry::{
        HKEY_CURRENT_USER, REG_SZ, RRF_RT_REG_BINARY, RRF_RT_REG_SZ, RegDeleteKeyValueW,
        RegDeleteTreeW, RegGetValueW, RegSetKeyValueW,
    };
    use windows::Win32::UI::Shell::{SHCNE_ASSOCCHANGED, SHCNF_IDLIST, SHChangeNotify};
    use windows::core::{HSTRING, PCWSTR};

    const NAME: &str = "RustKanKan";
    const PROG_ID: &str = "RustKanKan.Image";
    const RUN: &str = r"Software\Microsoft\Windows\CurrentVersion\Run";
    /// 任务管理器“启动应用”里的开关。
    const APPROVED: &str =
        r"Software\Microsoft\Windows\CurrentVersion\Explorer\StartupApproved\Run";

    /// 当前用户注册表中的一块区域；`root` 平时为空，测试时指向单独的位置。
    pub struct Registry {
        root: String,
    }

    pub const USER: Registry = Registry {
        root: String::new(),
    };

    impl Registry {
        fn key(&self, key: &str) -> HSTRING {
            HSTRING::from(format!("{}{key}", self.root))
        }

        fn set(&self, key: &str, name: &str, value: &str) -> Result<(), String> {
            let text: Vec<u16> = value.encode_utf16().chain([0]).collect();
            // SAFETY: `text` 在调用期间有效，长度按字节给出。
            unsafe {
                RegSetKeyValueW(
                    HKEY_CURRENT_USER,
                    &self.key(key),
                    &HSTRING::from(name),
                    REG_SZ.0,
                    Some(text.as_ptr().cast()),
                    (text.len() * 2) as u32,
                )
            }
            .ok()
            .map_err(|e| e.message())
        }

        fn get(&self, key: &str, name: &str) -> Option<String> {
            let mut text = [0u16; 1024];
            let mut size = size_of_val(&text) as u32;
            // SAFETY: `size` 是缓冲区的字节数，系统不会写得更多。
            unsafe {
                RegGetValueW(
                    HKEY_CURRENT_USER,
                    &self.key(key),
                    &HSTRING::from(name),
                    RRF_RT_REG_SZ,
                    None,
                    Some(text.as_mut_ptr().cast()),
                    Some(&mut size),
                )
            }
            .ok()
            .ok()?;
            let end = text.iter().position(|c| *c == 0).unwrap_or(text.len());
            Some(String::from_utf16_lossy(&text[..end]))
        }

        fn remove(&self, key: &str, name: &str) {
            // SAFETY: 只删除指定的一项；本来就没有时忽略。
            let _ = unsafe {
                RegDeleteKeyValueW(HKEY_CURRENT_USER, &self.key(key), &HSTRING::from(name))
            };
        }

        /// 删除我们自己建立的整个键。
        fn remove_tree(&self, key: &str) {
            debug_assert!(!key.is_empty());
            // SAFETY: 调用处只传入本程序专用的键。
            let _ = unsafe { RegDeleteTreeW(HKEY_CURRENT_USER, &self.key(key)) };
        }

        fn blocked_in_task_manager(&self) -> bool {
            let mut data = [0u8; 12];
            let mut size = data.len() as u32;
            // SAFETY: `size` 是缓冲区的字节数。
            let read = unsafe {
                RegGetValueW(
                    HKEY_CURRENT_USER,
                    &self.key(APPROVED),
                    &HSTRING::from(NAME),
                    RRF_RT_REG_BINARY,
                    None,
                    Some(data.as_mut_ptr().cast()),
                    Some(&mut size),
                )
            };
            read.is_ok() && data[0] & 1 == 1
        }

        pub fn autostart(&self) -> bool {
            self.get(RUN, NAME).is_some() && !self.blocked_in_task_manager()
        }

        pub fn set_autostart(&self, on: bool) -> Result<(), String> {
            self.remove(APPROVED, NAME);
            if on {
                self.set(RUN, NAME, &format!("\"{}\" --tray", program()?))
            } else {
                self.remove(RUN, NAME);
                Ok(())
            }
        }

        /// 登记选中的格式，取消没选中的。`picked` 的每一位对应 `GROUPS` 的一项。
        pub fn register(&self, picked: u32) -> Result<(), String> {
            let exe = program()?;
            let class = format!(r"Software\Classes\{PROG_ID}");
            let app = format!(r"Software\{NAME}\Capabilities");
            self.remove_tree(&app);
            for (i, (_, extensions)) in GROUPS.iter().enumerate() {
                for ext in *extensions {
                    let with = format!(r"Software\Classes\.{ext}\OpenWithProgids");
                    if picked & (1 << i) != 0 {
                        self.set(&with, PROG_ID, "")?;
                        self.set(
                            &format!(r"{app}\FileAssociations"),
                            &format!(".{ext}"),
                            PROG_ID,
                        )?;
                    } else {
                        self.remove(&with, PROG_ID);
                    }
                }
            }
            if picked == 0 {
                self.remove("Software\\RegisteredApplications", NAME);
                self.remove_tree(&class);
            } else {
                self.set(&class, "", "图片")?;
                self.set(
                    &format!(r"{class}\DefaultIcon"),
                    "",
                    &format!("\"{exe}\",0"),
                )?;
                self.set(
                    &format!(r"{class}\shell\open\command"),
                    "",
                    &format!("\"{exe}\" \"%1\""),
                )?;
                self.set(&app, "ApplicationName", NAME)?;
                self.set(&app, "ApplicationDescription", "轻快的看图软件")?;
                self.set("Software\\RegisteredApplications", NAME, &app)?;
            }
            // SAFETY: 只通知资源管理器刷新图标和打开方式。
            unsafe { SHChangeNotify(SHCNE_ASSOCCHANGED, SHCNF_IDLIST, None, None) };
            Ok(())
        }

        /// 现在已经登记的格式，每一位对应 `GROUPS` 的一项。
        fn registered(&self) -> u32 {
            let links = format!(r"Software\{NAME}\Capabilities\FileAssociations");
            GROUPS.iter().enumerate().fold(0, |picked, (i, (_, ext))| {
                let on = self.get(&links, &format!(".{}", ext[0])).is_some();
                picked | u32::from(on) << i
            })
        }

        /// 安装后登记，让右键“打开方式”里有 RustKanKan；升级时保留用户选过的格式。
        pub fn register_on_install(&self, usual: u32) -> Result<(), String> {
            let picked = self.registered();
            self.register(if picked == 0 { usual } else { picked })
        }

        /// 这一项的主要扩展名现在是否默认由 RustKanKan 打开。
        pub fn is_default(&self, group: usize) -> bool {
            let ext = GROUPS[group].1[0];
            let key = format!(
                r"Software\Microsoft\Windows\CurrentVersion\Explorer\FileExts\.{ext}\UserChoice"
            );
            self.get(&key, "ProgId").is_some_and(|id| id == PROG_ID)
        }
    }

    fn program() -> Result<String, String> {
        let path = std::env::current_exe().map_err(|e| e.to_string())?;
        path.into_os_string()
            .into_string()
            .map_err(|_| "程序所在文件夹的名字无法识别".into())
    }

    /// 打开系统设置里 RustKanKan 的默认应用页面。
    pub fn open_default_apps() -> Result<(), String> {
        use windows::Win32::UI::Shell::ShellExecuteW;
        use windows::Win32::UI::WindowsAndMessaging::SW_SHOWNORMAL;
        let page = HSTRING::from(format!("ms-settings:defaultapps?registeredAppUser={NAME}"));
        // SAFETY: 参数是有效的字符串。
        let code = unsafe {
            ShellExecuteW(
                None,
                None,
                &page,
                PCWSTR::null(),
                PCWSTR::null(),
                SW_SHOWNORMAL,
            )
        };
        if code.0 as isize > 32 {
            Ok(())
        } else {
            Err("打不开系统设置".into())
        }
    }

    #[cfg(test)]
    mod tests {
        use super::*;

        struct Temp(Registry);
        impl Drop for Temp {
            fn drop(&mut self) {
                let root = self.0.root.trim_end_matches('\\').to_owned();
                USER.remove_tree(&root);
            }
        }
        fn temp(name: &str) -> Temp {
            let root = format!("Software\\RustKanKanTest-{name}-{}\\", std::process::id());
            Temp(Registry { root })
        }

        #[test]
        fn autostart_turns_on_and_off() {
            let t = temp("run");
            let r = &t.0;
            assert!(!r.autostart());
            r.set_autostart(true).unwrap();
            assert!(r.autostart());
            assert!(r.get(RUN, NAME).unwrap().ends_with(".exe\" --tray"));
            r.set_autostart(false).unwrap();
            assert!(!r.autostart());
        }

        #[test]
        fn install_registers_usual_formats_but_keeps_earlier_choice() {
            let t = temp("install");
            let r = &t.0;
            r.register_on_install(0b11_1111).unwrap();
            assert_eq!(r.registered(), 0b11_1111);
            let jpg = r"Software\Classes\.jpg\OpenWithProgids";
            assert!(r.get(jpg, PROG_ID).is_some());
            r.register(0b101).unwrap();
            r.register_on_install(0b11_1111).unwrap();
            assert_eq!(r.registered(), 0b101);
        }

        #[test]
        fn formats_register_and_leave_nothing_behind() {
            let t = temp("formats");
            let r = &t.0;
            let links = format!(r"Software\{NAME}\Capabilities\FileAssociations");
            // 别的软件的登记不能动
            let png = r"Software\Classes\.png\OpenWithProgids";
            r.set(png, "Other.Image", "").unwrap();
            r.register(0b11).unwrap();
            assert_eq!(r.get(&links, ".jpeg").as_deref(), Some(PROG_ID));
            assert_eq!(r.get(&links, ".png").as_deref(), Some(PROG_ID));
            assert!(r.get(&links, ".gif").is_none());
            r.register(0b01).unwrap();
            assert!(r.get(&links, ".png").is_none() && r.get(png, PROG_ID).is_none());
            r.register(0).unwrap();
            assert!(r.get(&links, ".jpg").is_none());
            assert!(r.get(r"Software\RegisteredApplications", NAME).is_none());
            let class = format!(r"Software\Classes\{PROG_ID}\shell\open\command");
            assert!(r.get(&class, "").is_none());
            assert!(r.get(png, "Other.Image").is_some());
        }
    }
}

#[cfg(not(windows))]
pub use stub::*;

#[cfg(not(windows))]
mod stub {
    pub struct Registry;
    pub const USER: Registry = Registry;
    const ONLY: &str = "目前只支持 Windows";
    impl Registry {
        pub fn autostart(&self) -> bool {
            false
        }
        pub fn set_autostart(&self, _: bool) -> Result<(), String> {
            Err(ONLY.into())
        }
        pub fn register(&self, _: u32) -> Result<(), String> {
            Err(ONLY.into())
        }
        pub fn register_on_install(&self, _: u32) -> Result<(), String> {
            Err(ONLY.into())
        }
        pub fn is_default(&self, _: usize) -> bool {
            false
        }
    }
    pub fn open_default_apps() -> Result<(), String> {
        Err(ONLY.into())
    }
}

#[cfg(test)]
mod tests {
    use super::GROUPS;
    use crate::list::EXTENSIONS;

    #[test]
    fn groups_cover_exactly_what_we_can_open() {
        let mut all: Vec<_> = GROUPS.iter().flat_map(|(_, e)| e.iter().copied()).collect();
        let mut known = EXTENSIONS.to_vec();
        all.sort();
        known.sort();
        assert_eq!(all, known);
    }
}
