//! 插件导入批量管线：串行导入、进度推送、自动添加到工作区、结果视图与导入日志统一在 Core 完成。
//!
//! 宿主适配层只负责参数解析与调用；上传字节写入暂存区由 Web 服务层处理，这里消费暂存会话。

use std::collections::BTreeSet;
use std::collections::HashMap;
use std::path::Path;
use std::sync::Arc;

use crate::contract::ImportOutcomeView;
use crate::contract::ImportedPluginView;
use crate::contract::ImportedThemeView;
use crate::contract::PluginName;
use crate::contract::SourceId;
use crate::contract::WorkspaceId;
use crate::import::ImportProgress;
use crate::import::ImportRename;
use crate::import::UploadSessionMeta;
use crate::import::import_staging_with_rename;
use crate::import::load_session_meta;
use crate::time::now_unix_ms;
use serde_json::json;

use super::super::state::CoreRuntime;
use super::WorkspaceRuntime;

impl CoreRuntime {
    /// 在 Core 线程批量串行导入暂存会话，保证同批插件名追号连续。
    pub fn run_import_batch(
        &self,
        workspace_id: &WorkspaceId,
        staging_ids: &[String],
        import_root: &Path,
        renames: &HashMap<String, ImportRename>,
    ) -> anyhow::Result<Vec<ImportOutcomeView>> {
        let runtime = self.workspace_data_runtime(workspace_id)?;
        if let Err(error) = runtime.rescan() {
            self.logger().log_system(
                "warn",
                Some(workspace_id),
                None,
                "plugin.import",
                "RESCAN_FAILED",
                Some(error.to_string().as_str()),
            );
        }
        let mut taken = build_taken_names(&runtime);
        let mut taken_themes = build_taken_theme_names(&runtime);
        let mut outcomes: Vec<ImportOutcomeView> = Vec::new();
        for staging_id in staging_ids {
            let before = match load_session_meta(import_root, staging_id) {
                Ok(value) => value,
                Err(error) => {
                    outcomes.push(self.failed_outcome_without_meta(
                        workspace_id,
                        staging_id,
                        error,
                    ));
                    continue;
                }
            };
            let outcome = self.import_one_staging(
                &runtime,
                workspace_id,
                staging_id,
                &before,
                &mut taken,
                &mut taken_themes,
                import_root,
                renames.get(staging_id),
            );
            outcomes.push(outcome);
        }
        self.finish_workspace_import(&runtime, workspace_id);
        Ok(outcomes)
    }

    // 导入单个会话；成功时登记添加到工作区、推送日志并组装视图，失败时按错误码级别写日志。
    #[allow(clippy::too_many_arguments)]
    fn import_one_staging(
        &self,
        runtime: &Arc<WorkspaceRuntime>,
        workspace_id: &WorkspaceId,
        staging_id: &str,
        before: &UploadSessionMeta,
        taken: &mut BTreeSet<String>,
        taken_themes: &mut BTreeSet<String>,
        import_root: &Path,
        rename: Option<&ImportRename>,
    ) -> ImportOutcomeView {
        let progress_id = staging_id.to_string();
        let mut on_progress = move |event: ImportProgress| {
            self.broadcast_host_event(
                crate::contract::HOST_EVENT_IMPORT_PROGRESS,
                json!({
                    "staging_id": progress_id,
                    "phase": event.phase.as_str(),
                    "current": event.current,
                    "total": event.total,
                }),
            );
        };
        let result = import_staging_with_rename(
            import_root,
            runtime.root(),
            workspace_id,
            staging_id,
            taken,
            taken_themes,
            now_unix_ms(),
            &mut on_progress,
            rename,
        );
        match result {
            Ok(imported) => {
                self.register_favorites(runtime, workspace_id, &imported.plugins);
                let mut plugin_views: Vec<ImportedPluginView> = Vec::new();
                let mut theme_views: Vec<ImportedThemeView> = Vec::new();
                let mut names: Vec<String> = Vec::new();
                for plugin in &imported.plugins {
                    names.push(format!(
                        "{}->{}",
                        plugin.original_name,
                        plugin.plugin_name.as_str()
                    ));
                    plugin_views.push(ImportedPluginView {
                        original_name: plugin.original_name.clone(),
                        plugin_id: plugin.plugin_id(),
                        source: plugin.source.clone(),
                        plugin_name: plugin.plugin_name.clone(),
                    });
                }
                for theme in &imported.themes {
                    names.push(format!(
                        "{}->theme:{}",
                        theme.original_name,
                        theme.theme_name.as_str()
                    ));
                    theme_views.push(ImportedThemeView {
                        original_name: theme.original_name.clone(),
                        theme_id: theme.theme_id(),
                        source: theme.source.clone(),
                        theme_name: theme.theme_name.clone(),
                    });
                }
                self.logger().log_system(
                    "info",
                    Some(workspace_id),
                    None,
                    "plugin.import",
                    "IMPORTED",
                    Some(
                        format!(
                            "staging={staging_id} name={} plugins={} themes={} names={}",
                            before.source_name,
                            plugin_views.len(),
                            theme_views.len(),
                            names.join(",")
                        )
                        .as_str(),
                    ),
                );
                ImportOutcomeView {
                    staging_id: staging_id.to_string(),
                    source_name: before.source_name.clone(),
                    ok: true,
                    error_code: None,
                    error_message: None,
                    plugins: plugin_views,
                    themes: theme_views,
                }
            }
            Err(error) => {
                // 日志记完整细节，对外结果只带安全摘要（INTERNAL 不带磁盘路径）。
                let (host_error, detail) = crate::host_error_with_detail(error);
                self.logger().log_system(
                    host_error.code.log_level(),
                    Some(workspace_id),
                    None,
                    "plugin.import",
                    "IMPORT_FAILED",
                    Some(
                        format!(
                            "staging={staging_id} name={} code={} error={detail}",
                            before.source_name,
                            host_error.code.as_str(),
                        )
                        .as_str(),
                    ),
                );
                ImportOutcomeView {
                    staging_id: staging_id.to_string(),
                    source_name: before.source_name.clone(),
                    ok: false,
                    error_code: Some(host_error.code),
                    error_message: Some(host_error.message),
                    plugins: Vec::new(),
                    themes: Vec::new(),
                }
            }
        }
    }

    // 会话记录读取失败时直接组装失败结果并记日志。
    fn failed_outcome_without_meta(
        &self,
        workspace_id: &WorkspaceId,
        staging_id: &str,
        error: anyhow::Error,
    ) -> ImportOutcomeView {
        let (host_error, detail) = crate::host_error_with_detail(error);
        self.logger().log_system(
            host_error.code.log_level(),
            Some(workspace_id),
            None,
            "plugin.import",
            "IMPORT_FAILED",
            Some(
                format!(
                    "staging={staging_id} code={} error={detail}",
                    host_error.code.as_str(),
                )
                .as_str(),
            ),
        );
        ImportOutcomeView {
            staging_id: staging_id.to_string(),
            source_name: String::new(),
            ok: false,
            error_code: Some(host_error.code),
            error_message: Some(host_error.message),
            plugins: Vec::new(),
            themes: Vec::new(),
        }
    }

    // 导入成功后的自动添加到工作区：默认禁用，失败只记日志，不回滚已落盘的插件代码。
    fn register_favorites(
        &self,
        runtime: &WorkspaceRuntime,
        workspace_id: &WorkspaceId,
        imported: &[crate::import::ImportedPlugin],
    ) {
        let mut items: Vec<(SourceId, PluginName)> = Vec::new();
        for plugin in imported {
            items.push((plugin.source.clone(), plugin.plugin_name.clone()));
        }
        if let Err(error) = runtime.add_to_workspaces(&items) {
            self.logger().log_system(
                "error",
                Some(workspace_id),
                None,
                "plugin.import",
                "REGISTER_FAILED",
                Some(error.to_string().as_str()),
            );
        }
    }

    // 批量结束后刷新扫描缓存并通知宿主页面刷新插件列表。
    fn finish_workspace_import(&self, runtime: &WorkspaceRuntime, workspace_id: &WorkspaceId) {
        if let Err(error) = runtime.rescan() {
            self.logger().log_system(
                "warn",
                Some(workspace_id),
                None,
                "plugin.import",
                "RESCAN_FAILED",
                Some(error.to_string().as_str()),
            );
        }
        self.notify_plugins_changed(workspace_id);
    }
}

// 收集工作区内已占用的插件名：已添加到工作区清单、扫描结果与插件目录下所有已有条目合并去重。
fn build_taken_names(runtime: &WorkspaceRuntime) -> BTreeSet<String> {
    let mut taken: BTreeSet<String> = BTreeSet::new();
    for entry in runtime.entries_snapshot() {
        if entry.added {
            taken.insert(entry.plugin_name.as_str().to_string());
        }
    }
    for (plugin_id, _) in runtime.scanned_snapshot() {
        if let Ok(name) = plugin_id.plugin_name() {
            taken.insert(name.as_str().to_string());
        }
    }
    crate::plugin::clean::collect_occupied_names(&runtime.plugins_root, None, &mut taken);
    taken
}

// 收集工作区私有主题目录下所有已有条目名，供主题导入重名追号。
fn build_taken_theme_names(runtime: &WorkspaceRuntime) -> BTreeSet<String> {
    let mut taken: BTreeSet<String> = BTreeSet::new();
    let themes_root = runtime
        .root()
        .join(crate::workspace::COGX_DIR_NAME)
        .join("themes");
    crate::plugin::clean::collect_occupied_names(&themes_root, None, &mut taken);
    taken
}
