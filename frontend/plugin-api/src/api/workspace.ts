// 工作区用户文件 API：与 storage 同形的读写列删，访问范围由宿主授权表判定。

import type {
  FileApi,
  FileDeleteOptions,
  FileEntry,
  FileListOptions,
  FileReadBinaryOptions,
  FileReadTextOptions,
  FileWriteOptions,
} from "@src/api/files";
import { createFileApi } from "@src/api/files";
import type { PluginTransport } from "@src/transport/types";

// 工作区文件 API 与 storage 同形，差别在需要 workspace 授权且删除走回收站软删。
export type WorkspaceEntry = FileEntry;
export type WorkspaceReadTextOptions = FileReadTextOptions;
export type WorkspaceReadBinaryOptions = FileReadBinaryOptions;
export type WorkspaceWriteOptions = FileWriteOptions;
export type WorkspaceListOptions = FileListOptions;
export type WorkspaceDeleteOptions = FileDeleteOptions;
/// 工作区文件 API 类型别名。
export type WorkspaceApi = FileApi;

// 创建工作区文件 API：方法名走 `workspace.*` 命名空间，其余与 storage 一致。
export function createWorkspaceApi(transport: PluginTransport): WorkspaceApi {
  return createFileApi(transport, "workspace");
}
