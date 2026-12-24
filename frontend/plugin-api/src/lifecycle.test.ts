// 页面生命周期单元测试：用假 DOM 覆盖显隐合并、冻结恢复、清理与首帧等待。

import { afterEach, beforeEach, describe, expect, test } from "bun:test";
import { installContextMenuGuard, installPageLifecycle, waitForPageReady } from "@src/lifecycle";

interface FakeDocument extends EventTarget {
  visibilityState: DocumentVisibilityState;
  readyState: DocumentReadyState;
  documentElement: Element | null;
}

interface ObserverState {
  callback: IntersectionObserverCallback;
  observed: Element[];
  disconnected: boolean;
}

let savedDocument: PropertyDescriptor | undefined;
let savedWindow: PropertyDescriptor | undefined;
let savedObserver: PropertyDescriptor | undefined;
let savedAnimationFrame: PropertyDescriptor | undefined;

function restoreGlobal(name: string, descriptor: PropertyDescriptor | undefined): void {
  if (descriptor === undefined) {
    Reflect.deleteProperty(globalThis, name);
    return;
  }
  Object.defineProperty(globalThis, name, descriptor);
}

beforeEach(() => {
  savedDocument = Object.getOwnPropertyDescriptor(globalThis, "document");
  savedWindow = Object.getOwnPropertyDescriptor(globalThis, "window");
  savedObserver = Object.getOwnPropertyDescriptor(globalThis, "IntersectionObserver");
  savedAnimationFrame = Object.getOwnPropertyDescriptor(globalThis, "requestAnimationFrame");
});

afterEach(() => {
  restoreGlobal("document", savedDocument);
  restoreGlobal("window", savedWindow);
  restoreGlobal("IntersectionObserver", savedObserver);
  restoreGlobal("requestAnimationFrame", savedAnimationFrame);
});

function installFakeObserver(): ObserverState {
  const state: ObserverState = {
    callback: () => undefined,
    observed: [],
    disconnected: false,
  };
  class FakeIntersectionObserver {
    constructor(callback: IntersectionObserverCallback) {
      state.callback = callback;
    }
    observe(target: Element): void {
      state.observed.push(target);
    }
    disconnect(): void {
      state.disconnected = true;
    }
  }
  Object.defineProperty(globalThis, "IntersectionObserver", {
    value: FakeIntersectionObserver,
    configurable: true,
    writable: true,
  });
  return state;
}

function createPageEnv(options: {
  readyState?: DocumentReadyState;
  visibilityState?: DocumentVisibilityState;
  observer?: boolean;
}): { doc: FakeDocument; win: EventTarget; observer: ObserverState | null } {
  const doc = new EventTarget() as unknown as FakeDocument;
  doc.readyState = options.readyState ?? "complete";
  doc.visibilityState = options.visibilityState ?? "visible";
  doc.documentElement = null;
  const win = new EventTarget();
  let observer: ObserverState | null = null;
  if (options.observer) {
    doc.documentElement = {} as Element;
    observer = installFakeObserver();
  } else {
    Reflect.deleteProperty(globalThis, "IntersectionObserver");
  }
  Object.defineProperty(globalThis, "document", {
    value: doc,
    configurable: true,
    writable: true,
  });
  Object.defineProperty(globalThis, "window", {
    value: win,
    configurable: true,
    writable: true,
  });
  return { doc, win, observer };
}

// 生命周期监听：可见性只在变化时通知，卸载与卸载事件一并清理。
describe("installPageLifecycle", () => {
  // 覆盖：上报初始可见性并只在变化时通知
  test("上报初始可见性并只在变化时通知", () => {
    const { doc, win } = createPageEnv({ visibilityState: "hidden" });
    const visibility: boolean[] = [];
    let pageHideCount = 0;
    const dispose = installPageLifecycle({
      onVisibilityChange: (visible) => {
        visibility.push(visible);
      },
      onPageHide: () => {
        pageHideCount += 1;
      },
    });
    expect(visibility).toEqual([false]);

    doc.visibilityState = "visible";
    doc.dispatchEvent(new Event("visibilitychange"));
    expect(visibility).toEqual([false, true]);
    doc.dispatchEvent(new Event("visibilitychange"));
    expect(visibility).toEqual([false, true]);

    win.dispatchEvent(new Event("pagehide"));
    win.dispatchEvent(new Event("beforeunload"));
    expect(pageHideCount).toBe(2);

    dispose();
    doc.visibilityState = "hidden";
    doc.dispatchEvent(new Event("visibilitychange"));
    win.dispatchEvent(new Event("pagehide"));
    expect(visibility).toEqual([false, true]);
    expect(pageHideCount).toBe(2);
  });

  // 覆盖：冻结、恢复与交叉观察器合并到可见性状态
  test("冻结、恢复与交叉观察器合并到可见性状态", () => {
    const { doc, observer } = createPageEnv({ observer: true });
    expect(observer).not.toBeNull();
    if (observer === null) {
      return;
    }
    const visibility: boolean[] = [];
    const dispose = installPageLifecycle({
      onVisibilityChange: (visible) => {
        visibility.push(visible);
      },
      onPageHide: () => undefined,
    });
    expect(visibility).toEqual([true]);
    expect(observer.observed.length).toBe(1);

    doc.dispatchEvent(new Event("freeze"));
    expect(visibility).toEqual([true, false]);
    doc.dispatchEvent(new Event("resume"));
    expect(visibility).toEqual([true, false, true]);

    // 文档隐藏期间恢复可见性事件不改变结果
    doc.visibilityState = "hidden";
    doc.dispatchEvent(new Event("visibilitychange"));
    expect(visibility).toEqual([true, false, true, false]);
    doc.dispatchEvent(new Event("resume"));
    expect(visibility).toEqual([true, false, true, false]);

    // 观察器报告离开视口后，即使文档可见也保持不可见
    observer.callback(
      [{ isIntersecting: false }] as IntersectionObserverEntry[],
      {} as IntersectionObserver,
    );
    expect(visibility).toEqual([true, false, true, false]);
    doc.visibilityState = "visible";
    doc.dispatchEvent(new Event("visibilitychange"));
    expect(visibility).toEqual([true, false, true, false]);
    observer.callback(
      [{ isIntersecting: true }] as IntersectionObserverEntry[],
      {} as IntersectionObserver,
    );
    expect(visibility).toEqual([true, false, true, false, true]);

    dispose();
    expect(observer.disconnected).toBe(true);
  });
});

// 原生交互屏蔽：右键菜单默认行为被拦截，但不阻止事件继续传播。
describe("installContextMenuGuard", () => {
  // 覆盖：contextmenu 在捕获阶段被 preventDefault，插件监听仍能触发。
  test("屏蔽默认右键菜单但事件继续传播", () => {
    const { doc } = createPageEnv({});
    let customListenerCalled = false;
    doc.addEventListener("contextmenu", () => {
      customListenerCalled = true;
    });
    installContextMenuGuard();
    const event = new Event("contextmenu", { cancelable: true });
    doc.dispatchEvent(event);
    expect(event.defaultPrevented).toBe(true);
    expect(customListenerCalled).toBe(true);
  });
});

// 页面就绪等待：等 load 事件与下一绘制帧，缺少 rAF 时直接返回。
describe("waitForPageReady", () => {
  // 覆盖：页面已加载时等下一绘制帧后返回
  test("页面已加载时等下一绘制帧后返回", async () => {
    createPageEnv({ readyState: "complete" });
    let frames = 0;
    Object.defineProperty(globalThis, "requestAnimationFrame", {
      value: (callback: FrameRequestCallback): number => {
        frames += 1;
        callback(0);
        return frames;
      },
      configurable: true,
      writable: true,
    });
    await waitForPageReady();
    expect(frames).toBe(1);
  });

  // 覆盖：页面未加载完时等待 load 事件，缺少 rAF 也能返回
  test("页面未加载完时等待 load 事件，缺少 rAF 也能返回", async () => {
    const { win } = createPageEnv({ readyState: "loading" });
    Reflect.deleteProperty(globalThis, "requestAnimationFrame");
    let resolved = false;
    const pending = waitForPageReady().then(() => {
      resolved = true;
    });
    await Promise.resolve();
    expect(resolved).toBe(false);
    win.dispatchEvent(new Event("load"));
    await pending;
    expect(resolved).toBe(true);
  });
});
