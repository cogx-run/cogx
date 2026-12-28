// 场景预设域宿主 API：方法名、入参与返回值与 Rust 契约一一对应。

import type { OkResult } from "@cogx/shared/types/OkResult";
import type { PresetListParams } from "@cogx/shared/types/PresetListParams";
import type { PresetListResult } from "@cogx/shared/types/PresetListResult";
import type { PresetResult } from "@cogx/shared/types/PresetResult";
import type { PresetRunModeParams } from "@cogx/shared/types/PresetRunModeParams";
import type { PresetSetParams } from "@cogx/shared/types/PresetSetParams";
import type { PresetSlotParams } from "@cogx/shared/types/PresetSlotParams";
import type { PresetTargetParams } from "@cogx/shared/types/PresetTargetParams";
import type { RemovedResult } from "@cogx/shared/types/RemovedResult";
import type { HostTransport } from "../transport";

/// 场景预设域 API。
export interface PresetApi {
  list(params: PresetListParams): Promise<PresetListResult>;
  detail(params: PresetTargetParams): Promise<PresetResult>;
  set(params: PresetSetParams): Promise<PresetResult>;
  delete(params: PresetTargetParams): Promise<RemovedResult>;
  open(params: PresetTargetParams): Promise<PresetResult>;
  run_mode(params: PresetRunModeParams): Promise<OkResult>;
  close(params: PresetTargetParams): Promise<PresetResult>;
  reopen_slot(params: PresetSlotParams): Promise<OkResult>;
}

// 创建场景预设域客户端：每个方法直接转发同名 wire 方法。
export function createPresetApi(transport: HostTransport): PresetApi {
  return {
    list: (params: PresetListParams) => transport.request<PresetListResult>("preset.list", params),
    detail: (params: PresetTargetParams) =>
      transport.request<PresetResult>("preset.detail", params),
    set: (params: PresetSetParams) => transport.request<PresetResult>("preset.set", params),
    delete: (params: PresetTargetParams) =>
      transport.request<RemovedResult>("preset.delete", params),
    open: (params: PresetTargetParams) => transport.request<PresetResult>("preset.open", params),
    run_mode: (params: PresetRunModeParams) =>
      transport.request<OkResult>("preset.run_mode", params),
    close: (params: PresetTargetParams) => transport.request<PresetResult>("preset.close", params),
    reopen_slot: (params: PresetSlotParams) =>
      transport.request<OkResult>("preset.reopen_slot", params),
  };
}
