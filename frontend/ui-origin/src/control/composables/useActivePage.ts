// 控制中心页面通用接线：在所属域菜单激活时刷新，并通过全局事件中心订阅推送。

import { onBeforeUnmount, onMounted, watch } from "vue";
import { useControlStore } from "@src/control/context";
import type { HostEventHandler } from "@src/control/events";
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
  const unsubscribers: Array<() => void> = [];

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

  const listener: HostEventHandler = (event) => {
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
    for (const event of pushEvents) {
      unsubscribers.push(store.events.subscribe(event, listener));
    }
  });

  onBeforeUnmount(() => {
    for (const unsubscribe of unsubscribers) {
      unsubscribe();
    }
    unsubscribers.length = 0;
  });
}
