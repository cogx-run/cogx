//! 挂载源目录清单 `.cogx-source.json`：读取校验、首次登记写入稳定来源标识与只读目录兜底。

use std::io::ErrorKind;
use std::path::Path;

use cogx_fs as fs;
use serde::Deserialize;
use serde::Serialize;

use crate::contract::SourceId;
use crate::error::CogxError;
use crate::file::write_json_atomic;
use crate::source_identity::MOUNT_MANIFEST_FILE;
use crate::source_identity::mount_source_id_for_path_text;
use crate::source_identity::mount_source_id_from_hex;
use crate::source_identity::random_hex_32;

/// 挂载源目录内清单：仅保存稳定来源标识，随目录携带。
#[derive(Debug, Clone, Serialize, Deserialize)]
struct MountSourceManifest {
    /// 清单中的来源标识，必须是 `mount-<32hex>`。
    id: String,
}

/// 解析挂载源标识：优先读取目录清单，缺清单时生成随机标识并写回；只读目录退回路径哈希。
pub(super) fn resolve_mount_source_id(
    canonical_directory: &Path,
    path_text: &str,
) -> anyhow::Result<SourceId> {
    let manifest_path = canonical_directory.join(MOUNT_MANIFEST_FILE);
    match fs::read_to_string(&manifest_path) {
        Ok(raw) => parse_manifest(&raw),
        Err(error) if error.kind() == ErrorKind::NotFound => {
            write_new_manifest(&manifest_path, path_text)
        }
        Err(error) if error.kind() == ErrorKind::PermissionDenied => {
            mount_source_id_for_path_text(path_text)
        }
        Err(error) => Err(CogxError::invalid_argument(format!(
            "failed to read mount source manifest: {error}"
        ))
        .into()),
    }
}

// 校验清单内容：JSON 损坏或标识不是 mount-<32hex> 时直接报错，不悄悄重建。
fn parse_manifest(raw: &str) -> anyhow::Result<SourceId> {
    let manifest: MountSourceManifest = serde_json::from_str(raw).map_err(|error| {
        CogxError::invalid_argument(format!("mount source manifest is invalid: {error}"))
    })?;
    let source_id = SourceId::parse(manifest.id.trim()).map_err(|_| {
        CogxError::invalid_argument("mount source manifest id must be mount-<32hex>")
    })?;
    if !source_id.is_mount() {
        return Err(
            CogxError::invalid_argument("mount source manifest id must be mount-<32hex>").into(),
        );
    }
    Ok(source_id)
}

// 首次登记生成随机标识并写回清单；目录不可写时退回规范化路径哈希，该标识只在本机有效。
fn write_new_manifest(manifest_path: &Path, path_text: &str) -> anyhow::Result<SourceId> {
    let hex = random_hex_32()?;
    let source_id = mount_source_id_from_hex(&hex)?;
    let manifest = MountSourceManifest {
        id: source_id.as_str().to_string(),
    };
    match write_json_atomic(manifest_path, &manifest) {
        Ok(()) => Ok(source_id),
        Err(_) => mount_source_id_for_path_text(path_text),
    }
}
