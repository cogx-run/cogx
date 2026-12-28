// 宿主 API 客户端装配：按 Rust 域组合命名空间对象，并统一转发已知推送事件。

import { HOST_PUSH_EVENTS } from "./host-types";
import type { HostApi, HostPushEvent, HostPushHandler } from "./host-types";
import type { HostTransport } from "./transport";
import { createBackupApi } from "./api/backup";
import { createCacheApi } from "./api/cache";
import { createDataApi } from "./api/data";
import { createDialogApi } from "./api/dialog";
import { createDockApi } from "./api/dock";
import { createFileApi } from "./api/file";
import { createHelperApi } from "./api/helper";
import { createLogApi } from "./api/log";
import { createPermissionApi } from "./api/permission";
import { createPluginApi } from "./api/plugin";
import { createPresetApi } from "./api/preset";
import { createSettingsApi } from "./api/settings";
import { createSourceApi } from "./api/source";
import { createSystemApi } from "./api/system";
import { createThemeApi } from "./api/theme";
import { createTrashApi } from "./api/trash";
import { createUiApi } from "./api/ui";
import { createWallpaperApi } from "./api/wallpaper";
import { createWindowApi } from "./api/window";
import { createWorkspaceApi } from "./api/workspace";

// 创建宿主 API 客户端：各域直接转发同名 wire 方法，推送按事件白名单过滤并隔离异常。
export function createHostApi(transport: HostTransport): HostApi {
  const pushHandlers: HostPushHandler[] = [];
  const knownEvents = new Set<string>(HOST_PUSH_EVENTS);

  transport.setPushHandler((frame) => {
    if (!knownEvents.has(frame.event)) {
      return;
    }
    const event = frame.event as HostPushEvent;
    for (const handler of pushHandlers.slice()) {
      try {
        handler(event, frame.data);
      } catch (error) {
        console.error("[cogx] host push handler failed", event, error);
      }
    }
  });

  // 注册推送处理器并返回取消订阅函数；重复取消安全。
  function onPush(handler: HostPushHandler): () => void {
    pushHandlers.push(handler);
    return () => {
      const index = pushHandlers.indexOf(handler);
      if (index >= 0) {
        pushHandlers.splice(index, 1);
      }
    };
  }

  return {
    file: createFileApi(transport),
    workspace: createWorkspaceApi(transport),
    data: createDataApi(transport),
    plugin: createPluginApi(transport),
    backup: createBackupApi(transport),
    preset: createPresetApi(transport),
    dock: createDockApi(transport),
    wallpaper: createWallpaperApi(transport),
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
    helper: createHelperApi(transport),
    window: createWindowApi(transport),
    onPush,
  };
}
