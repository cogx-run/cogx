// 宿主 API 客户端装配：按 Rust 域组合命名空间对象，并统一转发推送事件。

import type { HostApi, HostPushEvent, HostPushHandler } from "@cogx/ui-api/host-types";
import type { HostTransport } from "@cogx/ui-api/transport";
import { createBackupApi } from "@cogx/ui-api/api/backup";
import { createCacheApi } from "@cogx/ui-api/api/cache";
import { createDataApi } from "@cogx/ui-api/api/data";
import { createDialogApi } from "@cogx/ui-api/api/dialog";
import { createDockApi } from "@cogx/ui-api/api/dock";
import { createFileApi } from "@cogx/ui-api/api/file";
import { createLogApi } from "@cogx/ui-api/api/log";
import { createPermissionApi } from "@cogx/ui-api/api/permission";
import { createPluginApi } from "@cogx/ui-api/api/plugin";
import { createPresetApi } from "@cogx/ui-api/api/preset";
import { createSettingsApi } from "@cogx/ui-api/api/settings";
import { createSourceApi } from "@cogx/ui-api/api/source";
import { createSystemApi } from "@cogx/ui-api/api/system";
import { createThemeApi } from "@cogx/ui-api/api/theme";
import { createTrashApi } from "@cogx/ui-api/api/trash";
import { createUiApi } from "@cogx/ui-api/api/ui";
import { createWorkspaceApi } from "@cogx/ui-api/api/workspace";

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
    file: createFileApi(transport),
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
    theme: createThemeApi(transport),
    dialog: createDialogApi(transport),
    onPush,
  };
}
