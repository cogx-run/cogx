//! Windows 启动器图标提取：IShellItemImageFactory 取图标，经 GDI 转 RGBA 后编码为 PNG。

use std::ffi::c_void;
use std::path::Path;

use cogx_core::contract::{LauncherKind, LauncherView};
use windows::Win32::Foundation::SIZE;
use windows::Win32::Graphics::Gdi::BI_RGB;
use windows::Win32::Graphics::Gdi::BITMAP;
use windows::Win32::Graphics::Gdi::BITMAPINFO;
use windows::Win32::Graphics::Gdi::BITMAPINFOHEADER;
use windows::Win32::Graphics::Gdi::DIB_RGB_COLORS;
use windows::Win32::Graphics::Gdi::DeleteObject;
use windows::Win32::Graphics::Gdi::GetDC;
use windows::Win32::Graphics::Gdi::GetDIBits;
use windows::Win32::Graphics::Gdi::GetObjectW;
use windows::Win32::Graphics::Gdi::HBITMAP;
use windows::Win32::Graphics::Gdi::HGDIOBJ;
use windows::Win32::Graphics::Gdi::ReleaseDC;
use windows::Win32::System::Com::IBindCtx;
use windows::Win32::UI::Shell::IShellItemImageFactory;
use windows::Win32::UI::Shell::SHCreateItemFromParsingName;
use windows::Win32::UI::Shell::SIIGBF_ICONONLY;
use windows::core::PCWSTR;

use super::super::launcher_icon_route;
use crate::platform::win_com::ComGuard;
use crate::platform::win_com::wide_null_terminated;

/// 图标目标边长（像素）：按 48×48 请求，满足高分屏缓存显示。
const ICON_SIZE: i32 = 48;

/// 解码后的位图：宽、高与 RGBA 像素。
struct BitmapPixels {
    width: u32,
    height: u32,
    rgba: Vec<u8>,
}

/// 为扫描或手动添加的启动器批量提取应用图标并缓存为 PNG，成功时把 icon 写成宿主图标路由。
pub(crate) fn extract_icons(launchers: &mut [LauncherView], icons_dir: &Path) {
    if cogx_fs::create_dir_all(icons_dir).is_err() {
        return;
    }
    let Ok(_guard) = ComGuard::new() else {
        return;
    };
    for launcher in launchers.iter_mut() {
        if !matches!(launcher.kind, LauncherKind::Exe | LauncherKind::Lnk) {
            continue;
        }
        let target = launcher.target.trim();
        if !target.to_lowercase().ends_with(".exe") || !Path::new(target).is_file() {
            continue;
        }
        let Some(png) = render_icon_png(target) else {
            continue;
        };
        let out = icons_dir.join(format!("{}.png", launcher.launcher_id));
        if cogx_fs::write(&out, &png).is_err() {
            continue;
        }
        launcher.icon = Some(launcher_icon_route(&launcher.launcher_id));
    }
}

// 通过 Shell 项图像工厂读取 exe 关联图标并编码成 PNG；任一步失败返回 None。
fn render_icon_png(target: &str) -> Option<Vec<u8>> {
    let wide = wide_null_terminated(target);
    // 官方 Shell API：按路径创建 IShellItemImageFactory，再取图标位图。
    let factory: IShellItemImageFactory =
        unsafe { SHCreateItemFromParsingName(PCWSTR(wide.as_ptr()), None::<&IBindCtx>) }.ok()?;
    let hbitmap = unsafe {
        factory.GetImage(
            SIZE {
                cx: ICON_SIZE,
                cy: ICON_SIZE,
            },
            SIIGBF_ICONONLY,
        )
    }
    .ok()?;
    let bitmap = OwnedBitmap(hbitmap);
    let pixels = decode_bitmap(&bitmap)?;
    encode_png(&pixels)
}

// HBITMAP 守卫：无论解码成功与否都在离开作用域时释放 GDI 对象。
struct OwnedBitmap(HBITMAP);

impl Drop for OwnedBitmap {
    fn drop(&mut self) {
        let _ = unsafe { DeleteObject(HGDIOBJ(self.0.0)) };
    }
}

// 用 GetDIBits 把 32 位位图解码成自上而下的 RGBA 像素。
fn decode_bitmap(bitmap: &OwnedBitmap) -> Option<BitmapPixels> {
    let mut header = BITMAP::default();
    let header_size = std::mem::size_of::<BITMAP>() as i32;
    let read = unsafe {
        GetObjectW(
            HGDIOBJ(bitmap.0.0),
            header_size,
            Some(&mut header as *mut BITMAP as *mut c_void),
        )
    };
    if read == 0 || header.bmWidth <= 0 || header.bmHeight <= 0 {
        return None;
    }
    let width = header.bmWidth;
    let height = header.bmHeight;
    let mut info = BITMAPINFO {
        bmiHeader: BITMAPINFOHEADER {
            biSize: std::mem::size_of::<BITMAPINFOHEADER>() as u32,
            biWidth: width,
            biHeight: -height,
            biPlanes: 1,
            biBitCount: 32,
            biCompression: BI_RGB.0,
            biSizeImage: 0,
            biXPelsPerMeter: 0,
            biYPelsPerMeter: 0,
            biClrUsed: 0,
            biClrImportant: 0,
        },
        ..Default::default()
    };
    let pixel_count = (width as usize) * (height as usize);
    let mut bgra = vec![0u8; pixel_count * 4];
    let device = unsafe { GetDC(None) };
    let lines = unsafe {
        GetDIBits(
            device,
            bitmap.0,
            0,
            height as u32,
            Some(bgra.as_mut_ptr() as *mut c_void),
            &mut info,
            DIB_RGB_COLORS,
        )
    };
    let _ = unsafe { ReleaseDC(None, device) };
    if lines == 0 {
        return None;
    }
    let mut has_alpha = false;
    for pixel in bgra.as_chunks::<4>().0 {
        if pixel[3] != 0 {
            has_alpha = true;
            break;
        }
    }
    // GDI 位图按 BGRA 排列；部分图标不写 alpha 通道，此时按完全不透明处理。
    let mut rgba = vec![0u8; pixel_count * 4];
    for index in 0..pixel_count {
        let base = index * 4;
        rgba[base] = bgra[base + 2];
        rgba[base + 1] = bgra[base + 1];
        rgba[base + 2] = bgra[base];
        rgba[base + 3] = if has_alpha { bgra[base + 3] } else { 255 };
    }
    Some(BitmapPixels {
        width: width as u32,
        height: height as u32,
        rgba,
    })
}

// 把 RGBA 像素编码为 PNG 字节。
fn encode_png(pixels: &BitmapPixels) -> Option<Vec<u8>> {
    let mut bytes: Vec<u8> = Vec::new();
    let mut encoder = png::Encoder::new(&mut bytes, pixels.width, pixels.height);
    encoder.set_color(png::ColorType::Rgba);
    encoder.set_depth(png::BitDepth::Eight);
    let mut writer = encoder.write_header().ok()?;
    writer.write_image_data(&pixels.rgba).ok()?;
    writer.finish().ok()?;
    Some(bytes)
}
