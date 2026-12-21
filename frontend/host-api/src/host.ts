// 宿主 API 客户端装配：把各域方法按 HostApi 契约组合成统一客户端，并转发推送事件。

import type { HostApi, HostPushEvent, HostPushHandler } from "@host-api/host-types";
import type { HostTransport } from "@host-api/transport";
import { createBackupHostApi } from "@host-api/host/backup";
import { createDialogHostApi } from "@host-api/host/dialog";
import { createImportHostApi } from "@host-api/host/import";
import { createPermissionHostApi } from "@host-api/host/permission";
import { createPluginHostApi } from "@host-api/host/plugin";
import { createPresetHostApi } from "@host-api/host/preset";
import { createSystemHostApi } from "@host-api/host/system";
import { createTrashHostApi } from "@host-api/host/trash";
import { createWorkspaceHostApi } from "@host-api/host/workspace";

// 创建宿主 API 客户端：各域方法只做参数整形与结果解包，推送统一由 onPush 转发。
export function createHostApi(transport: HostTransport): HostApi {
  const pushHandlers: HostPushHandler[] = [];
  function onPush(handler: HostPushHandler): void {
    pushHandlers.push(handler);
    transport.setPushHandler((frame) => {
      for (const item of pushHandlers) {
        item(frame.event as HostPushEvent, frame.data);
      }
    });
  }

  return {
    ...createWorkspaceHostApi(transport),
    ...createSystemHostApi(transport),
    ...createPluginHostApi(transport),
    ...createBackupHostApi(transport),
    ...createPresetHostApi(transport),
    ...createImportHostApi(transport),
    ...createTrashHostApi(transport),
    ...createPermissionHostApi(transport),
    ...createDialogHostApi(transport),
    onPush,
  };
}
