// 分屏预设域宿主 API：方法名、入参与返回值与 Rust 契约一一对应。

import type { OkResult } from "@cogx/shared/types/OkResult";
import type { PresetListResult } from "@cogx/shared/types/PresetListResult";
import type { PresetResult } from "@cogx/shared/types/PresetResult";
import type { PresetSetParams } from "@cogx/shared/types/PresetSetParams";
import type { PresetSlotParams } from "@cogx/shared/types/PresetSlotParams";
import type { PresetTargetParams } from "@cogx/shared/types/PresetTargetParams";
import type { RemovedResult } from "@cogx/shared/types/RemovedResult";
import type { WorkspaceIdParams } from "@cogx/shared/types/WorkspaceIdParams";
import type { PresetApi } from "../host-types";
import type { HostTransport } from "../transport";

// 创建分屏预设域客户端：每个方法直接转发同名 wire 方法。
export function createPresetApi(transport: HostTransport): PresetApi {
  return {
    list: (params: WorkspaceIdParams) => transport.request<PresetListResult>("preset.list", params),
    detail: (params: PresetTargetParams) =>
      transport.request<PresetResult>("preset.detail", params),
    set: (params: PresetSetParams) => transport.request<PresetResult>("preset.set", params),
    delete: (params: PresetTargetParams) =>
      transport.request<RemovedResult>("preset.delete", params),
    open: (params: PresetTargetParams) => transport.request<PresetResult>("preset.open", params),
    reopen_slot: (params: PresetSlotParams) =>
      transport.request<OkResult>("preset.reopen_slot", params),
  };
}
