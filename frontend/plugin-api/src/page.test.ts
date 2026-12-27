// 页面装配单元测试：覆盖顶层判定对顶层窗口、宿主跨域 iframe 与同源子 iframe 的区分。

import { afterEach, beforeEach, describe, expect, test } from "bun:test";
import { detectIsTop } from "@src/page";

let savedWindow: PropertyDescriptor | undefined;

beforeEach(() => {
  savedWindow = Object.getOwnPropertyDescriptor(globalThis, "window");
});

afterEach(() => {
  if (savedWindow === undefined) {
    Reflect.deleteProperty(globalThis, "window");
    return;
  }
  Object.defineProperty(globalThis, "window", savedWindow);
});

function installFakeWindow(value: unknown): void {
  Object.defineProperty(globalThis, "window", {
    value,
    configurable: true,
    writable: true,
  });
}

// 顶层判定：Dock 插件在宿主跨域 iframe 中仍算顶层，只有同源父页面才算插件内部子页面。
describe("detectIsTop", () => {
  // 覆盖：顶层窗口与跨域父页面（宿主 iframe）都判定为顶层页面
  test("顶层窗口与跨域父页面判定为顶层", () => {
    const topWindow: Record<string, unknown> = { location: { origin: "http://plugin.localhost" } };
    topWindow["top"] = topWindow;
    topWindow["parent"] = topWindow;
    installFakeWindow(topWindow);
    expect(detectIsTop()).toBe(true);

    const crossOriginParent = {
      get location(): never {
        throw new Error("SecurityError");
      },
    };
    const dockFrame: Record<string, unknown> = {
      top: {},
      parent: crossOriginParent,
      location: { origin: "http://plugin.localhost" },
    };
    installFakeWindow(dockFrame);
    expect(detectIsTop()).toBe(true);
  });

  // 覆盖：同源父页面内的 iframe 判定为非顶层，不同源父页面判定为顶层
  test("同源父页面判定为非顶层", () => {
    const sameOriginFrame: Record<string, unknown> = {
      top: {},
      parent: { location: { origin: "http://plugin.localhost" } },
      location: { origin: "http://plugin.localhost" },
    };
    installFakeWindow(sameOriginFrame);
    expect(detectIsTop()).toBe(false);

    const otherOriginFrame: Record<string, unknown> = {
      top: {},
      parent: { location: { origin: "http://host.localhost" } },
      location: { origin: "http://plugin.localhost" },
    };
    installFakeWindow(otherOriginFrame);
    expect(detectIsTop()).toBe(true);
  });
});
