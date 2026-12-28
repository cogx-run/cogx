//! 显示器枚举：读取 Tauri 提供的显示器列表，并生成稳定可作域名标签的显示器短 ID。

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
    let mut used_ids: Vec<String> = Vec::new();
    let mut items: Vec<WallpaperMonitor> = Vec::new();
    for monitor in &monitors {
        items.push(monitor_to_view(monitor, &primary_signature, &mut used_ids));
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

// 单个显示器转成平台无关视图：生成去重后的显示器短 ID。
fn monitor_to_view(
    monitor: &Monitor,
    primary_signature: &Option<(Option<String>, i32, i32, u32, u32)>,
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
    let base = display_id_base(Some(name.as_str()), size.width, size.height);
    let display_id = unique_display_id(&base, used_ids);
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

// 显示器短 ID 基础部分：名称清洗为小写字母数字与连字符，并附加分辨率避免同名冲突。
fn display_id_base(name: Option<&str>, width: u32, height: u32) -> String {
    let sanitized = sanitize_display_name(name.unwrap_or_default());
    if sanitized.is_empty() {
        return format!("display-{width}x{height}");
    }
    let combined = format!("{sanitized}-{width}x{height}");
    if combined.len() <= 40 {
        combined
    } else {
        let truncated: String = combined.chars().take(40).collect();
        truncated.trim_end_matches('-').to_string()
    }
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

    // 覆盖：显示器名称被清洗成可用作域名与窗口标签的小写短串，并带分辨率。
    #[test]
    fn builds_sanitized_display_ids() {
        assert_eq!(
            display_id_base(Some("\\\\.\\DISPLAY1"), 1920, 1080),
            "display1-1920x1080"
        );
        assert_eq!(
            display_id_base(Some("Built-in Retina Display"), 2560, 1600),
            "built-in-retina-display-2560x1600"
        );
        assert_eq!(display_id_base(None, 1280, 720), "display-1280x720");
        assert_eq!(sanitize_display_name("  A__B  "), "a-b");
        let mut used = vec!["display1-1920x1080".to_string()];
        assert_eq!(
            unique_display_id("display1-1920x1080", &mut used),
            "display1-1920x1080-2"
        );
        assert_eq!(
            unique_display_id("display1-1920x1080", &mut used),
            "display1-1920x1080-3"
        );
    }
}
