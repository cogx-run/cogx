// 宿主 API 客户端装配：按生成事件推导出的路由树生成命名空间方法，并合并导入上传方法。

import type { HostEventMap } from "@cogx/shared/types/host_events";
import { createImportUploadApi } from "./import-upload";
import type { ImportUploadApi } from "./import-upload";
import { routes } from "./routes";
import type { ApiFromRoutes, RouteTree } from "./routes";
import type { HostTransport } from "./transport";

/// 宿主 API 根对象：路由树生成的全部命名空间方法加上导入上传方法。
export type HostApi = Omit<ApiFromRoutes<RouteTree>, "import"> & {
  import: ApiFromRoutes<RouteTree>["import"] & ImportUploadApi;
};

// 递归把路由树装配成函数对象；叶子方法统一转发到 transport.request。
function buildApiNode(
  node: Record<string, unknown>,
  transport: HostTransport,
): Record<string, unknown> {
  const result: Record<string, unknown> = {};
  for (const [key, value] of Object.entries(node)) {
    if (typeof value === "string") {
      const method = value as keyof HostEventMap;
      result[key] = (params?: object) =>
        (
          transport.request as (
            methodName: keyof HostEventMap,
            requestParams: object,
          ) => Promise<unknown>
        )(method, params ?? {});
      continue;
    }
    result[key] = buildApiNode(value as Record<string, unknown>, transport);
  }
  return result;
}

// 创建宿主 API 客户端：路由方法 + 导入上传（HTTP 端点）。
export function createHostApi(transport: HostTransport): HostApi {
  const base = buildApiNode(
    routes as unknown as Record<string, unknown>,
    transport,
  ) as ApiFromRoutes<RouteTree>;
  const importApi = {
    ...base.import,
    ...createImportUploadApi(transport),
  };
  return {
    ...base,
    import: importApi,
  };
}
