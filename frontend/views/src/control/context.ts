// 控制中心 Vue provide/inject：统一注入宿主客户端状态。

import { inject } from "vue";
import type { InjectionKey } from "vue";
import type { ControlStore } from "@src/control/store";

export const CONTROL_STORE_KEY: InjectionKey<ControlStore> = Symbol("cogx-control-store");

// 读取控制中心共享状态；组件必须在 ControlApp 内使用。
export function useControlStore(): ControlStore {
  const store = inject(CONTROL_STORE_KEY);
  if (store === undefined) {
    throw new Error("control store is not provided");
  }
  return store;
}
