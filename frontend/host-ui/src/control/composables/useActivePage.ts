// 控制中心页面通用接线：在所属域菜单激活时刷新，并按需挂载推送监听。

import { onBeforeUnmount, onMounted, watch } from "vue";
import type { HostPushHandler } from "@cogx/host-api/host-types";
import { useControlStore } from "@src/control/context";
import type { DomainKey } from "@src/control/store";

/// 页面接线参数：所属域、菜单标识、刷新函数与触发刷新的推送事件。
export interface ActivePageOptions {
  domain: DomainKey;
  menu: string;
  refresh: () => Promise<void> | void;
  pushEvents?: string[];
  onPush?: () => void;
  onActivate?: () => void;
}

// 挂载激活刷新与推送监听；仅在当前页面激活时响应，离开时自动清理。
export function useActivePage(options: ActivePageOptions): void {
  const store = useControlStore();
  const { domain, activeMenu } = store;
  const pushEvents = options.pushEvents ?? [];

  function isActive(): boolean {
    return domain.value === options.domain && activeMenu.value === options.menu;
  }

  function activate(): void {
    if (!isActive()) {
      return;
    }
    if (options.onActivate !== undefined) {
      options.onActivate();
    }
    void options.refresh();
  }

  const listener: HostPushHandler = (event) => {
    if (!pushEvents.includes(event) || !isActive()) {
      return;
    }
    if (options.onPush !== undefined) {
      options.onPush();
      return;
    }
    void options.refresh();
  };

  watch([store.selectedWorkspaceId, domain, activeMenu], activate, { immediate: true });

  onMounted(() => {
    if (pushEvents.length > 0) {
      store.pushListeners.add(listener);
    }
  });

  onBeforeUnmount(() => {
    if (pushEvents.length > 0) {
      store.pushListeners.delete(listener);
    }
  });
}
