// 挂载源域宿主 API：登记、重扫与移除本地挂载源。

import type { MountSourceView } from "@cogx/shared/types/MountSourceView";
import type { HostTransport } from "@cogx/host-api/transport";
import type { SourceApi } from "@cogx/host-api/host-types";
import type {
  MountSourceListResult,
  MountSourceRemoveResult,
  MountSourceResult,
} from "@cogx/host-api/host-wire";

// 创建挂载源域客户端：source.mount.* 子命名空间。
export function createSourceApi(transport: HostTransport): SourceApi {
  return {
    mount: {
      async list(): Promise<MountSourceView[]> {
        const result = await transport.request<MountSourceListResult>("source.mount.list", {});
        return result.sources;
      },

      async register(path: string): Promise<MountSourceView> {
        const result = await transport.request<MountSourceResult>("source.mount.register", {
          path,
        });
        return result.source;
      },

      async rescan(sourceId: string): Promise<MountSourceView> {
        const result = await transport.request<MountSourceResult>("source.mount.rescan", {
          source_id: sourceId,
        });
        return result.source;
      },

      async remove(sourceId: string): Promise<boolean> {
        const result = await transport.request<MountSourceRemoveResult>("source.mount.remove", {
          source_id: sourceId,
        });
        return result.removed;
      },
    },
  };
}
