// @cogx/ui-api 公共入口：UI 层只从这里导入客户端、API 与错误工具。

export { createHostClient } from "./client";
export type { HostClient, HostClientOptions, HostPushEvent } from "./client";
export type { HostApi } from "./host";
export type { HostPushMap, ImportProgressEvent } from "./host-events";
export type { HostEventMap } from "@cogx/shared/types/host_events";
export { HOST_PUSH_EVENTS } from "@cogx/shared/types/events";
export type {
  ImportUploadApi,
  ImportUploadDirectoryFile,
  ImportUploadDirectoryParams,
  ImportUploadFileParams,
  ImportUploadMessages,
  ImportUploadOptions,
  ImportUploadProgress,
} from "./import-upload";
export { createHostError, errorDetail, errorMessage, setHostErrorTranslator } from "./error";
export type { HostApiError, HostErrorTranslator } from "./error";
