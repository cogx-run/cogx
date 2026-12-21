// 宿主浮窗与对话框：通知点击/关闭、确认应答、故障处理、授权窗与控制中心定位。

import type { JsonValue } from "@shared/types/serde_json/JsonValue";
import type { PluginFaultAction } from "@shared/types/PluginFaultAction";
import type { HostTransport } from "@host-api/transport";
import type {
  ConfirmRespondResult,
  FaultResolveResult,
  PickDirectoryResult,
} from "@host-api/host-types";

// 创建该域宿主 API 客户端。
export function createDialogHostApi(transport: HostTransport) {
  async function notifyClick(notificationId: string): Promise<void> {
    await transport.request("notify.click", { notification_id: notificationId });
  }

  async function notifyDismiss(notificationId: string): Promise<void> {
    await transport.request("notify.dismiss", { notification_id: notificationId });
  }

  async function confirmRespond(requestId: string, confirmed: boolean): Promise<boolean> {
    const result = await transport.request<ConfirmRespondResult>("confirm.respond", {
      request_id: requestId,
      confirmed,
    });
    return result.resolved;
  }

  async function resolvePluginFault(faultId: string, action: PluginFaultAction): Promise<boolean> {
    const result = await transport.request<FaultResolveResult>("fault.resolve", {
      fault_id: faultId,
      action,
    });
    return result.resolved;
  }

  async function permissionOpenCenter(workspaceId: string, pluginId: string): Promise<void> {
    await transport.request("permission.open_center", {
      workspace_id: workspaceId,
      plugin_id: pluginId,
    });
  }

  async function dismissAuth(): Promise<void> {
    await transport.request("auth.dismiss", {});
  }

  async function openDevtools(windowLabel: string): Promise<void> {
    await transport.request("internal.open_devtools", { window_label: windowLabel });
  }

  async function pickDirectory(title?: string): Promise<string | null> {
    const params: Record<string, JsonValue> = {};
    if (title !== undefined && title.length > 0) {
      params["title"] = title;
    }
    const result = await transport.request<PickDirectoryResult>("dialog.pick_directory", params);
    return result.path;
  }

  async function nativeAlert(
    title: string,
    message: string,
    level?: "info" | "warning" | "error",
  ): Promise<void> {
    const params: Record<string, JsonValue> = { title, message };
    if (level !== undefined) {
      params["level"] = level;
    }
    await transport.request("dialog.native_alert", params);
  }

  return {
    notifyClick,
    notifyDismiss,
    confirmRespond,
    resolvePluginFault,
    permissionOpenCenter,
    dismissAuth,
    openDevtools,
    pickDirectory,
    nativeAlert,
  };
}
