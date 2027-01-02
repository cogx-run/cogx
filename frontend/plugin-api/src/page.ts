// 插件页面公共装配：注入 window.cogx、内部 ready 握手、生命周期上报与 page_ready 日志。
// 一般插件（WS）与 Weblet（IPC）共用同一套装配流程，只在传输创建与额外注入上分叉。

import type { PluginBootstrap } from "@cogx/shared/types/PluginBootstrap";
import {
  PLUGIN_METHOD_INTERNAL_PAGE_READY,
  PLUGIN_METHOD_INTERNAL_READY,
} from "@cogx/shared/types/methods";
import { createCogxWindow } from "@src/app";
import type { CogxRuntimeEnvironment } from "@src/app";
import type { CogxWindowServices } from "@src/app";
import { installPageLifecycle, waitForPageReady } from "@src/lifecycle";
import type { PluginTransport } from "@src/transport/types";

/// 判断当前文档是否为插件顶层页面：顶层窗口或宿主页面（跨域父页面）里的插件 iframe 都算顶层；
/// 只有同源父页面内的子 iframe 才视为插件内部子页面。
export function detectIsTop(): boolean {
  if (window.top === window) {
    return true;
  }
  try {
    return window.parent.location.origin !== window.location.origin;
  } catch {
    // 跨域父页面无法读取 location：说明承载页面是宿主窗口，本页是插件顶层文档。
    return true;
  }
}

/// 启动插件页面运行时：装配只读 window.cogx、挂接生命周期并启动传输。
export function startCogxPage(
  transport: PluginTransport,
  bootstrap: PluginBootstrap,
  environment: Partial<CogxRuntimeEnvironment> = {},
): CogxWindowServices {
  let visible = document.visibilityState === "visible";
  const isTop = environment.isTop ?? detectIsTop();
  const services = createCogxWindow(transport, bootstrap, {
    isTop,
    getVisible: () => visible,
    reloadPage:
      environment.reloadPage ??
      (() => {
        window.location.reload();
      }),
    baseHref: environment.baseHref,
    localFetch: environment.localFetch,
    navbarThemeCss: environment.navbarThemeCss,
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
    transport.request(PLUGIN_METHOD_INTERNAL_PAGE_READY, { top: isTop }).catch(() => {
      // 页面加载阶段只记录，失败不阻断插件。
    });
  }

  // 连接建立后按序执行：ready 握手并启动状态同步、立即上报页面状态、重放本地订阅与定时器、补报 page_ready。
  transport.addOnOpen(() => {
    transport
      .request<{ state_sync_interval_ms?: unknown }>(
        PLUGIN_METHOD_INTERNAL_READY,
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
    services.events.replaySubscriptions();
    services.timers.replayTimers();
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
