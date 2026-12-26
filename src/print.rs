//! 打印：调用 Windows 系统打印对话框，把图片按比例放到一页纸的中间。

use image::DynamicImage;

/// 打印时在纸上占用的位置：左、上、宽、高，单位为打印机像素。
/// 等比缩小到页边距以内；小图最多按 96 DPI 打印，避免放得过大而发虚。
#[cfg_attr(not(windows), allow(dead_code))]
fn place(image: (u32, u32), page: (i32, i32), dpi: (i32, i32)) -> (i32, i32, i32, i32) {
    // 页边距约 6 毫米
    let (mx, my) = (dpi.0 as f64 / 4.0, dpi.1 as f64 / 4.0);
    let (pw, ph) = (page.0 as f64, page.1 as f64);
    // 先换算成英寸，横竖分辨率不同的打印机也不会变形
    let room_w = (pw - 2.0 * mx).max(1.0) / dpi.0 as f64;
    let room_h = (ph - 2.0 * my).max(1.0) / dpi.1 as f64;
    let (iw, ih) = (image.0 as f64, image.1 as f64);
    let scale = (room_w / iw).min(room_h / ih).min(1.0 / 96.0);
    let w = (iw * scale * dpi.0 as f64).round().max(1.0);
    let h = (ih * scale * dpi.1 as f64).round().max(1.0);
    (
        ((pw - w) / 2.0).round() as i32,
        ((ph - h) / 2.0).round() as i32,
        w as i32,
        h as i32,
    )
}

/// 转成 Windows 位图：蓝绿红排列，每行补齐到 4 字节，透明部分铺白底。
#[cfg_attr(not(windows), allow(dead_code))]
fn to_dib(img: &DynamicImage) -> Vec<u8> {
    let rgba = img.to_rgba8();
    let row = (rgba.width() as usize * 3).next_multiple_of(4);
    let mut out = vec![0; row * rgba.height() as usize];
    for (x, y, p) in rgba.enumerate_pixels() {
        let [r, g, b, a] = p.0.map(u32::from);
        let on_white = |c: u32| ((c * a + 255 * (255 - a) + 127) / 255) as u8;
        let at = y as usize * row + x as usize * 3;
        out[at..at + 3].copy_from_slice(&[on_white(b), on_white(g), on_white(r)]);
    }
    out
}

/// 用 Windows 自带的“打印图片”向导打印，可以预览和选版式。
/// 会一直等到向导关闭，应放在后台线程中调用。
#[cfg(not(windows))]
pub fn wizard(_path: &std::path::Path) -> Result<(), String> {
    Err("目前只支持在 Windows 上打印".into())
}

#[cfg(windows)]
pub fn wizard(path: &std::path::Path) -> Result<(), String> {
    use windows::Win32::Foundation::POINTL;
    use windows::Win32::System::Com::{CLSCTX_INPROC_SERVER, CoCreateInstance, IDataObject};
    use windows::Win32::System::Ole::{
        DROPEFFECT_COPY, IDropTarget, OleInitialize, OleUninitialize,
    };
    use windows::Win32::System::SystemServices::MK_LBUTTON;
    use windows::Win32::UI::Shell::{
        BHID_DataObject, IShellItem, SHCreateItemFromParsingName, SHCreateThreadRef, SHSetThreadRef,
    };
    use windows::Win32::UI::WindowsAndMessaging::{
        DispatchMessageW, GetMessageW, MSG, TranslateMessage,
    };
    use windows::core::{GUID, HSTRING, IUnknown};

    /// 系统“打印图片”向导，资源管理器右键打印图片时用的就是它。
    const WIZARD: GUID = GUID::from_u128(0x60fd46de_f830_4894_a628_6fa81bc0190d);

    // SAFETY: 所有对象都在本线程创建和释放；`count` 比引用它的对象活得久。
    unsafe {
        OleInitialize(None).map_err(|e| e.message())?;
        // 向导在别的线程里显示，期间会占用这个引用，归零就表示它关闭了
        let mut count = 0i32;
        let mut guard: Option<IUnknown> = None;
        let tracked = SHCreateThreadRef(&mut count, &mut guard).is_ok();
        if tracked {
            let _ = SHSetThreadRef(guard.as_ref());
        }
        let result = (|| -> windows::core::Result<()> {
            let item: IShellItem = SHCreateItemFromParsingName(&HSTRING::from(path), None)?;
            let data: IDataObject = item.BindToHandler(None, &BHID_DataObject)?;
            let target: IDropTarget = CoCreateInstance(&WIZARD, None, CLSCTX_INPROC_SERVER)?;
            let mut effect = DROPEFFECT_COPY;
            target.DragEnter(&data, MK_LBUTTON, POINTL::default(), &mut effect)?;
            effect = DROPEFFECT_COPY;
            target.Drop(&data, MK_LBUTTON, POINTL::default(), &mut effect)
        })();
        drop(guard);
        let mut msg = MSG::default();
        while tracked
            && std::ptr::read_volatile(&count) > 0
            && GetMessageW(&mut msg, None, 0, 0).0 > 0
        {
            let _ = TranslateMessage(&msg);
            DispatchMessageW(&msg);
        }
        let _ = SHSetThreadRef(None);
        OleUninitialize();
        result.map_err(|e| e.message())
    }
}

/// 弹出系统打印对话框并打印。返回 `Ok(false)` 表示用户取消。
/// 会一直等到对话框关闭，应放在后台线程中调用。
#[cfg(not(windows))]
pub fn print(_img: &DynamicImage, _name: &str, _owner: isize) -> Result<bool, String> {
    Err("目前只支持在 Windows 上打印".into())
}

#[cfg(windows)]
pub fn print(img: &DynamicImage, name: &str, owner: isize) -> Result<bool, String> {
    use windows::Win32::Foundation::{GlobalFree, HGLOBAL, HWND};
    use windows::Win32::Graphics::Gdi::{
        DEVMODEW, DM_ORIENTATION, DMORIENT_LANDSCAPE, DMORIENT_PORTRAIT, DeleteDC,
    };
    use windows::Win32::System::Memory::{GlobalLock, GlobalUnlock};
    use windows::Win32::UI::Controls::Dialogs::{
        CommDlgExtendedError, PD_HIDEPRINTTOFILE, PD_NOPAGENUMS, PD_NOSELECTION, PD_RETURNDC,
        PD_RETURNDEFAULT, PD_USEDEVMODECOPIESANDCOLLATE, PRINTDLGW, PrintDlgW,
    };

    let mut dialog = PRINTDLGW {
        lStructSize: size_of::<PRINTDLGW>() as u32,
        Flags: PD_RETURNDEFAULT,
        ..Default::default()
    };
    // SAFETY: 结构体大小已填写；句柄由系统分配，用完后在下面释放。
    unsafe {
        // 先取默认打印机的设置，按图片方向预选横向或纵向，用户仍可在对话框里改
        if PrintDlgW(&mut dialog).as_bool() && !dialog.hDevMode.is_invalid() {
            let mode = GlobalLock(dialog.hDevMode).cast::<DEVMODEW>();
            if !mode.is_null() {
                let wide = img.width() > img.height();
                (*mode).dmFields |= DM_ORIENTATION;
                (*mode).Anonymous1.Anonymous1.dmOrientation = if wide {
                    DMORIENT_LANDSCAPE as i16
                } else {
                    DMORIENT_PORTRAIT as i16
                };
                let _ = GlobalUnlock(dialog.hDevMode);
            }
        }
        dialog.hwndOwner = HWND(owner as *mut _);
        dialog.Flags = PD_RETURNDC
            | PD_NOPAGENUMS
            | PD_NOSELECTION
            | PD_USEDEVMODECOPIESANDCOLLATE
            | PD_HIDEPRINTTOFILE;
        let accepted = PrintDlgW(&mut dialog).as_bool();
        let error = CommDlgExtendedError().0;
        let result = if accepted && !dialog.hDC.is_invalid() {
            draw(dialog.hDC, img, name, None)
        } else if accepted {
            Err("打印机没有响应".into())
        } else if error == 0 {
            Ok(false)
        } else {
            Err(format!("打不开打印对话框（代码 {error:#x}）"))
        };
        if !dialog.hDC.is_invalid() {
            let _ = DeleteDC(dialog.hDC);
        }
        for memory in [dialog.hDevMode, dialog.hDevNames] {
            if memory != HGLOBAL::default() {
                let _ = GlobalFree(Some(memory));
            }
        }
        result
    }
}

/// `output` 是输出文件，只在测试时使用；平时由打印机决定。
/// SAFETY: `dc` 必须是有效的打印机设备句柄。
#[cfg(windows)]
unsafe fn draw(
    dc: windows::Win32::Graphics::Gdi::HDC,
    img: &DynamicImage,
    name: &str,
    output: Option<&str>,
) -> Result<bool, String> {
    use windows::Win32::Foundation::{ERROR_CANCELLED, GetLastError};
    use windows::Win32::Graphics::Gdi::{
        BI_RGB, BITMAPINFO, BITMAPINFOHEADER, DIB_RGB_COLORS, GetDeviceCaps, HALFTONE, HORZRES,
        LOGPIXELSX, LOGPIXELSY, SRCCOPY, SetBrushOrgEx, SetStretchBltMode, StretchDIBits, VERTRES,
    };
    use windows::Win32::Storage::Xps::{AbortDoc, DOCINFOW, EndDoc, EndPage, StartDocW, StartPage};
    use windows::core::PCWSTR;

    let caps = |index| unsafe { GetDeviceCaps(Some(dc), index) };
    let dpi = (caps(LOGPIXELSX).max(1), caps(LOGPIXELSY).max(1));
    let page = (caps(HORZRES), caps(VERTRES));
    let (x, y, w, h) = place((img.width(), img.height()), page, dpi);
    // 比纸面还精细的图先缩小，减少发给打印机的数据
    let small;
    let img = if img.width() > w as u32 && img.height() > h as u32 {
        small = img.resize_exact(w as u32, h as u32, image::imageops::FilterType::Triangle);
        &small
    } else {
        img
    };
    let bits = to_dib(img);
    let info = BITMAPINFO {
        bmiHeader: BITMAPINFOHEADER {
            biSize: size_of::<BITMAPINFOHEADER>() as u32,
            biWidth: img.width() as i32,
            // 负数表示从上到下排列
            biHeight: -(img.height() as i32),
            biPlanes: 1,
            biBitCount: 24,
            biCompression: BI_RGB.0,
            ..Default::default()
        },
        ..Default::default()
    };
    let wide = |text: &str| text.encode_utf16().chain([0]).collect::<Vec<u16>>();
    let title = wide(name);
    let output = output.map(wide);
    let doc = DOCINFOW {
        cbSize: size_of::<DOCINFOW>() as i32,
        lpszDocName: PCWSTR(title.as_ptr()),
        lpszOutput: output
            .as_ref()
            .map_or(PCWSTR::null(), |o| PCWSTR(o.as_ptr())),
        ..Default::default()
    };
    // SAFETY: `title`、`bits`、`info` 在调用期间一直有效，`bits` 大小与 `info` 一致。
    unsafe {
        if StartDocW(dc, &doc) <= 0 {
            // 打印到 PDF 时，在“另存为”里点取消也会走到这里
            return if GetLastError() == ERROR_CANCELLED {
                Ok(false)
            } else {
                Err("无法开始打印，请检查打印机".into())
            };
        }
        let mut ok = StartPage(dc) > 0;
        if ok {
            SetStretchBltMode(dc, HALFTONE);
            let _ = SetBrushOrgEx(dc, 0, 0, None);
            let lines = StretchDIBits(
                dc,
                x,
                y,
                w,
                h,
                0,
                0,
                img.width() as i32,
                img.height() as i32,
                Some(bits.as_ptr().cast()),
                &info,
                DIB_RGB_COLORS,
                SRCCOPY,
            );
            ok = lines > 0 && EndPage(dc) > 0;
        }
        if ok && EndDoc(dc) > 0 {
            Ok(true)
        } else {
            AbortDoc(dc);
            Err("打印中断，请检查打印机".into())
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn large_image_fits_inside_margins_and_keeps_ratio() {
        // A4 纵向，300 DPI
        let (x, y, w, h) = place((6000, 4000), (2480, 3508), (300, 300));
        assert_eq!((x, w), (75, 2330));
        assert!((w as f64 / h as f64 - 1.5).abs() < 0.01);
        assert!((y - (3508 - h) / 2).abs() <= 1);
    }

    #[test]
    fn small_image_is_not_blown_up() {
        let (_, _, w, h) = place((96, 48), (2480, 3508), (300, 300));
        assert_eq!((w, h), (300, 150));
    }

    #[test]
    fn uneven_printer_resolution_keeps_shape() {
        let (_, _, w, h) = place((96, 96), (5000, 5000), (600, 300));
        assert_eq!((w, h), (600, 300));
    }

    #[test]
    fn bitmap_rows_are_padded_and_transparency_is_white() {
        let mut img = image::RgbaImage::from_pixel(1, 2, image::Rgba([10, 20, 30, 255]));
        img.put_pixel(0, 1, image::Rgba([0, 0, 0, 0]));
        let bits = to_dib(&DynamicImage::ImageRgba8(img));
        assert_eq!(bits, [30, 20, 10, 0, 255, 255, 255, 0]);
    }

    /// 真正打印一页到 PDF，核对成品用：
    /// 设 RKK_PRINT_IMAGE、RKK_PRINT_PDF 后运行 `cargo test print_to_pdf -- --ignored`
    #[cfg(windows)]
    #[test]
    #[ignore = "需要 Microsoft Print to PDF 打印机"]
    fn print_to_pdf() {
        use windows::Win32::Graphics::Gdi::{CreateDCW, DeleteDC};
        use windows::core::w;
        let image = std::env::var("RKK_PRINT_IMAGE").unwrap();
        let pdf = std::env::var("RKK_PRINT_PDF").unwrap();
        let (img, _) = crate::decode::open_image(std::path::Path::new(&image)).unwrap();
        unsafe {
            let dc = CreateDCW(w!("WINSPOOL"), w!("Microsoft Print to PDF"), None, None);
            assert!(!dc.is_invalid());
            assert_eq!(draw(dc, &img, "测试", Some(&pdf)), Ok(true));
            let _ = DeleteDC(dc);
        }
    }
}
