//! 宿主权限变更编排：落盘授权、同步运行期快照、广播与审计日志统一在 Core 完成。
//!
//! 宿主适配层只做参数解析与结果包装，不再自己拼「写盘 → 改内存 → 广播 → 记日志」流程。

use crate::WorkspaceAccess;
use crate::contract::AuthRecord;
use crate::contract::PermissionRecordView;
use crate::contract::PluginId;
use crate::contract::WorkspaceFileEntry;
use crate::contract::WorkspaceId;
use crate::quota_mb_to_bytes;
use serde_json::json;

use super::CoreRuntime;

impl CoreRuntime {
    /// 读取插件当前授权记录：运行中优先内存快照，未运行回退磁盘。
    pub fn read_permission_record(
        &self,
        workspace_id: &WorkspaceId,
        plugin_id: &PluginId,
    ) -> anyhow::Result<AuthRecord> {
        let runtime = self.workspace_data_runtime(workspace_id)?;
        let record = self
            .plugin_auth_snapshot(workspace_id, plugin_id)
            .unwrap_or_else(|| runtime.permissions().read_record(plugin_id));
        Ok(record)
    }

    /// 列出工作区全部已落盘授权记录，供前端与插件资源组合授权标记。
    pub fn list_permission_records(
        &self,
        workspace_id: &WorkspaceId,
    ) -> anyhow::Result<Vec<PermissionRecordView>> {
        let runtime = self.workspace_data_runtime(workspace_id)?;
        Ok(runtime.permissions().list_records())
    }

    /// 列出授权文件树指定目录的直接子项，供授权弹窗选择目录。
    pub fn permission_entries(
        &self,
        workspace_id: &WorkspaceId,
        path: &str,
    ) -> anyhow::Result<Vec<WorkspaceFileEntry>> {
        let runtime = self.workspace_data_runtime(workspace_id)?;
        runtime.files().list_grant_entries(path)
    }

    /// 授予或撤回单个网络主机：落盘后同步快照、广播变更并记审计日志。
    pub fn set_permission_network(
        &self,
        workspace_id: &WorkspaceId,
        plugin_id: &PluginId,
        host: &str,
        allowed: bool,
    ) -> anyhow::Result<AuthRecord> {
        let runtime = self.workspace_data_runtime(workspace_id)?;
        let record = runtime
            .permissions()
            .set_network(plugin_id, host, allowed)?;
        let detail = format!("host={host} allowed={allowed}");
        Ok(self.finish_permission_change(
            workspace_id,
            plugin_id,
            record,
            "NETWORK_UPDATED",
            detail.as_str(),
        ))
    }

    /// 授予或撤回目录访问范围：落盘后同步快照、广播变更并记审计日志。
    pub fn set_permission_workspace(
        &self,
        workspace_id: &WorkspaceId,
        plugin_id: &PluginId,
        access_text: &str,
        path: &str,
        allowed: bool,
    ) -> anyhow::Result<AuthRecord> {
        let access = WorkspaceAccess::parse(access_text)?;
        let runtime = self.workspace_data_runtime(workspace_id)?;
        let record = runtime
            .permissions()
            .set_workspace_dir(plugin_id, access, path, allowed)?;
        let detail = format!(
            "access={} path={} allowed={}",
            access.as_str(),
            path,
            allowed
        );
        Ok(self.finish_permission_change(
            workspace_id,
            plugin_id,
            record,
            "WORKSPACE_UPDATED",
            detail.as_str(),
        ))
    }

    /// 授予或撤回外部静态资源 CSP 放宽项：落盘后同步快照、广播变更并记审计日志。
    pub fn set_permission_csp_static(
        &self,
        workspace_id: &WorkspaceId,
        plugin_id: &PluginId,
        allowed: bool,
    ) -> anyhow::Result<AuthRecord> {
        let runtime = self.workspace_data_runtime(workspace_id)?;
        let record = runtime.permissions().set_csp_static(plugin_id, allowed)?;
        let detail = format!("static={allowed}");
        Ok(self.finish_permission_change(
            workspace_id,
            plugin_id,
            record,
            "CSP_UPDATED",
            detail.as_str(),
        ))
    }

    /// 调整插件存储配额（MB）：落盘后同步运行中存储服务、快照、广播与审计日志。
    pub fn set_permission_quota(
        &self,
        workspace_id: &WorkspaceId,
        plugin_id: &PluginId,
        quota_mb: u32,
    ) -> anyhow::Result<AuthRecord> {
        let runtime = self.workspace_data_runtime(workspace_id)?;
        let record = runtime.permissions().set_quota_mb(plugin_id, quota_mb)?;
        runtime
            .storage()
            .set_quota(plugin_id, quota_mb_to_bytes(record.quota_mb));
        let detail = format!("quota_mb={quota_mb}");
        Ok(self.finish_permission_change(
            workspace_id,
            plugin_id,
            record,
            "QUOTA_UPDATED",
            detail.as_str(),
        ))
    }

    /// 保存完整授权记录：一次性校验落盘、同步存储配额、运行期快照、广播与审计日志。
    pub fn save_permission_record(
        &self,
        workspace_id: &WorkspaceId,
        plugin_id: &PluginId,
        record: AuthRecord,
    ) -> anyhow::Result<AuthRecord> {
        let runtime = self.workspace_data_runtime(workspace_id)?;
        let saved = runtime.permissions().save_record(plugin_id, record)?;
        runtime
            .storage()
            .set_quota(plugin_id, quota_mb_to_bytes(saved.quota_mb));
        Ok(self.finish_permission_change(workspace_id, plugin_id, saved, "SAVED", "record saved"))
    }

    // 授权落盘后的统一收尾：同步运行期快照、广播变更并写审计日志。
    fn finish_permission_change(
        &self,
        workspace_id: &WorkspaceId,
        plugin_id: &PluginId,
        record: AuthRecord,
        result: &str,
        detail: &str,
    ) -> AuthRecord {
        self.update_plugin_auth(workspace_id, plugin_id, record.clone());
        self.notify_permissions_changed(workspace_id, plugin_id);
        self.logger().log_system(
            "info",
            Some(workspace_id),
            Some(plugin_id),
            "plugin.permission",
            result,
            Some(detail),
        );
        record
    }

    // 通知宿主前端某插件的授权记录发生变化。
    fn notify_permissions_changed(&self, workspace_id: &WorkspaceId, plugin_id: &PluginId) {
        self.broadcast_host_event(
            crate::contract::HOST_EVENT_PERMISSIONS_CHANGED,
            json!({
                "workspace_id": workspace_id.as_str(),
                "plugin_id": plugin_id.as_str(),
            }),
        );
    }
}
