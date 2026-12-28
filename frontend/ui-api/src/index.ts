// @cogx/ui-api 公共入口：UI 层只从这里导入客户端、API 类型与错误工具。

export { createHostClient } from "./client";
export type { HostClient, HostClientOptions } from "./client";
export { HOST_PUSH_EVENTS } from "./host-types";
export type {
  BackupApi,
  CacheApi,
  DataApi,
  DialogApi,
  DockApi,
  FileApi,
  FileBeginDirectoryParams,
  FilePutDirectoryFileParams,
  FileUploadMessages,
  FileUploadOptions,
  FileUploadProgress,
  FileUploadSingleParams,
  HelperApi,
  HostApi,
  HostPushEvent,
  HostPushHandler,
  LogApi,
  PermissionApi,
  PluginApi,
  PluginConfigApi,
  PluginImportApi,
  PluginRuntimeApi,
  PluginRuntimeWindowApi,
  PresetApi,
  SettingsApi,
  SourceApi,
  SourceMountApi,
  SystemApi,
  SystemAutostartApi,
  ThemeApi,
  ThemeScheduleApi,
  TrashApi,
  UiApi,
  UiDevtoolsApi,
  UiLanguageApi,
  WallpaperApi,
  WindowApi,
  WorkspaceApi,
} from "./host-types";
export { createHostError, errorMessage, setHostErrorTranslator } from "./error";
export type { HostApiError, HostErrorTranslator } from "./error";
