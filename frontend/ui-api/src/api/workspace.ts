// 工作区域宿主 API：方法名、入参与返回值与 Rust 契约一一对应。

import type { OkResult } from "@cogx/shared/types/OkResult";
import type { WorkspaceCreateParams } from "@cogx/shared/types/WorkspaceCreateParams";
import type { WorkspaceFileListParams } from "@cogx/shared/types/WorkspaceFileListParams";
import type { WorkspaceFileListResult } from "@cogx/shared/types/WorkspaceFileListResult";
import type { WorkspaceFileOpenParams } from "@cogx/shared/types/WorkspaceFileOpenParams";
import type { WorkspaceFilePreviewResult } from "@cogx/shared/types/WorkspaceFilePreviewResult";
import type { WorkspaceFileReadParams } from "@cogx/shared/types/WorkspaceFileReadParams";
import type { WorkspaceFileSearchParams } from "@cogx/shared/types/WorkspaceFileSearchParams";
import type { WorkspaceFileSearchResult } from "@cogx/shared/types/WorkspaceFileSearchResult";
import type { WorkspaceIdParams } from "@cogx/shared/types/WorkspaceIdParams";
import type { WorkspaceListParams } from "@cogx/shared/types/WorkspaceListParams";
import type { WorkspaceListResult } from "@cogx/shared/types/WorkspaceListResult";
import type { WorkspacePathCheckParams } from "@cogx/shared/types/WorkspacePathCheckParams";
import type { WorkspacePathCheckResult } from "@cogx/shared/types/WorkspacePathCheckResult";
import type { WorkspacePathParams } from "@cogx/shared/types/WorkspacePathParams";
import type { WorkspaceReorderParams } from "@cogx/shared/types/WorkspaceReorderParams";
import type { WorkspaceResult } from "@cogx/shared/types/WorkspaceResult";
import type { WorkspaceTabTargetParams } from "@cogx/shared/types/WorkspaceTabTargetParams";
import type { WorkspaceTabsCloseAllParams } from "@cogx/shared/types/WorkspaceTabsCloseAllParams";
import type { WorkspaceTabsReorderParams } from "@cogx/shared/types/WorkspaceTabsReorderParams";
import type { WorkspaceTabsResult } from "@cogx/shared/types/WorkspaceTabsResult";
import type { WorkspaceUpdateParams } from "@cogx/shared/types/WorkspaceUpdateParams";
import type { HostTransport } from "../transport";

/// 工作区文件子域 API：文件列表列目录、只读预览、文件内容搜索与交给 Rust 打开标签页。
export interface WorkspaceFilesApi {
  list(params: WorkspaceFileListParams): Promise<WorkspaceFileListResult>;
  read(params: WorkspaceFileReadParams): Promise<WorkspaceFilePreviewResult>;
  search(params: WorkspaceFileSearchParams): Promise<WorkspaceFileSearchResult>;
  open(params: WorkspaceFileOpenParams): Promise<WorkspaceTabsResult>;
}

/// 工作区标签页子域 API：列表、激活、关闭、排序与全部关闭，变化由 Rust 推送 `workspace-tabs`。
export interface WorkspaceTabsApi {
  list(params: WorkspaceIdParams): Promise<WorkspaceTabsResult>;
  activate(params: WorkspaceTabTargetParams): Promise<WorkspaceTabsResult>;
  close(params: WorkspaceTabTargetParams): Promise<WorkspaceTabsResult>;
  reorder(params: WorkspaceTabsReorderParams): Promise<WorkspaceTabsResult>;
  close_all(params: WorkspaceTabsCloseAllParams): Promise<WorkspaceTabsResult>;
}

/// 工作区域 API：方法名与 wire 的 workspace.* 一一对应。
export interface WorkspaceApi {
  list(params?: WorkspaceListParams): Promise<WorkspaceListResult>;
  detail(params: WorkspaceIdParams): Promise<WorkspaceResult>;
  check_path(params: WorkspacePathCheckParams): Promise<WorkspacePathCheckResult>;
  create(params: WorkspaceCreateParams): Promise<WorkspaceResult>;
  set(params: WorkspaceUpdateParams): Promise<WorkspaceResult>;
  delete(params: WorkspaceIdParams): Promise<OkResult>;
  open(params: WorkspaceIdParams): Promise<WorkspaceResult>;
  close(params: WorkspaceIdParams): Promise<WorkspaceResult>;
  move(params: WorkspacePathParams): Promise<WorkspaceResult>;
  relocate(params: WorkspacePathParams): Promise<WorkspaceResult>;
  reorder(params: WorkspaceReorderParams): Promise<WorkspaceListResult>;
  open_dir(params: WorkspaceIdParams): Promise<OkResult>;
  files: WorkspaceFilesApi;
  tabs: WorkspaceTabsApi;
}

// 创建工作区域客户端：每个方法直接转发同名 wire 方法。
export function createWorkspaceApi(transport: HostTransport): WorkspaceApi {
  return {
    list: (params?: WorkspaceListParams) =>
      transport.request<WorkspaceListResult>("workspace.list", params ?? {}),
    detail: (params: WorkspaceIdParams) =>
      transport.request<WorkspaceResult>("workspace.detail", params),
    check_path: (params: WorkspacePathCheckParams) =>
      transport.request<WorkspacePathCheckResult>("workspace.check_path", params),
    create: (params: WorkspaceCreateParams) =>
      transport.request<WorkspaceResult>("workspace.create", params),
    set: (params: WorkspaceUpdateParams) =>
      transport.request<WorkspaceResult>("workspace.set", params),
    delete: (params: WorkspaceIdParams) => transport.request<OkResult>("workspace.delete", params),
    open: (params: WorkspaceIdParams) =>
      transport.request<WorkspaceResult>("workspace.open", params),
    close: (params: WorkspaceIdParams) =>
      transport.request<WorkspaceResult>("workspace.close", params),
    move: (params: WorkspacePathParams) =>
      transport.request<WorkspaceResult>("workspace.move", params),
    relocate: (params: WorkspacePathParams) =>
      transport.request<WorkspaceResult>("workspace.relocate", params),
    reorder: (params: WorkspaceReorderParams) =>
      transport.request<WorkspaceListResult>("workspace.reorder", params),
    open_dir: (params: WorkspaceIdParams) =>
      transport.request<OkResult>("workspace.open_dir", params),
    files: {
      list: (params: WorkspaceFileListParams) =>
        transport.request<WorkspaceFileListResult>("workspace.files.list", params),
      read: (params: WorkspaceFileReadParams) =>
        transport.request<WorkspaceFilePreviewResult>("workspace.files.read", params),
      search: (params: WorkspaceFileSearchParams) =>
        transport.request<WorkspaceFileSearchResult>("workspace.files.search", params),
      open: (params: WorkspaceFileOpenParams) =>
        transport.request<WorkspaceTabsResult>("workspace.files.open", params),
    },
    tabs: {
      list: (params: WorkspaceIdParams) =>
        transport.request<WorkspaceTabsResult>("workspace.tabs.list", params),
      activate: (params: WorkspaceTabTargetParams) =>
        transport.request<WorkspaceTabsResult>("workspace.tabs.activate", params),
      close: (params: WorkspaceTabTargetParams) =>
        transport.request<WorkspaceTabsResult>("workspace.tabs.close", params),
      reorder: (params: WorkspaceTabsReorderParams) =>
        transport.request<WorkspaceTabsResult>("workspace.tabs.reorder", params),
      close_all: (params: WorkspaceTabsCloseAllParams) =>
        transport.request<WorkspaceTabsResult>("workspace.tabs.close_all", params),
    },
  };
}
