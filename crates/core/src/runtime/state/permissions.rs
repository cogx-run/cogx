//! 宿主权限变更编排：落盘授权、同步运行期快照、广播与审计日志统一在 Core 完成。
//!
//! 宿主适配层只做参数解析与结果包装，不再自己拼「写盘 → 改内存 → 广播 → 记日志」流程。

use crate::CogxError;
use crate::WorkspaceAccess;
use crate::contract::AuthRecord;
use crate::contract::PluginId;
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
        let runtime = self.workspace_runtime(workspace_id)?;
        let record = self
            .plugin_auth_snapshot(workspace_id, plugin_id)
            .unwrap_or_else(|| runtime.permissions().read_record(plugin_id));
        Ok(record)
    }

    /// 授予或撤回单个网络主机：落盘后同步快照、广播变更并记审计日志。
    pub fn set_permission_network(
        &self,
        workspace_id: &WorkspaceId,
        plugin_id: &PluginId,
        host: &str,
        allowed: bool,
    ) -> anyhow::Result<AuthRecord> {
        let runtime = self.workspace_runtime(workspace_id)?;
        let record = runtime
            .permissions()
            .set_network(plugin_id, host, allowed)?;
        self.update_plugin_auth(workspace_id, plugin_id, record.clone());
        self.notify_permissions_changed(workspace_id, plugin_id);
        self.logger().log_system(
            "info",
            Some(workspace_id),
            Some(plugin_id),
            "plugin.permission",
            "NETWORK_UPDATED",
            Some(format!("host={host} allowed={allowed}").as_str()),
        );
        Ok(record)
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
        let runtime = self.workspace_runtime(workspace_id)?;
        let record = runtime
            .permissions()
            .set_workspace_dir(plugin_id, access, path, allowed)?;
        self.update_plugin_auth(workspace_id, plugin_id, record.clone());
        self.notify_permissions_changed(workspace_id, plugin_id);
        self.logger().log_system(
            "info",
            Some(workspace_id),
            Some(plugin_id),
            "plugin.permission",
            "WORKSPACE_UPDATED",
            Some(
                format!(
                    "access={} path={} allowed={}",
                    access.as_str(),
                    path,
                    allowed
                )
                .as_str(),
            ),
        );
        Ok(record)
    }

    /// 调整插件存储配额（MB）：落盘后同步运行中存储服务、快照、广播与审计日志。
    pub fn set_permission_quota(
        &self,
        workspace_id: &WorkspaceId,
        plugin_id: &PluginId,
        quota_mb: u32,
    ) -> anyhow::Result<AuthRecord> {
        let runtime = self.workspace_runtime(workspace_id)?;
        let record = runtime.permissions().set_quota_mb(plugin_id, quota_mb)?;
        runtime
            .storage()
            .set_quota(plugin_id, quota_mb_to_bytes(record.quota_mb));
        self.update_plugin_auth(workspace_id, plugin_id, record.clone());
        self.notify_permissions_changed(workspace_id, plugin_id);
        self.logger().log_system(
            "info",
            Some(workspace_id),
            Some(plugin_id),
            "plugin.permission",
            "QUOTA_UPDATED",
            Some(format!("quota_mb={quota_mb}").as_str()),
        );
        Ok(record)
    }

    /// 把配额入参校验成 u32，超范围按参数错误返回。
    pub fn parse_quota_mb(quota_mb: u64) -> anyhow::Result<u32> {
        u32::try_from(quota_mb)
            .map_err(|_| CogxError::invalid_argument("quota_mb is out of range").into())
    }

    // 通知宿主前端某插件的授权记录发生变化。
    fn notify_permissions_changed(&self, workspace_id: &WorkspaceId, plugin_id: &PluginId) {
        self.broadcast_host_event(
            "permissions-changed",
            json!({
                "workspace_id": workspace_id.as_str(),
                "plugin_id": plugin_id.as_str(),
            }),
        );
    }
}
