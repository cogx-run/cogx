// 宿主浮窗与对话框：通知应答、确认应答、故障处理、授权窗关闭与系统对话框。

import type { JsonValue } from "@shared/types/serde_json/JsonValue";
import type { NotifyAckAction } from "@shared/types/NotifyAckAction";
import type { PluginFaultAction } from "@shared/types/PluginFaultAction";
import type { HostTransport } from "@host-api/transport";
import type {
  ConfirmRespondResult,
  FaultResolveResult,
  PickDirectoryResult,
} from "@host-api/host-types";

// 创建该域宿主 API 客户端。
export function createDialogHostApi(transport: HostTransport) {
  async function notifyAck(notificationId: string, action: NotifyAckAction): Promise<void> {
    await transport.request("notify.ack", { notification_id: notificationId, action });
  }

  async function confirmRespond(requestId: string, confirmed: boolean): Promise<boolean> {
    const result = await transport.request<ConfirmRespondResult>("confirm.respond", {
      request_id: requestId,
      confirmed,
    });
    return result.resolved;
  }

  async function faultResolve(faultId: string, action: PluginFaultAction): Promise<boolean> {
    const result = await transport.request<FaultResolveResult>("fault.resolve", {
      fault_id: faultId,
      action,
    });
    return result.resolved;
  }

  async function authDismiss(): Promise<void> {
    await transport.request("auth.dismiss", {});
  }

  async function uiOpenDevtools(windowLabel: string): Promise<void> {
    await transport.request("ui.open_devtools", { window_label: windowLabel });
  }

  async function dialogPickDirectory(title?: string): Promise<string | null> {
    const params: { [key: string]: JsonValue } = {};
    if (title !== undefined && title.length > 0) {
      params["title"] = title;
    }
    const result = await transport.request<PickDirectoryResult>("dialog.pick_directory", params);
    return result.path;
  }

  async function dialogNativeAlert(
    title: string,
    message: string,
    level?: "info" | "warning" | "error",
  ): Promise<void> {
    const params: { [key: string]: JsonValue } = { title, message };
    if (level !== undefined) {
      params["level"] = level;
    }
    await transport.request("dialog.native_alert", params);
  }

  return {
    notifyAck,
    confirmRespond,
    faultResolve,
    authDismiss,
    uiOpenDevtools,
    dialogPickDirectory,
    dialogNativeAlert,
  };
}
