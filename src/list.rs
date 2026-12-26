//! 同文件夹图片列表。

use std::path::{Path, PathBuf};

pub const EXTENSIONS: &[&str] = &[
    "jpg", "jpeg", "jpe", "jfif", "png", "gif", "bmp", "dib", "webp", "tif", "tiff", "ico", "tga",
    "pnm", "pbm", "pgm", "ppm", "qoi",
];

pub fn is_image(path: &Path) -> bool {
    path.extension()
        .and_then(|e| e.to_str())
        .is_some_and(|e| EXTENSIONS.iter().any(|x| x.eq_ignore_ascii_case(e)))
}

#[cfg(windows)]
fn is_hidden(path: &Path) -> bool {
    use std::os::windows::fs::MetadataExt;
    const HIDDEN: u32 = 2;
    std::fs::metadata(path).is_ok_and(|m| m.file_attributes() & HIDDEN != 0)
}

#[cfg(not(windows))]
fn is_hidden(path: &Path) -> bool {
    file_name(path).starts_with('.')
}

pub fn file_name(path: &Path) -> String {
    path.file_name()
        .unwrap_or_default()
        .to_string_lossy()
        .into_owned()
}

#[derive(Default)]
pub struct ImageList {
    pub files: Vec<PathBuf>,
    pub index: usize,
}

impl ImageList {
    /// 打开文件或文件夹。直接指定的文件即使扩展名陌生也会保留，交给解码器判断。
    pub fn open(path: &Path, show_hidden: bool) -> std::io::Result<Self> {
        let path = std::path::absolute(path)?;
        let is_dir = std::fs::metadata(&path)?.is_dir();
        let dir = if is_dir {
            path.as_path()
        } else {
            path.parent().unwrap_or(&path)
        };
        let mut files: Vec<PathBuf> = match std::fs::read_dir(dir) {
            Ok(rd) => rd
                .flatten()
                .map(|e| e.path())
                .filter(|p| is_image(p) && p.is_file() && (show_hidden || !is_hidden(p)))
                .collect(),
            Err(e) if is_dir => return Err(e),
            Err(_) => Vec::new(),
        };
        if !is_dir && !files.contains(&path) {
            files.push(path.clone());
        }
        files.sort_by(|a, b| natord::compare_ignore_case(&file_name(a), &file_name(b)));
        let index = files.iter().position(|p| *p == path).unwrap_or(0);
        Ok(Self { files, index })
    }

    pub fn current(&self) -> Option<&PathBuf> {
        self.files.get(self.index)
    }

    /// 移动 `delta` 张，到头停住。返回是否移动。
    pub fn step(&mut self, delta: isize) -> bool {
        let last = self.files.len().saturating_sub(1);
        self.go(self.index.saturating_add_signed(delta).min(last))
    }

    pub fn go(&mut self, index: usize) -> bool {
        let moved = index < self.files.len() && index != self.index;
        if moved {
            self.index = index;
        }
        moved
    }

    pub fn remove_current(&mut self) {
        if self.index < self.files.len() {
            self.files.remove(self.index);
            self.index = self.index.min(self.files.len().saturating_sub(1));
        }
    }

    /// 需要保留在内存中的图片：当前、后两张、前一张，按加载优先级排列。
    pub fn nearby(&self) -> Vec<PathBuf> {
        [0isize, 1, -1, 2]
            .iter()
            .filter_map(|d| self.index.checked_add_signed(*d))
            .filter_map(|i| self.files.get(i).cloned())
            .collect()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn temp(name: &str, files: &[&str]) -> PathBuf {
        let dir = std::env::temp_dir().join(format!("rkk-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        for f in files {
            std::fs::write(dir.join(f), b"x").unwrap();
        }
        dir
    }

    #[test]
    fn natural_order_and_filter() {
        let d = temp("order", &["图10.jpg", "图2.JPG", "图1.png", "说明.txt"]);
        let l = ImageList::open(&d.join("图2.JPG"), false).unwrap();
        let names: Vec<_> = l.files.iter().map(|p| file_name(p)).collect();
        assert_eq!(names, ["图1.png", "图2.JPG", "图10.jpg"]);
        assert_eq!(l.index, 1);
    }

    #[test]
    fn stepping_stops_at_ends() {
        let d = temp("step", &["1.png", "2.png", "3.png"]);
        let mut l = ImageList::open(&d, false).unwrap();
        assert!(!l.step(-1));
        assert!(l.step(5));
        assert_eq!(l.index, 2);
        assert!(!l.step(1));
        l.remove_current();
        assert_eq!(l.index, 1);
        l.remove_current();
        l.remove_current();
        assert!(l.current().is_none());
        l.remove_current();
        assert!(!l.step(1));
        assert!(l.nearby().is_empty());
    }

    #[cfg(windows)]
    #[test]
    fn hidden_files_follow_setting() {
        let d = temp("hidden", &["a.png", "b.png"]);
        let done = std::process::Command::new("attrib")
            .arg("+h")
            .arg(d.join("b.png"))
            .status()
            .unwrap();
        assert!(done.success());
        assert_eq!(ImageList::open(&d, false).unwrap().files.len(), 1);
        assert_eq!(ImageList::open(&d, true).unwrap().files.len(), 2);
        // 直接打开隐藏的图片时仍然显示
        let l = ImageList::open(&d.join("b.png"), false).unwrap();
        assert_eq!(l.index, 1);
    }

    #[test]
    fn unknown_extension_is_kept_when_opened_directly() {
        let d = temp("ext", &["a.png", "照片.dat"]);
        let l = ImageList::open(&d.join("照片.dat"), false).unwrap();
        assert_eq!(l.files.len(), 2);
        assert_eq!(file_name(l.current().unwrap()), "照片.dat");
    }
}
