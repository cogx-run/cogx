//! Windows Steam 库扫描：解析 libraryfolders.vdf 与 appmanifest，定位游戏可执行文件。

use std::path::{Path, PathBuf};

use cogx_core::contract::{LauncherKind, LauncherSource, LauncherView};

use super::normalize_name_key;
use super::skip_helper_exe;
use crate::platform::launcher::infer_capabilities;
use crate::platform::launcher::normalize_target_key;
use crate::platform::launcher::parse_acf_value;
use crate::platform::launcher::parse_vdf_paths;
use crate::platform::launcher::read_text_optional;
use crate::platform::launcher::stable_hash;

/// 扫描 Steam 库：解析 libraryfolders.vdf 与 appmanifest，定位每个游戏的可执行文件。
pub(super) fn scan_steam(steam_path: &str) -> Vec<LauncherView> {
    let mut roots: Vec<PathBuf> = Vec::new();
    let trimmed = steam_path.trim();
    if !trimmed.is_empty() {
        roots.push(PathBuf::from(trimmed));
    }
    for env_key in ["ProgramFiles(x86)", "ProgramFiles"] {
        if let Ok(base) = std::env::var(env_key) {
            let candidate = PathBuf::from(base).join("Steam");
            if candidate.is_dir() {
                roots.push(candidate);
            }
        }
    }
    let mut libraries: Vec<PathBuf> = Vec::new();
    for root in roots {
        push_unique_path(&mut libraries, &root);
        let vdf = root.join("steamapps").join("libraryfolders.vdf");
        let Some(text) = read_text_optional(&vdf) else {
            continue;
        };
        for path in parse_vdf_paths(&text) {
            push_unique_path(&mut libraries, Path::new(&path));
        }
    }
    let mut launchers: Vec<LauncherView> = Vec::new();
    for library in libraries {
        let steamapps = library.join("steamapps");
        let entries = match cogx_fs::read_dir(&steamapps) {
            Ok(value) => value,
            Err(_) => continue,
        };
        for entry in entries.flatten() {
            let file_name = entry.file_name().to_string_lossy().to_lowercase();
            if !file_name.starts_with("appmanifest_") || !file_name.ends_with(".acf") {
                continue;
            }
            let Some(text) = read_text_optional(&entry.path()) else {
                continue;
            };
            let Some(name) = parse_acf_value(&text, "name") else {
                continue;
            };
            let Some(install_name) = parse_acf_value(&text, "installdir") else {
                continue;
            };
            let app_dir = steamapps.join("common").join(&install_name);
            if !app_dir.is_dir() {
                continue;
            }
            let Some(target) = find_game_exe(&app_dir, &name, &install_name) else {
                continue;
            };
            let (open_directory, open_files) = infer_capabilities(&name, &target);
            launchers.push(LauncherView {
                launcher_id: format!("scan.{}", stable_hash(&normalize_target_key(&target))),
                name,
                icon: None,
                target,
                args: String::new(),
                sources: vec![LauncherSource::Steam],
                kind: LauncherKind::Exe,
                open_directory,
                open_files,
                publisher: None,
                version: None,
                install_dir: Some(app_dir.to_string_lossy().to_string()),
            });
        }
    }
    launchers
}

// 在游戏目录内递归查找 exe（最多两层），优先匹配游戏名或安装目录名。
fn find_game_exe(dir: &Path, name: &str, install_name: &str) -> Option<String> {
    let mut candidates: Vec<PathBuf> = Vec::new();
    collect_exe_files(dir, 2, &mut candidates);
    let name_key = normalize_name_key(name);
    let dir_key = normalize_name_key(install_name);
    let mut matches: Vec<String> = Vec::new();
    let mut fallback: Option<String> = None;
    for path in candidates {
        let stem = path
            .file_stem()
            .and_then(|value| value.to_str())
            .unwrap_or("");
        if skip_helper_exe(stem) {
            continue;
        }
        let key = normalize_name_key(stem);
        if key == name_key || key == dir_key {
            matches.push(path.to_string_lossy().to_string());
        } else if fallback.is_none() {
            fallback = Some(path.to_string_lossy().to_string());
        }
    }
    matches.sort();
    matches.into_iter().next().or(fallback)
}

// 递归收集目录内的 exe 文件；depth 为剩余层数。
fn collect_exe_files(dir: &Path, depth: usize, output: &mut Vec<PathBuf>) {
    let entries = match cogx_fs::read_dir(dir) {
        Ok(value) => value,
        Err(_) => return,
    };
    for entry in entries.flatten() {
        let path = entry.path();
        if path.is_dir() {
            if depth > 0 {
                collect_exe_files(&path, depth - 1, output);
            }
            continue;
        }
        let extension = path
            .extension()
            .and_then(|value| value.to_str())
            .unwrap_or("");
        if extension.eq_ignore_ascii_case("exe") {
            output.push(path);
        }
    }
}

// 去重追加路径，按归一化键比较。
fn push_unique_path(list: &mut Vec<PathBuf>, path: &Path) {
    let key = normalize_target_key(&path.to_string_lossy());
    for existing in list.iter() {
        if normalize_target_key(&existing.to_string_lossy()) == key {
            return;
        }
    }
    list.push(path.to_path_buf());
}
