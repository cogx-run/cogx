// 对话框与弹窗回调域宿主 API：方法名、入参与返回值与 Rust 契约一一对应。

import type { DialogConfirmRespondParams } from "@cogx/shared/types/DialogConfirmRespondParams";
import type { DialogFaultResolveParams } from "@cogx/shared/types/DialogFaultResolveParams";
import type { DialogNativeAlertParams } from "@cogx/shared/types/DialogNativeAlertParams";
import type { DialogPermissionOpenCenterParams } from "@cogx/shared/types/DialogPermissionOpenCenterParams";
import type { DialogPickDirectoryParams } from "@cogx/shared/types/DialogPickDirectoryParams";
import type { DialogPickDirectoryResult } from "@cogx/shared/types/DialogPickDirectoryResult";
import type { DialogPickFilesParams } from "@cogx/shared/types/DialogPickFilesParams";
import type { DialogPickFilesResult } from "@cogx/shared/types/DialogPickFilesResult";
import type { NotifyAckParams } from "@cogx/shared/types/NotifyAckParams";
import type { OkResult } from "@cogx/shared/types/OkResult";
import type { ResolvedResult } from "@cogx/shared/types/ResolvedResult";
import type { HostTransport } from "../transport";

/// 对话框与弹窗回调域 API。
export interface DialogApi {
  pick_directory(params?: DialogPickDirectoryParams): Promise<DialogPickDirectoryResult>;
  pick_files(params?: DialogPickFilesParams): Promise<DialogPickFilesResult>;
  native_alert(params: DialogNativeAlertParams): Promise<OkResult>;
  notify_ack(params: NotifyAckParams): Promise<OkResult>;
  confirm_respond(params: DialogConfirmRespondParams): Promise<ResolvedResult>;
  fault_resolve(params: DialogFaultResolveParams): Promise<ResolvedResult>;
  auth_dismiss(): Promise<OkResult>;
  permission_open_center(params: DialogPermissionOpenCenterParams): Promise<OkResult>;
}

// 创建对话框域客户端：每个方法直接转发同名 wire 方法。
export function createDialogApi(transport: HostTransport): DialogApi {
  return {
    pick_directory: (params: DialogPickDirectoryParams = {}) =>
      transport.request<DialogPickDirectoryResult>("dialog.pick_directory", params),
    pick_files: (params: DialogPickFilesParams = {}) =>
      transport.request<DialogPickFilesResult>("dialog.pick_files", params),
    native_alert: (params: DialogNativeAlertParams) =>
      transport.request<OkResult>("dialog.native_alert", params),
    notify_ack: (params: NotifyAckParams) =>
      transport.request<OkResult>("dialog.notify_ack", params),
    confirm_respond: (params: DialogConfirmRespondParams) =>
      transport.request<ResolvedResult>("dialog.confirm_respond", params),
    fault_resolve: (params: DialogFaultResolveParams) =>
      transport.request<ResolvedResult>("dialog.fault_resolve", params),
    auth_dismiss: () => transport.request<OkResult>("dialog.auth_dismiss", {}),
    permission_open_center: (params: DialogPermissionOpenCenterParams) =>
      transport.request<OkResult>("dialog.permission_open_center", params),
  };
}
