// 页面生命周期与显隐监听：只用标准 Web 事件，不依赖宿主框架。

export interface PageLifecycleHandlers {
  onVisibilityChange(visible: boolean): void;
  onPageHide(): void;
}

// 在捕获阶段屏蔽浏览器默认右键菜单；插件自己的 contextmenu 监听仍能收到事件。
// 一般插件调用；Weblet 不调用，保留原生右键菜单。
export function installContextMenuGuard(): void {
  const handler = (event: Event): void => {
    event.preventDefault();
  };
  document.addEventListener("contextmenu", handler, true);
}

// 等待资源加载完毕并进入下一绘制帧；隐藏 iframe 的帧回调会暂停，切可见后自然恢复。
export function waitForPageReady(): Promise<void> {
  return new Promise<void>((resolve) => {
    const onPainted = () => {
      if (typeof requestAnimationFrame === "function") {
        requestAnimationFrame(() => resolve());
        return;
      }
      resolve();
    };
    if (document.readyState === "complete") {
      onPainted();
      return;
    }
    window.addEventListener("load", onPainted, { once: true });
  });
}

// 安装页面显隐、冻结/恢复与卸载监听；返回清理函数。
export function installPageLifecycle(handlers: PageLifecycleHandlers): () => void {
  let docVisible = document.visibilityState === "visible";
  let intersecting = true;
  let lastReported: boolean | null = null;

  const computeVisible = (): boolean => docVisible && intersecting;
  const notify = (): void => {
    const visible = computeVisible();
    if (visible === lastReported) {
      return;
    }
    lastReported = visible;
    handlers.onVisibilityChange(visible);
  };

  const onVisibilityChange = () => {
    docVisible = document.visibilityState === "visible";
    notify();
  };
  const onFreeze = () => {
    intersecting = false;
    notify();
  };
  const onResume = () => {
    intersecting = true;
    notify();
  };
  const onPageHide = () => {
    handlers.onPageHide();
  };

  document.addEventListener("visibilitychange", onVisibilityChange);
  window.addEventListener("pagehide", onPageHide);
  window.addEventListener("beforeunload", onPageHide);
  const docTarget: EventTarget = document;
  docTarget.addEventListener("freeze", onFreeze);
  docTarget.addEventListener("resume", onResume);

  let observer: IntersectionObserver | null = null;
  if (typeof IntersectionObserver === "function" && document.documentElement !== null) {
    observer = new IntersectionObserver((entries) => {
      for (const entry of entries) {
        intersecting = entry.isIntersecting;
      }
      notify();
    });
    observer.observe(document.documentElement);
  }

  // 初始状态同步一次，让宿主拿到当前可见性。
  notify();

  return () => {
    document.removeEventListener("visibilitychange", onVisibilityChange);
    window.removeEventListener("pagehide", onPageHide);
    window.removeEventListener("beforeunload", onPageHide);
    docTarget.removeEventListener("freeze", onFreeze);
    docTarget.removeEventListener("resume", onResume);
    observer?.disconnect();
  };
}
