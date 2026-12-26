//! 解码与图片信息。

use eframe::egui::{Color32, ColorImage};
use image::metadata::Orientation;
use image::{AnimationDecoder, DynamicImage, ImageDecoder, ImageFormat, ImageReader};
use std::fs::File;
use std::io::{BufReader, Cursor};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::Duration;

/// 单张图片允许占用的最大解码内存。
const MAX_BYTES: u64 = 1 << 30;
/// 动图全部帧允许占用的最大内存，超出后只播放前面的部分。
const MAX_ANIMATION_BYTES: usize = 600 << 20;

/// 是否按照片里记录的方向自动摆正，由选项窗口控制。
pub static AUTO_ORIENT: AtomicBool = AtomicBool::new(true);

pub struct Frame {
    pub image: ColorImage,
    pub delay: Duration,
}

pub struct Decoded {
    pub frames: Vec<Frame>,
    pub size: [usize; 2],
    pub info: Vec<(&'static str, String)>,
    pub camera: Vec<(&'static str, String)>,
}

fn explain(e: image::ImageError) -> String {
    use image::ImageError::*;
    match e {
        Unsupported(_) => "暂不支持这种图片格式".into(),
        Decoding(_) => "图片已损坏，或内容与扩展名不符".into(),
        Limits(_) => "图片太大，超出内存限制".into(),
        IoError(e) => explain_io(&e),
        other => other.to_string(),
    }
}

fn explain_io(e: &std::io::Error) -> String {
    match e.kind() {
        std::io::ErrorKind::NotFound => "文件不存在，可能已被移动或删除".into(),
        std::io::ErrorKind::PermissionDenied => "没有权限读取这个文件".into(),
        std::io::ErrorKind::UnexpectedEof => "图片不完整".into(),
        _ => format!("读取失败：{e}"),
    }
}

fn limits() -> image::Limits {
    let mut l = image::Limits::default();
    l.max_alloc = Some(MAX_BYTES);
    l
}

/// 解码为已按 EXIF 方向摆正的图片。
pub fn open_image(path: &Path) -> Result<(DynamicImage, Option<ImageFormat>), String> {
    let bytes = std::fs::read(path).map_err(|e| explain_io(&e))?;
    decode_bytes(&bytes, path)
}

fn guess(bytes: &[u8], path: &Path) -> Option<ImageFormat> {
    image::guess_format(bytes)
        .ok()
        .or_else(|| ImageFormat::from_path(path).ok())
}

fn decode_bytes(bytes: &[u8], path: &Path) -> Result<(DynamicImage, Option<ImageFormat>), String> {
    let format = guess(bytes, path);
    let mut reader = ImageReader::new(Cursor::new(bytes));
    if let Some(f) = format {
        reader.set_format(f);
    }
    reader.limits(limits());
    let mut decoder = reader.into_decoder().map_err(explain)?;
    let orientation = decoder.orientation().unwrap_or(Orientation::NoTransforms);
    let mut img = DynamicImage::from_decoder(decoder).map_err(explain)?;
    if AUTO_ORIENT.load(Ordering::Relaxed) {
        img.apply_orientation(orientation);
    }
    Ok((img, format))
}

/// 按界面上的旋转方向转动图片。
pub fn turned(img: DynamicImage, turns: u8) -> DynamicImage {
    match turns % 4 {
        1 => img.rotate90(),
        2 => img.rotate180(),
        3 => img.rotate270(),
        _ => img,
    }
}

/// 这种文件能否保存旋转结果（按扩展名粗略判断，保存时再按内容确认）。
pub fn can_save(path: &Path) -> bool {
    ImageFormat::from_path(path).is_ok_and(|f| !matches!(f, ImageFormat::Gif | ImageFormat::Ico))
}

/// 准备给系统打印向导的文件，保证打印出来和屏幕上看到的一样。
/// 向导能直接正确显示的用原图，其余的（转过的、WebP 等）先存成临时图片。
pub fn for_printing(path: &Path, turns: u8) -> Result<PathBuf, String> {
    let bytes = std::fs::read(path).map_err(|e| explain_io(&e))?;
    let format = guess(&bytes, path);
    let known = matches!(
        ImageFormat::from_path(path).ok(),
        Some(ImageFormat::Jpeg | ImageFormat::Png | ImageFormat::Bmp)
    );
    let upright = ImageReader::new(Cursor::new(&bytes))
        .with_guessed_format()
        .ok()
        .and_then(|r| r.into_decoder().ok())
        .and_then(|mut d| d.orientation().ok())
        == Some(Orientation::NoTransforms);
    if known && upright && turns == 0 && format == ImageFormat::from_path(path).ok() {
        return Ok(path.to_owned());
    }
    let img = turned(decode_bytes(&bytes, path)?.0, turns);
    let dir = std::env::temp_dir().join("RustKanKan-print");
    std::fs::create_dir_all(&dir).map_err(|e| explain_io(&e))?;
    // 清理以前留下的；最近的可能还在打印，先不动
    for old in std::fs::read_dir(&dir).into_iter().flatten().flatten() {
        let age = old.metadata().and_then(|m| m.modified());
        if age.is_ok_and(|t| t.elapsed().is_ok_and(|e| e > Duration::from_secs(86400))) {
            let _ = std::fs::remove_file(old.path());
        }
    }
    let stem = path.file_stem().unwrap_or_default().to_string_lossy();
    let file = (1..)
        .map(|n: u32| dir.join(format!("{stem}-{n}.png")))
        .find(|p| !p.exists())
        .expect("总能找到可用的文件名");
    // 透明部分铺白底，和纸一样
    let mut flat = img.to_rgba8();
    for p in flat.pixels_mut() {
        let [r, g, b, a] = p.0.map(u32::from);
        let on_white = |c: u32| ((c * a + 255 * (255 - a) + 127) / 255) as u8;
        p.0 = [on_white(r), on_white(g), on_white(b), 255];
    }
    DynamicImage::ImageRgba8(flat)
        .to_rgb8()
        .save(&file)
        .map_err(explain)?;
    Ok(file)
}

/// 找一个没被占用的文件名：图1_旋转.jpg、图1_旋转2.jpg……
fn free_name(path: &Path) -> PathBuf {
    let stem = path.file_stem().unwrap_or_default().to_string_lossy();
    let ext = path.extension().unwrap_or_default().to_string_lossy();
    (1..)
        .map(|n: u32| {
            let n = if n == 1 { String::new() } else { n.to_string() };
            path.with_file_name(format!("{stem}_旋转{n}.{ext}"))
        })
        .find(|p| !p.exists())
        .expect("总能找到可用的文件名")
}

/// 把旋转后的图片写回磁盘，保留拍摄参数和色彩配置。返回写入的文件。
/// 先写临时文件再改名，中途失败不会损坏原图。
pub fn save_turned(path: &Path, turns: u8, overwrite: bool) -> Result<PathBuf, String> {
    use image::ImageEncoder;
    use image::codecs::{jpeg::JpegEncoder, png::PngEncoder, tiff::TiffEncoder, webp};
    let bytes = std::fs::read(path).map_err(|e| explain_io(&e))?;
    let (img, format) = decode_bytes(&bytes, path)?;
    let format = format.ok_or("不认识这种图片格式")?;
    if matches!(format, ImageFormat::Gif | ImageFormat::Ico)
        || animation(&bytes, Some(format)).is_some_and(|f| f.len() > 1)
    {
        return Err("动图和图标暂不支持保存旋转".into());
    }
    let img = turned(img, turns);
    let mut source = ImageReader::with_format(Cursor::new(&bytes), format)
        .into_decoder()
        .map_err(explain)?;
    let icc = source.icc_profile().ok().flatten();
    let mut exif = source.exif_metadata().ok().flatten();
    if let Some(e) = &mut exif {
        // 像素已经转好，去掉方向标记，免得别的软件再转一次
        let _ = Orientation::remove_from_exif_chunk(e);
    }

    let mut out = Cursor::new(Vec::new());
    macro_rules! encode {
        ($encoder:expr) => {{
            let mut encoder = $encoder;
            // 个别格式不能保存这些信息，不影响图片本身
            if let Some(icc) = icc {
                let _ = encoder.set_icc_profile(icc);
            }
            if let Some(exif) = exif {
                let _ = encoder.set_exif_metadata(exif);
            }
            img.write_with_encoder(encoder)
        }};
    }
    match format {
        ImageFormat::Jpeg => encode!(JpegEncoder::new_with_quality(&mut out, 95)),
        ImageFormat::Png => encode!(PngEncoder::new(&mut out)),
        ImageFormat::Tiff => encode!(TiffEncoder::new(&mut out)),
        ImageFormat::WebP => encode!(webp::WebPEncoder::new_lossless(&mut out)),
        other => img.write_to(&mut out, other),
    }
    .map_err(explain)?;

    let target = if overwrite {
        path.to_owned()
    } else {
        free_name(path)
    };
    let name = target.file_name().unwrap_or_default().to_string_lossy();
    let temp = target.with_file_name(format!("~{name}.{}.tmp", std::process::id()));
    let done =
        std::fs::write(&temp, out.into_inner()).and_then(|()| std::fs::rename(&temp, &target));
    if let Err(e) = done {
        let _ = std::fs::remove_file(&temp);
        return Err(match e.kind() {
            std::io::ErrorKind::PermissionDenied => "没有权限写入，或文件是只读的".into(),
            _ => format!("写入失败：{e}"),
        });
    }
    Ok(target)
}

pub fn to_color(img: &image::RgbaImage) -> ColorImage {
    ColorImage::from_rgba_unmultiplied([img.width() as usize, img.height() as usize], img.as_raw())
}

fn dynamic_to_color(img: DynamicImage) -> ColorImage {
    let size = [img.width() as usize, img.height() as usize];
    if img.color().has_alpha() {
        to_color(&img.into_rgba8())
    } else {
        let rgb = img.into_rgb8();
        let pixels = rgb
            .as_raw()
            .as_chunks::<3>()
            .0
            .iter()
            .map(|p| Color32::from_rgb(p[0], p[1], p[2]))
            .collect();
        ColorImage::new(size, pixels)
    }
}

fn animation(bytes: &[u8], format: Option<ImageFormat>) -> Option<Vec<Frame>> {
    let frames = match format? {
        ImageFormat::Gif => {
            let mut d = image::codecs::gif::GifDecoder::new(Cursor::new(bytes)).ok()?;
            d.set_limits(limits()).ok()?;
            d.into_frames()
        }
        ImageFormat::WebP => {
            let d = image::codecs::webp::WebPDecoder::new(Cursor::new(bytes)).ok()?;
            if !d.has_animation() {
                return None;
            }
            d.into_frames()
        }
        _ => return None,
    };
    let mut out = Vec::new();
    let mut total = 0;
    for f in frames {
        // 末尾损坏的动图仍播放已读出的部分
        let Ok(f) = f else { break };
        let delay = Duration::from(f.delay());
        // 与浏览器一致：过短的间隔按 100 毫秒处理
        let delay = if delay < Duration::from_millis(20) {
            Duration::from_millis(100)
        } else {
            delay
        };
        let image = to_color(f.buffer());
        total += image.pixels().len() * 4;
        out.push(Frame { image, delay });
        if total > MAX_ANIMATION_BYTES {
            break;
        }
    }
    (!out.is_empty()).then_some(out)
}

pub fn load(path: &Path) -> Result<Decoded, String> {
    let bytes = std::fs::read(path).map_err(|e| explain_io(&e))?;
    let format = guess(&bytes, path);
    let frames = match animation(&bytes, format) {
        Some(f) => f,
        None => {
            let (img, _) = decode_bytes(&bytes, path)?;
            vec![Frame {
                image: dynamic_to_color(img),
                delay: Duration::ZERO,
            }]
        }
    };
    let size = frames[0].image.resolution();
    if size[0] == 0 || size[1] == 0 {
        return Err("图片没有内容".into());
    }
    let kind = format
        .and_then(|f| f.extensions_str().first().copied())
        .map_or_else(|| "未知".into(), |e| e.to_uppercase());
    let mut info = vec![
        ("类型", format!("{kind} 图片")),
        ("尺寸", format!("{} × {}", size[0], size[1])),
        ("大小", human_size(bytes.len() as u64)),
    ];
    if frames.len() > 1 {
        info.push(("帧数", frames.len().to_string()));
    }
    if let Some(dir) = path.parent() {
        info.push(("位置", dir.display().to_string()));
    }
    Ok(Decoded {
        frames,
        size,
        info,
        camera: camera_info(path),
    })
}

/// 生成缩略图，最长边不超过 `side`。
pub fn thumbnail(path: &Path, side: u32) -> Option<ColorImage> {
    let (img, _) = open_image(path).ok()?;
    let img = if img.width().max(img.height()) > side {
        img.thumbnail(side, side)
    } else {
        img
    };
    (img.width() > 0 && img.height() > 0).then(|| to_color(&img.into_rgba8()))
}

fn camera_info(path: &Path) -> Vec<(&'static str, String)> {
    use exif::{In, Tag};
    let Ok(file) = File::open(path) else {
        return Vec::new();
    };
    let Ok(data) = exif::Reader::new().read_from_container(&mut BufReader::new(file)) else {
        return Vec::new();
    };
    let get = |tag| {
        data.get_field(tag, In::PRIMARY).map(|f| {
            f.display_value()
                .with_unit(&data)
                .to_string()
                .replace('"', "")
                .trim()
                .to_owned()
        })
    };
    let mut out = Vec::new();
    let mut push = |label, value: Option<String>| {
        if let Some(v) = value.filter(|v| !v.is_empty()) {
            out.push((label, v));
        }
    };
    push("相机", get(Tag::Model));
    push("镜头", get(Tag::LensModel));
    push("光圈", get(Tag::FNumber));
    push(
        "快门",
        get(Tag::ExposureTime).map(|v| v.trim_end_matches(" s").to_owned() + " 秒"),
    );
    push(
        "感光度",
        get(Tag::PhotographicSensitivity).map(|v| format!("ISO {v}")),
    );
    push("焦距", get(Tag::FocalLength));
    push("时间", get(Tag::DateTimeOriginal));
    out
}

pub fn human_size(bytes: u64) -> String {
    let b = bytes as f64;
    if b >= 1048576.0 {
        format!("{:.1} MB", b / 1048576.0)
    } else if b >= 1024.0 {
        format!("{:.0} KB", b / 1024.0)
    } else {
        format!("{bytes} 字节")
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn file(name: &str) -> std::path::PathBuf {
        std::env::temp_dir().join(format!("rkk-dec-{}-{name}", std::process::id()))
    }

    #[test]
    fn reads_png_even_with_wrong_extension() {
        let p = file("a.jpg");
        image::RgbaImage::from_pixel(7, 5, image::Rgba([10, 20, 30, 255]))
            .save_with_format(&p, ImageFormat::Png)
            .unwrap();
        let d = load(&p).unwrap();
        assert_eq!(d.size, [7, 5]);
        assert_eq!(d.frames[0].image.pixels()[0], Color32::from_rgb(10, 20, 30));
        assert_eq!(d.info[0].1, "PNG 图片");
    }

    #[test]
    fn broken_and_missing_files_give_messages() {
        let p = file("bad.jpg");
        std::fs::write(&p, b"not an image").unwrap();
        assert!(load(&p).is_err());
        std::fs::write(&p, b"").unwrap();
        assert!(load(&p).is_err());
        assert!(load(&file("none.png")).err().unwrap().contains("不存在"));
    }

    #[test]
    fn animated_gif_keeps_frames_and_delay() {
        let p = file("a.gif");
        let mut e = image::codecs::gif::GifEncoder::new(File::create(&p).unwrap());
        for i in 0..3u8 {
            let img = image::RgbaImage::from_pixel(4, 4, image::Rgba([i * 90, 0, 0, 255]));
            let delay = image::Delay::from_numer_denom_ms(200, 1);
            e.encode_frame(image::Frame::from_parts(img, 0, 0, delay))
                .unwrap();
        }
        drop(e);
        let d = load(&p).unwrap();
        assert_eq!(d.frames.len(), 3);
        assert_eq!(d.frames[1].delay, Duration::from_millis(200));
    }

    #[test]
    fn thumbnail_fits_box() {
        let p = file("t.png");
        image::RgbImage::new(400, 100).save(&p).unwrap();
        assert_eq!(thumbnail(&p, 160).unwrap().resolution(), [160, 40]);
    }

    #[test]
    fn rotation_is_saved_with_camera_info_and_without_double_turn() {
        use image::ImageEncoder;
        // 最小的 EXIF：方向 = 6（需顺时针转 90 度），相机 = ABC
        let mut exif = b"II*\0\x08\0\0\0\x02\0".to_vec();
        exif.extend(b"\x10\x01\x02\0\x04\0\0\0ABC\0");
        exif.extend(b"\x12\x01\x03\0\x01\0\0\0\x06\0\0\0");
        exif.extend([0; 4]);
        let p = file("rot.jpg");
        let _ = std::fs::remove_file(free_name(&p));
        let mut e = image::codecs::jpeg::JpegEncoder::new(File::create(&p).unwrap());
        e.set_exif_metadata(exif).unwrap();
        image::DynamicImage::from(image::RgbImage::new(40, 20))
            .write_with_encoder(e)
            .unwrap();
        // 自动摆正后是 20 × 40，再转一次是 40 × 20
        assert_eq!(load(&p).unwrap().size, [20, 40]);
        let before = std::fs::read(&p).unwrap();
        let copy = save_turned(&p, 1, false).unwrap();
        assert_ne!(copy, p);
        assert_eq!(std::fs::read(&p).unwrap(), before);
        let d = load(&copy).unwrap();
        assert_eq!(d.size, [40, 20]);
        assert_eq!(d.camera[0], ("相机", "ABC".into()));
        assert_eq!(save_turned(&p, 1, true).unwrap(), p);
        assert_eq!(load(&p).unwrap().size, [40, 20]);
        std::fs::remove_file(copy).unwrap();
    }

    #[test]
    fn rotation_saves_common_formats_and_refuses_gif() {
        for ext in ["png", "bmp", "tif", "webp", "tga", "qoi", "ppm"] {
            let p = file(&format!("fmt.{ext}"));
            image::RgbImage::new(6, 3).save(&p).unwrap();
            save_turned(&p, 1, true).unwrap_or_else(|e| panic!("{ext}: {e}"));
            assert_eq!(load(&p).unwrap().size, [3, 6], "{ext}");
        }
        let p = file("no.gif");
        image::RgbaImage::new(6, 3).save(&p).unwrap();
        assert!(save_turned(&p, 1, true).is_err());
    }

    #[test]
    fn sizes() {
        assert_eq!(human_size(12), "12 字节");
        assert_eq!(human_size(2048), "2 KB");
        assert_eq!(human_size(5 << 20), "5.0 MB");
    }
}
