// 构建脚本：生成 Tauri 应用清单，并把随包 assets 编进二进制后写出文件清单与内容摘要。

use std::fs;
use std::path::Path;
use std::path::PathBuf;

// 递归收集目录下的全部文件，按相对路径排序保证摘要稳定。
fn collect_files(root: &Path, directory: &Path, output: &mut Vec<PathBuf>) -> std::io::Result<()> {
    let mut entries = fs::read_dir(directory)?.collect::<Result<Vec<_>, _>>()?;
    entries.sort_by_key(|entry| entry.file_name());
    for entry in entries {
        let path = entry.path();
        if path.is_dir() {
            collect_files(root, &path, output)?;
        } else if path.is_file() {
            output.push(path);
        }
    }
    if directory == root {
        output.sort();
    }
    Ok(())
}

// 计算 FNV-1a 64 摘要：覆盖相对路径与文件内容，返回 16 位小写十六进制。
fn digest(files: &[(String, PathBuf)]) -> std::io::Result<String> {
    let mut hash: u64 = 0xcbf29ce484222325;
    for (relative, path) in files {
        for byte in relative.as_bytes() {
            hash ^= u64::from(*byte);
            hash = hash.wrapping_mul(0x100000001b3);
        }
        hash ^= 0xff;
        hash = hash.wrapping_mul(0x100000001b3);
        let bytes = fs::read(path)?;
        for byte in bytes {
            hash ^= u64::from(byte);
            hash = hash.wrapping_mul(0x100000001b3);
        }
    }
    Ok(format!("{hash:016x}"))
}

fn main() {
    let manifest_dir = match std::env::var("CARGO_MANIFEST_DIR") {
        Ok(value) => PathBuf::from(value),
        Err(error) => {
            eprintln!("missing CARGO_MANIFEST_DIR: {error}");
            std::process::exit(1);
        }
    };
    let assets_root = manifest_dir.join("..").join("assets");
    println!("cargo:rerun-if-changed={}", assets_root.display());
    let mut paths = Vec::new();
    if let Err(error) = collect_files(&assets_root, &assets_root, &mut paths) {
        eprintln!("failed to scan assets {}: {error}", assets_root.display());
        std::process::exit(1);
    }
    let mut files = Vec::new();
    for path in paths {
        let relative = match path.strip_prefix(&assets_root) {
            Ok(value) => value.to_string_lossy().replace('\\', "/"),
            Err(error) => {
                eprintln!("failed to relativize asset {}: {error}", path.display());
                std::process::exit(1);
            }
        };
        println!("cargo:rerun-if-changed={}", path.display());
        files.push((relative, path));
    }
    let assets_digest = match digest(&files) {
        Ok(value) => value,
        Err(error) => {
            eprintln!("failed to digest assets: {error}");
            std::process::exit(1);
        }
    };
    let mut manifest = String::new();
    manifest.push_str("// 构建脚本生成：内置资源清单与内容摘要，请勿手改。\n");
    manifest.push_str("pub struct EmbeddedAsset {\n");
    manifest.push_str("    pub path: &'static str,\n");
    manifest.push_str("    pub bytes: &'static [u8],\n");
    manifest.push_str("}\n\n");
    manifest.push_str(&format!(
        "pub const DIGEST: &str = \"{assets_digest}\";\n\n"
    ));
    manifest.push_str("pub const ASSETS: &[EmbeddedAsset] = &[\n");
    for (relative, path) in &files {
        let absolute = path.to_string_lossy().replace('\\', "/");
        manifest.push_str("    EmbeddedAsset {\n");
        manifest.push_str(&format!(
            "        path: \"{}\",\n",
            relative.replace('"', "\\\"")
        ));
        manifest.push_str(&format!(
            "        bytes: include_bytes!(\"{}\"),\n",
            absolute.replace('"', "\\\"")
        ));
        manifest.push_str("    },\n");
    }
    manifest.push_str("];\n");
    let out_dir = match std::env::var("OUT_DIR") {
        Ok(value) => PathBuf::from(value),
        Err(error) => {
            eprintln!("missing OUT_DIR: {error}");
            std::process::exit(1);
        }
    };
    if let Err(error) = fs::write(out_dir.join("embedded_assets.rs"), manifest) {
        eprintln!("failed to write embedded assets manifest: {error}");
        std::process::exit(1);
    }

    let attributes = tauri_build::Attributes::new()
        .app_manifest(tauri_build::AppManifest::new().commands(&["cogx_ipc", "cogx_ipc_open"]));
    if let Err(error) = tauri_build::try_build(attributes) {
        eprintln!("tauri build script failed: {error}");
        std::process::exit(1);
    }
}
