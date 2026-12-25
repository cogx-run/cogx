// 工作区用户文件 API：与 storage 同形的读写列删，访问范围由宿主授权表判定。

import { createFileApi } from "@src/api/files";
import type { WorkspaceApi } from "@src/public-types";
import type { PluginTransport } from "@src/transport/types";

export type { WorkspaceApi };

// 创建工作区文件 API：方法名走 `workspace.*` 命名空间，删除走回收站软删。
export function createWorkspaceApi(transport: PluginTransport): WorkspaceApi {
  return createFileApi(transport, "workspace");
}
