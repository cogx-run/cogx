//! 源码导入上传端点的路径常量：Rust 路由注册与前端上传客户端共用同一份，避免两边各写一遍。

/// 单文件上传（POST，query 带 `kind` 与 `name`）。
pub const IMPORT_UPLOAD_PATH: &str = "/__plugin_api/import/upload";

/// 文件夹上传开始（POST，query 带 `name`）。
pub const IMPORT_BEGIN_PATH: &str = "/__plugin_api/import/begin";

/// 文件夹上传单个文件（PUT，query 带 `staging_id` 与 `path`）。
pub const IMPORT_FILE_PATH: &str = "/__plugin_api/import/file";

// ============================================================================
// 单元测试
// ============================================================================

#[cfg(test)]
mod tests {
    use super::IMPORT_BEGIN_PATH;
    use super::IMPORT_FILE_PATH;
    use super::IMPORT_UPLOAD_PATH;

    // 覆盖：导出三个上传端点路径到共享类型目录，供 ui-api 直接引用。
    #[test]
    fn export_bindings_import_endpoints() -> anyhow::Result<()> {
        let directory = std::path::PathBuf::from(env!("CARGO_MANIFEST_DIR"))
            .join("..")
            .join("..")
            .join("frontend")
            .join("shared")
            .join("types");
        std::fs::create_dir_all(&directory)?;
        let mut output = String::new();
        output.push_str("// 由 Rust 契约常量自动生成，禁止手改。\n\n");
        output.push_str(&format!(
            "export const IMPORT_UPLOAD_PATH = \"{IMPORT_UPLOAD_PATH}\";\n"
        ));
        output.push_str(&format!(
            "export const IMPORT_BEGIN_PATH = \"{IMPORT_BEGIN_PATH}\";\n"
        ));
        output.push_str(&format!(
            "export const IMPORT_FILE_PATH = \"{IMPORT_FILE_PATH}\";\n"
        ));
        std::fs::write(directory.join("import_endpoints.ts"), output)?;
        Ok(())
    }
}
