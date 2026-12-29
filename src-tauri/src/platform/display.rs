//! 显示器枚举：读取 Tauri 提供的显示器列表，并生成稳定可作域名标签的显示器短 ID。
//!
//! macOS 使用系统持久显示器 UUID 派生的 `mac-` 前缀短标识，跨分辨率切换与重启保持稳定；
//! 其它平台与取不到 UUID 时回退到显示器名称清洗。

use cogx_core::contract::WallpaperMonitor;
use tauri::AppHandle;
use tauri::Monitor;

/// 读取当前全部显示器；无窗口层时返回空列表。主显示器排在最前，其余按坐标排序。
pub fn list_monitors(app: Option<&AppHandle>) -> Vec<WallpaperMonitor> {
    let Some(app) = app else {
        return Vec::new();
    };
    let monitors = match app.available_monitors() {
        Ok(value) => value,
        Err(_) => return Vec::new(),
    };
    let primary_signature = app.primary_monitor().ok().flatten().map(|monitor| {
        let position = monitor.position();
        let size = monitor.size();
        (
            monitor.name().map(|name| name.as_str().to_string()),
            position.x,
            position.y,
            size.width,
            size.height,
        )
    });
    let identity_source = DisplayIdentitySource::collect();
    let mut used_ids: Vec<String> = Vec::new();
    let mut items: Vec<WallpaperMonitor> = Vec::new();
    for monitor in &monitors {
        let base = identity_source.base_for(monitor);
        items.push(monitor_to_view(
            monitor,
            &primary_signature,
            &base,
            &mut used_ids,
        ));
    }
    items.sort_by(|left, right| {
        right
            .primary
            .cmp(&left.primary)
            .then_with(|| left.y.cmp(&right.y))
            .then_with(|| left.x.cmp(&right.x))
    });
    items
}

// 显示器稳定标识来源：macOS 用持久显示器 UUID 派生，其它平台与回退路径用显示器名称清洗。
struct DisplayIdentitySource {
    #[cfg(target_os = "macos")]
    macos: Vec<macos_identity::MacDisplayIdentity>,
}

impl DisplayIdentitySource {
    // 采集当前平台显示器身份；非 macOS 无需额外探测。
    fn collect() -> Self {
        Self {
            #[cfg(target_os = "macos")]
            macos: macos_identity::collect(),
        }
    }

    // 返回显示器标识基础串；macOS 先按几何匹配持久 UUID，未匹配时回退名称清洗。
    fn base_for(&self, monitor: &Monitor) -> String {
        #[cfg(target_os = "macos")]
        {
            if let Some(base) = macos_identity::match_monitor(&self.macos, monitor) {
                return base;
            }
        }
        monitor_name_base(monitor)
    }
}

// 回退标识基础串：按显示器名称清洗生成，重名时由调用方追加序号。
fn monitor_name_base(monitor: &Monitor) -> String {
    let name = monitor
        .name()
        .map(|value| value.as_str().to_string())
        .unwrap_or_default();
    display_id_base(Some(name.as_str()))
}

// 单个显示器转成平台无关视图：按标识基础串生成去重后的显示器短 ID。
fn monitor_to_view(
    monitor: &Monitor,
    primary_signature: &Option<(Option<String>, i32, i32, u32, u32)>,
    base: &str,
    used_ids: &mut Vec<String>,
) -> WallpaperMonitor {
    let position = monitor.position();
    let size = monitor.size();
    let name = monitor
        .name()
        .map(|value| value.as_str().to_string())
        .unwrap_or_default();
    let signature = (
        monitor.name().map(|value| value.as_str().to_string()),
        position.x,
        position.y,
        size.width,
        size.height,
    );
    let primary = primary_signature.as_ref() == Some(&signature);
    let display_id = unique_display_id(base, used_ids);
    WallpaperMonitor {
        display_id,
        name: if name.is_empty() {
            "Display".to_string()
        } else {
            name
        },
        primary,
        x: position.x,
        y: position.y,
        width: size.width,
        height: size.height,
        scale_factor: monitor.scale_factor(),
    }
}

// macOS 持久显示器身份：CoreGraphics 枚举显示器几何并取持久 UUID 生成短标识。
#[cfg(target_os = "macos")]
mod macos_identity {
    use std::ffi::c_void;
    use std::fmt::Write;

    use tauri::Monitor;

    /// macOS 侧一条显示器身份：逻辑坐标几何与稳定标识基础串。
    #[derive(Debug, Clone, PartialEq)]
    pub(super) struct MacDisplayIdentity {
        pub(super) x: f64,
        pub(super) y: f64,
        pub(super) width: f64,
        pub(super) height: f64,
        pub(super) id: String,
    }

    #[repr(C)]
    struct CGPoint {
        x: f64,
        y: f64,
    }

    #[repr(C)]
    struct CGSize {
        width: f64,
        height: f64,
    }

    #[repr(C)]
    struct CGRect {
        origin: CGPoint,
        size: CGSize,
    }

    // CFUUID 的 16 字节原始表示，用于格式化稳定短标识。
    #[repr(C)]
    #[derive(Clone, Copy)]
    struct CFUUIDBytes {
        bytes: [u8; 16],
    }

    #[link(name = "CoreGraphics", kind = "framework")]
    unsafe extern "C" {
        fn CGGetActiveDisplayList(max_displays: u32, active: *mut u32, count: *mut u32) -> i32;
        fn CGDisplayBounds(display: u32) -> CGRect;
        fn CGDisplayPixelsWide(display: u32) -> usize;
        fn CGDisplayPixelsHigh(display: u32) -> usize;
    }

    // `CGDisplayCreateUUIDFromDisplayID` 的实现位于 ApplicationServices 下的 ColorSync 子框架。
    #[link(name = "ApplicationServices", kind = "framework")]
    unsafe extern "C" {
        fn CGDisplayCreateUUIDFromDisplayID(display: u32) -> *const c_void;
    }

    #[link(name = "CoreFoundation", kind = "framework")]
    unsafe extern "C" {
        fn CFUUIDGetUUIDBytes(uuid: *const c_void) -> CFUUIDBytes;
        fn CFRelease(value: *const c_void);
    }

    // 枚举当前活动显示器，采集逻辑坐标几何与持久 UUID 派生的稳定标识。
    pub(super) fn collect() -> Vec<MacDisplayIdentity> {
        let mut count: u32 = 0;
        let status = unsafe { CGGetActiveDisplayList(0, std::ptr::null_mut(), &mut count) };
        if status != 0 || count == 0 {
            return Vec::new();
        }
        let mut display_ids = vec![0u32; count as usize];
        let status = unsafe { CGGetActiveDisplayList(count, display_ids.as_mut_ptr(), &mut count) };
        if status != 0 {
            return Vec::new();
        }
        display_ids.truncate(count as usize);
        let mut identities = Vec::new();
        for display_id in display_ids {
            let Some(id) = display_identity(display_id) else {
                continue;
            };
            let bounds = unsafe { CGDisplayBounds(display_id) };
            let width = unsafe { CGDisplayPixelsWide(display_id) } as f64;
            let height = unsafe { CGDisplayPixelsHigh(display_id) } as f64;
            identities.push(MacDisplayIdentity {
                x: bounds.origin.x,
                y: bounds.origin.y,
                width,
                height,
                id,
            });
        }
        identities
    }

    // 取单个显示器的持久 UUID 并格式化标识；取不到 UUID 时返回 None 由调用方回退名称清洗。
    fn display_identity(display_id: u32) -> Option<String> {
        let uuid = unsafe { CGDisplayCreateUUIDFromDisplayID(display_id) };
        if uuid.is_null() {
            return None;
        }
        let bytes = unsafe { CFUUIDGetUUIDBytes(uuid) };
        unsafe { CFRelease(uuid) };
        Some(uuid_id_from_bytes(bytes.bytes))
    }

    // 用 UUID 前 8 字节生成 16 位小写十六进制短标识，加 `mac-` 前缀共 20 个字符。
    fn uuid_id_from_bytes(bytes: [u8; 16]) -> String {
        let mut output = String::from("mac-");
        for byte in bytes.iter().take(8) {
            let _ = write!(output, "{byte:02x}");
        }
        output
    }

    // 把 Tauri 显示器按物理几何换算回逻辑坐标，匹配同几何的 macOS 显示器身份。
    pub(super) fn match_monitor(
        identities: &[MacDisplayIdentity],
        monitor: &Monitor,
    ) -> Option<String> {
        let scale = monitor.scale_factor();
        if scale <= 0.0 {
            return None;
        }
        let position = monitor.position();
        let size = monitor.size();
        let x = f64::from(position.x) / scale;
        let y = f64::from(position.y) / scale;
        let width = f64::from(size.width) / scale;
        let height = f64::from(size.height) / scale;
        identities
            .iter()
            .find(|item| {
                (item.x - x).abs() < 1.0
                    && (item.y - y).abs() < 1.0
                    && (item.width - width).abs() < 1.0
                    && (item.height - height).abs() < 1.0
            })
            .map(|item| item.id.clone())
    }

    #[cfg(test)]
    mod tests {
        use super::uuid_id_from_bytes;

        // 覆盖：UUID 前 8 字节格式化为 `mac-` 前缀的 20 位小写十六进制短标识。
        #[test]
        fn formats_mac_display_id_from_uuid() {
            let bytes = [
                0x37, 0xd8, 0x83, 0x2a, 0x2d, 0x66, 0x02, 0xca, 0xb9, 0xf7, 0x8f, 0x30, 0xa3, 0x01,
                0xb2, 0x30,
            ];
            assert_eq!(uuid_id_from_bytes(bytes), "mac-37d8832a2d6602ca");
        }
    }
}

// 显示器稳定标识基础部分：名称清洗为小写字母数字与连字符，不带分辨率避免改分辨率后槽位失配。
fn display_id_base(name: Option<&str>) -> String {
    let sanitized = sanitize_display_name(name.unwrap_or_default());
    if sanitized.is_empty() {
        return "display".to_string();
    }
    sanitized
}

// 清洗显示器名称：小写字母、数字保留，其余折叠为单个连字符并去掉首尾连字符。
fn sanitize_display_name(raw: &str) -> String {
    let mut output = String::new();
    let mut last_dash = false;
    for character in raw.chars() {
        let lowered = character.to_ascii_lowercase();
        if lowered.is_ascii_lowercase() || lowered.is_ascii_digit() {
            output.push(lowered);
            last_dash = false;
        } else if !last_dash && !output.is_empty() {
            output.push('-');
            last_dash = true;
        }
    }
    let trimmed = output.trim_end_matches('-').to_string();
    trimmed
        .chars()
        .take(24)
        .collect::<String>()
        .trim_end_matches('-')
        .to_string()
}

// 同名分辨率重复时追加序号，保证显示器短 ID 唯一。
fn unique_display_id(base: &str, used_ids: &mut Vec<String>) -> String {
    if !used_ids.iter().any(|item| item == base) {
        used_ids.push(base.to_string());
        return base.to_string();
    }
    let mut suffix = 2u32;
    loop {
        let candidate = format!("{base}-{suffix}");
        if !used_ids.iter().any(|item| item == &candidate) {
            used_ids.push(candidate.clone());
            return candidate;
        }
        suffix += 1;
    }
}

// ============================================================================
// 单元测试
// ============================================================================

#[cfg(test)]
mod tests {
    use super::display_id_base;
    use super::sanitize_display_name;
    use super::unique_display_id;

    // 覆盖：显示器名称被清洗成稳定的小写短串（不含分辨率），重名时追加序号。
    #[test]
    fn builds_sanitized_display_ids() {
        assert_eq!(display_id_base(Some("\\\\.\\DISPLAY1")), "display1");
        assert_eq!(
            display_id_base(Some("Built-in Retina Display")),
            "built-in-retina-display"
        );
        assert_eq!(display_id_base(None), "display");
        assert_eq!(sanitize_display_name("  A__B  "), "a-b");
        let mut used = vec!["display1".to_string()];
        assert_eq!(unique_display_id("display1", &mut used), "display1-2");
        assert_eq!(unique_display_id("display1", &mut used), "display1-3");
    }
}
