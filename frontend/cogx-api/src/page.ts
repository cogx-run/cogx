// 插件页面公共装配：注入 window.cogx、内部 ready 握手、生命周期上报与 page_ready 日志。
// 一般插件（WS）与 Weblet（IPC）共用同一套装配流程，只在传输创建与额外注入上分叉。

import type { PluginBootstrap } from "@shared/types/PluginBootstrap";
import { createCogxWindow } from "@src/app";
import type { CogxRuntimeEnvironment } from "@src/app";
import type { CogxWindowServices } from "@src/app";
import { installPageLifecycle, waitForPageReady } from "@src/lifecycle";
import type { PluginTransport } from "@src/transport/types";

/// 启动插件页面运行时：装配只读 window.cogx、挂接生命周期并启动传输。
export function startCogxPage(
  transport: PluginTransport,
  bootstrap: PluginBootstrap,
  environment: Partial<CogxRuntimeEnvironment> = {},
): CogxWindowServices {
  let visible = document.visibilityState === "visible";
  const isTop = environment.isTop ?? window.top === window;
  const services = createCogxWindow(transport, bootstrap, {
    isTop,
    getVisible: () => visible,
    getFocused: environment.getFocused ?? (() => document.hasFocus()),
    getReadyState: environment.getReadyState ?? (() => document.readyState),
    reloadPage:
      environment.reloadPage ??
      (() => {
        window.location.reload();
      }),
    baseHref: environment.baseHref,
    localFetch: environment.localFetch,
  });
  Object.defineProperty(window, "cogx", {
    value: services.cogx,
    writable: false,
    configurable: false,
    enumerable: true,
  });

  let pageReady = false;
  let pageReadyReported = false;
  let stateSyncTimer: ReturnType<typeof setInterval> | null = null;

  // 停止周期状态同步定时器；页面隐藏或销毁时调用。
  function stopStateSync(): void {
    if (stateSyncTimer !== null) {
      clearInterval(stateSyncTimer);
      stateSyncTimer = null;
    }
  }

  // 按宿主下发的间隔周期同步页面状态；只有顶层可见页面参与超时判定。
  function startStateSync(intervalMs: number): void {
    stopStateSync();
    if (!isTop || !Number.isFinite(intervalMs) || intervalMs <= 0) {
      return;
    }
    stateSyncTimer = setInterval(() => {
      if (visible) {
        services.internal.reportPageState();
      }
    }, intervalMs);
  }

  function flushPageReady(): void {
    if (!pageReady || pageReadyReported) {
      return;
    }
    pageReadyReported = true;
    transport.request("internal.page_ready", {}).catch(() => {
      // 页面加载阶段只记录，失败不阻断插件。
    });
  }

  // 连接建立后：先完成内部 ready 握手并按响应启动状态同步，再重放本地订阅与定时器。
  transport.addOnOpen(() => {
    transport
      .request<{ state_sync_interval_ms?: unknown }>(
        "internal.ready",
        services.internal.readyParams(),
      )
      .then((result) => {
        const interval = result["state_sync_interval_ms"];
        if (typeof interval === "number") {
          startStateSync(interval);
        }
      })
      .catch((error: unknown) => {
        console.error("[cogx] ready handshake failed", error);
      });
    services.internal.reportPageState();
  });
  transport.addOnOpen(() => {
    services.events.replaySubscriptions();
    services.timers.replayTimers();
  });
  transport.addOnOpen(() => {
    flushPageReady();
  });
  installPageLifecycle({
    onVisibilityChange: (nextVisible: boolean) => {
      visible = nextVisible;
      services.internal.reportPageState();
    },
    onPageHide: () => {
      stopStateSync();
      services.internal.reportPageState();
      transport.dispose();
    },
  });
  waitForPageReady().then(() => {
    pageReady = true;
    flushPageReady();
  });
  transport.start();
  return services;
}
