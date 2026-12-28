// 宿主 API 类型聚合：各域接口定义在对应 api/* 模块，这里只组合 HostApi 与推送事件。

import type { JsonValue } from "@cogx/shared/types/serde_json/JsonValue";
import { HOST_PUSH_EVENTS } from "@cogx/shared/types/events";
import type { BackupApi } from "./api/backup";
import type { CacheApi } from "./api/cache";
import type { DataApi } from "./api/data";
import type { DialogApi } from "./api/dialog";
import type { DockApi } from "./api/dock";
import type { FileApi } from "./api/file";
import type { HelperApi } from "./api/helper";
import type { LogApi } from "./api/log";
import type { PermissionApi } from "./api/permission";
import type { PluginApi } from "./api/plugin";
import type { PresetApi } from "./api/preset";
import type { SettingsApi } from "./api/settings";
import type { SourceApi } from "./api/source";
import type { SystemApi } from "./api/system";
import type { ThemeApi } from "./api/theme";
import type { TrashApi } from "./api/trash";
import type { UiApi } from "./api/ui";
import type { WallpaperApi } from "./api/wallpaper";
import type { WindowApi } from "./api/window";
import type { WorkspaceApi } from "./api/workspace";

export { HOST_PUSH_EVENTS };

export type {
  FileApi,
  FileBeginDirectoryParams,
  FilePutDirectoryFileParams,
  FileUploadMessages,
  FileUploadOptions,
  FileUploadProgress,
  FileUploadSingleParams,
} from "./api/file";
export type { WorkspaceApi } from "./api/workspace";
export type { DataApi } from "./api/data";
export type {
  PluginApi,
  PluginConfigApi,
  PluginImportApi,
  PluginRuntimeApi,
  PluginRuntimeWindowApi,
} from "./api/plugin";
export type { BackupApi } from "./api/backup";
export type { PresetApi } from "./api/preset";
export type { DockApi } from "./api/dock";
export type { WallpaperApi } from "./api/wallpaper";
export type { PermissionApi } from "./api/permission";
export type { TrashApi } from "./api/trash";
export type { LogApi } from "./api/log";
export type { CacheApi } from "./api/cache";
export type { SettingsApi } from "./api/settings";
export type { SystemApi, SystemAutostartApi } from "./api/system";
export type { SourceApi, SourceMountApi } from "./api/source";
export type { UiApi, UiDevtoolsApi, UiLanguageApi } from "./api/ui";
export type { WindowApi } from "./api/window";
export type { ThemeApi, ThemeScheduleApi } from "./api/theme";
export type { DialogApi } from "./api/dialog";
export type { HelperApi } from "./api/helper";

/// 宿主推送事件名联合类型。
export type HostPushEvent = (typeof HOST_PUSH_EVENTS)[number];

/// 宿主推送处理函数：事件名收窄为已知事件，负载由调用方按事件约定读取 JSON 字段。
export type HostPushHandler = (event: HostPushEvent, data: JsonValue) => void;

/// 宿主 API 根对象：按资源分命名空间，方法名与 HOST_METHODS 完全一致。
export interface HostApi {
  file: FileApi;
  workspace: WorkspaceApi;
  data: DataApi;
  plugin: PluginApi;
  backup: BackupApi;
  preset: PresetApi;
  dock: DockApi;
  wallpaper: WallpaperApi;
  permission: PermissionApi;
  trash: TrashApi;
  log: LogApi;
  cache: CacheApi;
  settings: SettingsApi;
  system: SystemApi;
  source: SourceApi;
  ui: UiApi;
  theme: ThemeApi;
  dialog: DialogApi;
  helper: HelperApi;
  window: WindowApi;
  /// 注册宿主推送处理器，返回取消订阅函数。
  onPush(handler: HostPushHandler): () => void;
}
