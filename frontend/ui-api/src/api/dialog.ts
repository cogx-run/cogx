// 对话框与弹窗回调域宿主 API：目录选择、原生提示与通知/确认/故障/授权提示窗回调。

import type { NotifyAckAction } from "@cogx/shared/types/NotifyAckAction";
import type { PluginFaultAction } from "@cogx/shared/types/PluginFaultAction";
import type { JsonValue } from "@cogx/shared/types/serde_json/JsonValue";
import type { HostTransport } from "@cogx/ui-api/transport";
import type { DialogApi } from "@cogx/ui-api/host-types";
import type {
  ConfirmRespondResult,
  FaultResolveResult,
  PickDirectoryResult,
  PickFilesResult,
} from "@cogx/ui-api/host-wire";

// 创建对话框域客户端：方法名与 wire 的 dialog.* 一一对应。
export function createDialogApi(transport: HostTransport): DialogApi {
  return {
    async pickDirectory(title?: string): Promise<string | null> {
      const params: { [key: string]: JsonValue } = {};
      if (title !== undefined && title.length > 0) {
        params["title"] = title;
      }
      const result = await transport.request<PickDirectoryResult>("dialog.pick_directory", params);
      return result.path;
    },

    async pickFiles(title?: string, extensions?: string[]): Promise<string[]> {
      const params: { [key: string]: JsonValue } = {};
      if (title !== undefined && title.length > 0) {
        params["title"] = title;
      }
      if (extensions !== undefined && extensions.length > 0) {
        params["extensions"] = extensions;
      }
      const result = await transport.request<PickFilesResult>("dialog.pick_files", params);
      return result.paths;
    },

    async nativeAlert(
      title: string,
      message: string,
      level?: "info" | "warning" | "error",
    ): Promise<void> {
      const params: { [key: string]: JsonValue } = { title, message };
      if (level !== undefined) {
        params["level"] = level;
      }
      await transport.request("dialog.native_alert", params);
    },

    async notifyAck(notificationId: string, action: NotifyAckAction): Promise<void> {
      await transport.request("dialog.notify_ack", { notification_id: notificationId, action });
    },

    async confirmRespond(requestId: string, confirmed: boolean): Promise<boolean> {
      const result = await transport.request<ConfirmRespondResult>("dialog.confirm_respond", {
        request_id: requestId,
        confirmed,
      });
      return result.resolved;
    },

    async faultResolve(faultId: string, action: PluginFaultAction): Promise<boolean> {
      const result = await transport.request<FaultResolveResult>("dialog.fault_resolve", {
        fault_id: faultId,
        action,
      });
      return result.resolved;
    },

    async authDismiss(): Promise<void> {
      await transport.request("dialog.auth_dismiss", {});
    },

    async permissionOpenCenter(workspaceId: string, pluginId: string): Promise<void> {
      await transport.request("dialog.permission_open_center", {
        workspace_id: workspaceId,
        plugin_id: pluginId,
      });
    },
  };
}
