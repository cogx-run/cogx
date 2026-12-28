// 新窗口拦截单元测试：覆盖 target="_blank"、window.open、Weblet 应用外跳转名单与非法协议。

import { describe, expect, test } from "bun:test";
import {
  hostMatchesOpenExternal,
  installNewWindowGuard,
  resolveOpenableUrl,
  urlMatchesOpenExternal,
} from "@src/new-window";
import type { NewWindowGuardOptions } from "@src/new-window";

interface CapturedListener {
  type: string;
  listener: EventListener;
  capture: boolean;
}

interface FakeDocument extends Document {
  listeners: CapturedListener[];
}

// 构造最小假文档，捕获 addEventListener 注册的监听器。
function createFakeDocument(baseURI: string): FakeDocument {
  const listeners: CapturedListener[] = [];
  const doc = {
    baseURI,
    listeners,
    addEventListener(type: string, listener: EventListener, capture?: boolean) {
      listeners.push({ type, listener, capture: capture === true });
    },
    removeEventListener(type: string, listener: EventListener) {
      const index = listeners.findIndex((item) => item.type === type && item.listener === listener);
      if (index >= 0) {
        listeners.splice(index, 1);
      }
    },
  };
  return doc as unknown as FakeDocument;
}

// 构造最小假窗口，具备可覆写的 open 与 location。
function createFakeWindow(): Window {
  const win = {
    open: () => null,
    location: { href: "https://page.example/base" },
  };
  return win as unknown as Window;
}

// 触发捕获的点击监听并返回 preventDefault 调用次数。
function dispatchClick(
  doc: FakeDocument,
  target: unknown,
  options: { defaultPrevented?: boolean; button?: number } = {},
): { prevented: number } {
  let prevented = options.defaultPrevented === true ? 1 : 0;
  const event = {
    type: "click",
    target,
    defaultPrevented: options.defaultPrevented === true,
    button: options.button ?? 0,
    preventDefault() {
      prevented += 1;
    },
  };
  const listener = doc.listeners.find((item) => item.type === "click");
  listener?.listener(event as unknown as Event);
  return { prevented };
}

// 构造带 target 与 href 的假链接节点。
function createAnchor(href: string, target: string): unknown {
  return {
    closest(selector: string) {
      return selector === "a[href]" ? this : null;
    },
    href,
    target,
  };
}

// 构造默认拦截选项，记录 openUrl 调用。
function createGuard(extra: Partial<NewWindowGuardOptions> = {}): {
  doc: FakeDocument;
  win: Window;
  opened: string[];
  navigated: string[];
  dispose: () => void;
} {
  const doc = createFakeDocument("https://page.example/base");
  const win = createFakeWindow();
  const opened: string[] = [];
  const navigated: string[] = [];
  const dispose = installNewWindowGuard({
    document: doc,
    window: win,
    openUrl: async (url) => {
      opened.push(url);
      return { ok: true };
    },
    navigate: (url) => {
      navigated.push(url);
    },
    ...extra,
  });
  return { doc, win, opened, navigated, dispose };
}

describe("new-window", () => {
  // 覆盖：target="_blank" 链接被拦截并转交 openUrl；普通链接不处理。
  test("拦截 target=_blank 链接并交给 openUrl", () => {
    const guard = createGuard();
    const blocked = dispatchClick(guard.doc, createAnchor("https://external.example/a", "_BLANK"));
    expect(blocked.prevented).toBe(1);
    expect(guard.opened).toEqual(["https://external.example/a"]);

    const passed = dispatchClick(guard.doc, createAnchor("https://external.example/a", "_self"));
    expect(passed.prevented).toBe(0);
    expect(guard.opened).toHaveLength(1);
  });

  // 覆盖：非法协议的 _blank 链接仍被阻止弹出，但不会调用 openUrl。
  test("非法协议链接被阻止但不打开", () => {
    const guard = createGuard();
    const blocked = dispatchClick(guard.doc, createAnchor("javascript:alert(1)", "_blank"));
    expect(blocked.prevented).toBe(1);
    expect(guard.opened).toHaveLength(0);
  });

  // 覆盖：window.open 被覆盖为返回 null，并把相对地址解析为绝对地址交给 openUrl。
  test("拦截 window.open 并解析相对地址", () => {
    const guard = createGuard();
    const result = guard.win.open("/docs?x=1");
    expect(result).toBeNull();
    expect(guard.opened).toEqual(["https://page.example/docs?x=1"]);

    const empty = guard.win.open();
    expect(empty).toBeNull();
    expect(guard.opened).toHaveLength(1);

    guard.win.open("javascript:alert(1)");
    expect(guard.opened).toHaveLength(1);
  });

  // 覆盖：命中 openExternal 名单时交系统浏览器，未命中时留在当前窗口跳转。
  test("命中应用外跳转名单时交系统浏览器，其余留在当前窗口", () => {
    const patterns = ["accounts.example.com", "*.auth.example.com"];
    const guard = createGuard({
      openExternal: (url) => urlMatchesOpenExternal(url, patterns),
    });
    dispatchClick(guard.doc, createAnchor("https://accounts.example.com/login", "_blank"));
    expect(guard.opened).toEqual(["https://accounts.example.com/login"]);
    expect(guard.navigated).toHaveLength(0);

    guard.win.open("https://cdn.auth.example.com/callback");
    expect(guard.opened).toEqual([
      "https://accounts.example.com/login",
      "https://cdn.auth.example.com/callback",
    ]);

    guard.win.open("https://example.com/dashboard");
    expect(guard.navigated).toEqual(["https://example.com/dashboard"]);
    expect(guard.opened).toHaveLength(2);
  });

  // 覆盖：卸载后恢复 window.open 并移除点击监听。
  test("dispose 恢复窗口 open 与监听", () => {
    const original = createFakeDocument("https://page.example/");
    void original;
    const guard = createGuard();
    const overridden = guard.win.open;
    guard.dispose();
    expect(guard.win.open).not.toBe(overridden);
    expect(guard.doc.listeners).toHaveLength(0);
  });

  // 覆盖：地址解析与应用外跳转名单匹配规则边界。
  test("resolveOpenableUrl 与 hostMatchesOpenExternal 边界", () => {
    expect(resolveOpenableUrl("", "https://a.example/")).toBeNull();
    expect(resolveOpenableUrl("javascript:1", "https://a.example/")).toBeNull();
    expect(resolveOpenableUrl("http://example.com", "https://a.example/")).toBe(
      "http://example.com/",
    );
    const patterns = ["GitHub.com", "*.githubassets.com", "*", "a*b.com", ""];
    expect(hostMatchesOpenExternal("github.com", patterns)).toBe(true);
    expect(hostMatchesOpenExternal("GITHUB.COM", patterns)).toBe(true);
    expect(hostMatchesOpenExternal("assets.githubassets.com", patterns)).toBe(true);
    expect(hostMatchesOpenExternal("githubassets.com", patterns)).toBe(false);
    expect(hostMatchesOpenExternal("evilgithub.com", patterns)).toBe(false);
    expect(hostMatchesOpenExternal("", patterns)).toBe(false);
    expect(urlMatchesOpenExternal("not a url", patterns)).toBe(false);
  });
});
