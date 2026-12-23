// 宿主 API 客户端装配：按 Rust 域组合命名空间对象，并统一转发推送事件。

import type { HostApi, HostPushEvent, HostPushHandler } from "@cogx/host-api/host-types";
import type { HostTransport } from "@cogx/host-api/transport";
import { createBackupApi } from "@cogx/host-api/api/backup";
import { createCacheApi } from "@cogx/host-api/api/cache";
import { createDataApi } from "@cogx/host-api/api/data";
import { createDialogApi } from "@cogx/host-api/api/dialog";
import { createDockApi } from "@cogx/host-api/api/dock";
import { createLogApi } from "@cogx/host-api/api/log";
import { createPermissionApi } from "@cogx/host-api/api/permission";
import { createPluginApi } from "@cogx/host-api/api/plugin";
import { createPresetApi } from "@cogx/host-api/api/preset";
import { createSettingsApi } from "@cogx/host-api/api/settings";
import { createSourceApi } from "@cogx/host-api/api/source";
import { createSystemApi } from "@cogx/host-api/api/system";
import { createTrashApi } from "@cogx/host-api/api/trash";
import { createUiApi } from "@cogx/host-api/api/ui";
import { createWorkspaceApi } from "@cogx/host-api/api/workspace";

// 创建宿主 API 客户端：各域只做参数整形与结果解包，推送统一由 onPush 转发。
export function createHostApi(transport: HostTransport): HostApi {
  const pushHandlers: HostPushHandler[] = [];
  transport.setPushHandler((frame) => {
    for (const item of pushHandlers) {
      item(frame.event as HostPushEvent, frame.data);
    }
  });

  function onPush(handler: HostPushHandler): void {
    pushHandlers.push(handler);
  }

  return {
    workspace: createWorkspaceApi(transport),
    data: createDataApi(transport),
    plugin: createPluginApi(transport),
    backup: createBackupApi(transport),
    preset: createPresetApi(transport),
    dock: createDockApi(transport),
    permission: createPermissionApi(transport),
    trash: createTrashApi(transport),
    log: createLogApi(transport),
    cache: createCacheApi(transport),
    settings: createSettingsApi(transport),
    system: createSystemApi(transport),
    source: createSourceApi(transport),
    ui: createUiApi(transport),
    dialog: createDialogApi(transport),
    onPush,
  };
}
