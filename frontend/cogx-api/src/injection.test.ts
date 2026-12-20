// 注入管理器单元测试：覆盖暂存、挂载、替换、卸载、等待 body 与脚本清理顺序。

import { afterEach, describe, expect, test } from "bun:test";
import type { PushFrame } from "@shared/types/PushFrame";
import type { JsonValue } from "@shared/types/serde_json/JsonValue";
import { buildHostScriptWrapper, createInjectionManager } from "@src/injection";

interface FakeParentNode {
  children: FakeElement[];
}

class FakeShadowRoot implements FakeParentNode {
  children: FakeElement[] = [];
  adoptedStyleSheets: unknown[] = [];
  innerHTML = "";

  appendChild(child: FakeElement): FakeElement {
    if (child.parent !== null) {
      child.remove();
    }
    child.parent = this;
    this.children.push(child);
    return child;
  }
}

class FakeElement implements FakeParentNode {
  tagName: string;
  attributes = new Map<string, string>();
  children: FakeElement[] = [];
  parent: FakeParentNode | null = null;
  textContent = "";
  innerHTML = "";
  shadowRoot: FakeShadowRoot | null = null;
  owner: FakeDocument;

  constructor(tagName: string, owner: FakeDocument) {
    this.tagName = tagName;
    this.owner = owner;
  }

  setAttribute(name: string, value: string): void {
    this.attributes.set(name, value);
  }

  getAttribute(name: string): string | null {
    return this.attributes.get(name) ?? null;
  }

  hasAttribute(name: string): boolean {
    return this.attributes.has(name);
  }

  attachShadow(options: { mode: string }): FakeShadowRoot {
    if (this.shadowRoot !== null) {
      throw new Error("shadow root already attached");
    }
    if (options.mode !== "open" && options.mode !== "closed") {
      throw new Error("invalid shadow mode");
    }
    this.shadowRoot = new FakeShadowRoot();
    return this.shadowRoot;
  }

  appendChild(child: FakeElement): FakeElement {
    if (child.parent !== null) {
      child.remove();
    }
    child.parent = this;
    this.children.push(child);
    if (child.tagName === "script") {
      this.owner.recordScript(child.textContent);
    }
    return child;
  }

  remove(): void {
    if (this.parent === null) {
      return;
    }
    const index = this.parent.children.indexOf(this);
    if (index !== -1) {
      this.parent.children.splice(index, 1);
    }
    this.parent = null;
  }

  find(predicate: (element: FakeElement) => boolean): FakeElement | null {
    if (predicate(this)) {
      return this;
    }
    for (const child of this.children) {
      const found = child.find(predicate);
      if (found !== null) {
        return found;
      }
    }
    return null;
  }
}

class FakeDocument {
  body: FakeElement | null;
  readyState = "complete";
  adoptedStyleSheets: unknown[] | undefined = [];
  scripts: string[] = [];
  scriptExecutor: ((source: string) => void) | null = null;
  private listeners = new Map<string, Array<() => void>>();

  constructor(withBody: boolean) {
    this.body = withBody ? new FakeElement("body", this) : null;
  }

  createElement(tagName: string): FakeElement {
    return new FakeElement(tagName, this);
  }

  querySelector(selector: string): FakeElement | null {
    if (selector !== "[data-cogx-inject-root]") {
      return null;
    }
    if (this.body === null) {
      return null;
    }
    return this.body.find((element) => element.hasAttribute("data-cogx-inject-root"));
  }

  addEventListener(type: string, listener: () => void): void {
    const list = this.listeners.get(type) ?? [];
    list.push(listener);
    this.listeners.set(type, list);
  }

  removeEventListener(type: string, listener: () => void): void {
    const list = this.listeners.get(type);
    if (list === undefined) {
      return;
    }
    const index = list.indexOf(listener);
    if (index !== -1) {
      list.splice(index, 1);
    }
  }

  dispatch(type: string): void {
    const list = this.listeners.get(type) ?? [];
    this.listeners.set(type, []);
    for (const listener of list) {
      listener();
    }
  }

  recordScript(source: string): void {
    this.scripts.push(source);
    if (this.scriptExecutor !== null) {
      this.scriptExecutor(source);
    }
  }

  rootHost(id: string): FakeElement | null {
    const root = this.querySelector("[data-cogx-inject-root]");
    if (root === null) {
      return null;
    }
    return root.find((element) => element.getAttribute("data-cogx-inject") === id);
  }
}

interface FakeUrlApi {
  createObjectURL(blob: Blob): string;
  revokeObjectURL(url: string): void;
}

function createFakeUrlApi(): { urlApi: FakeUrlApi; created: string[]; revoked: string[] } {
  const created: string[] = [];
  const revoked: string[] = [];
  let counter = 0;
  const urlApi: FakeUrlApi = {
    createObjectURL: () => {
      counter += 1;
      const url = `blob:mock/${counter}`;
      created.push(url);
      return url;
    },
    revokeObjectURL: (url: string) => {
      revoked.push(url);
    },
  };
  return { urlApi, created, revoked };
}

// 构造 UTF-8 文件载荷，供推送帧使用。
function bytesOf(text: string): ArrayBuffer {
  return new TextEncoder().encode(text).buffer as ArrayBuffer;
}

// 构造注入推送帧与载荷。
function injectPush(
  data: Record<string, JsonValue>,
  payload: ArrayBuffer | null,
): {
  frame: PushFrame;
  payload: ArrayBuffer | null;
} {
  const frame = {
    event: "_cogx_inject",
    sender: null,
    data,
    binary: payload !== null,
  } as unknown as PushFrame;
  return { frame, payload };
}

// 推送 begin、文件列表与 commit。
function pushPackage(
  manager: { handlePush(frame: PushFrame, payload: ArrayBuffer | null): void },
  id: string,
  files: Array<{ data: Record<string, JsonValue>; payload: ArrayBuffer | null }>,
  shadow = false,
): void {
  const beginData: Record<string, JsonValue> = shadow
    ? { action: "begin", id, shadow: true }
    : { action: "begin", id };
  const begin = injectPush(beginData, null);
  manager.handlePush(begin.frame, begin.payload);
  for (const file of files) {
    const push = injectPush(file.data, file.payload);
    manager.handlePush(push.frame, push.payload);
  }
  const commit = injectPush({ action: "commit", id }, null);
  manager.handlePush(commit.frame, commit.payload);
}

class FakeStyleSheet {
  cssText = "";

  replaceSync(css: string): void {
    this.cssText = css;
  }
}

const originalStyleSheet = Object.getOwnPropertyDescriptor(globalThis, "CSSStyleSheet");

afterEach(() => {
  if (originalStyleSheet === undefined) {
    Reflect.deleteProperty(globalThis, "CSSStyleSheet");
  } else {
    Object.defineProperty(globalThis, "CSSStyleSheet", originalStyleSheet);
  }
});

// 注入管理器：挂载、替换、卸载与等待 body。
describe("createInjectionManager", () => {
  // 覆盖：模板、样式、资源与脚本按顺序挂载，卸载倒序执行清理并回收资源
  test("挂载注入包并在卸载时清理", async () => {
    Object.defineProperty(globalThis, "CSSStyleSheet", {
      value: FakeStyleSheet,
      configurable: true,
      writable: true,
    });
    const doc = new FakeDocument(true);
    const { urlApi, created, revoked } = createFakeUrlApi();
    const globalObject: Record<string, unknown> = { calls: [] as string[] };
    const evaluations: string[] = [];
    const manager = createInjectionManager({
      transport: {
        nativeEval: async (script: string) => {
          evaluations.push(script);
          new Function("globalThis", script)(globalObject);
        },
      },
      document: doc as unknown as Document,
      urlApi,
      globalObject,
    });

    pushPackage(manager, "navbar", [
      {
        data: {
          action: "file",
          id: "navbar",
          path: "img/a.png",
          media_type: "image/png",
          role: "asset",
          order: 0,
        },
        payload: bytesOf("IMG"),
      },
      {
        data: {
          action: "file",
          id: "navbar",
          path: "template.html",
          media_type: "text/html",
          role: "template",
          order: 1,
        },
        payload: bytesOf('<div class="box"><img src="cogx-asset://img/a.png"></div>'),
      },
      {
        data: {
          action: "file",
          id: "navbar",
          path: "navbar.css",
          media_type: "text/css",
          role: "style",
          order: 2,
        },
        payload: bytesOf('.box { background: url("cogx-asset://img/a.png"); }'),
      },
      {
        data: {
          action: "file",
          id: "navbar",
          path: "navbar.js",
          media_type: "text/javascript",
          role: "script",
          script_mode: "host",
          order: 3,
        },
        payload: bytesOf(
          "globalThis.calls.push(ctx.id + ':' + ctx.assets['img/a.png']); globalThis.calls.push(ctx.host.innerHTML); ctx.onCleanup(function () { globalThis.calls.push('cleanup-registered'); }); return function () { globalThis.calls.push('cleanup-returned'); };",
        ),
      },
    ]);
    await manager.flush();

    expect(created).toHaveLength(1);
    expect(evaluations).toHaveLength(1);
    expect(globalObject["calls"]).toEqual([
      "navbar:blob:mock/1",
      '<div class="box"><img src="blob:mock/1"></div>',
    ]);
    const host = doc.rootHost("navbar");
    expect(host).not.toBeNull();
    expect(host?.innerHTML).toBe('<div class="box"><img src="blob:mock/1"></div>');
    expect(doc.adoptedStyleSheets).toHaveLength(1);
    const sheet = doc.adoptedStyleSheets?.[0] as FakeStyleSheet;
    expect(sheet.cssText).toBe('.box { background: url("blob:mock/1"); }');
    // 临时 holder 不留在全局对象上
    expect(Object.keys(globalObject).filter((key) => key.includes("COGX_INJECT_CTX"))).toEqual([]);

    const unmount = injectPush({ action: "unmount", id: "navbar" }, null);
    manager.handlePush(unmount.frame, unmount.payload);
    await manager.flush();

    expect(globalObject["calls"]).toEqual([
      "navbar:blob:mock/1",
      '<div class="box"><img src="blob:mock/1"></div>',
      "cleanup-returned",
      "cleanup-registered",
    ]);
    expect(doc.rootHost("navbar")).toBeNull();
    expect(doc.adoptedStyleSheets).toHaveLength(0);
    expect(revoked).toEqual(["blob:mock/1"]);
  });

  // 覆盖：声明 shadow 的包挂到 open ShadowRoot，样式与模板不进入页面文档
  test("shadow 注入包挂到 open ShadowRoot 并隔离样式", async () => {
    Object.defineProperty(globalThis, "CSSStyleSheet", {
      value: FakeStyleSheet,
      configurable: true,
      writable: true,
    });
    const doc = new FakeDocument(true);
    const { urlApi, created, revoked } = createFakeUrlApi();
    const globalObject: Record<string, unknown> = { calls: [] as string[] };
    const manager = createInjectionManager({
      transport: {
        nativeEval: async (script: string) => {
          new Function("globalThis", script)(globalObject);
        },
      },
      document: doc as unknown as Document,
      urlApi,
      globalObject,
    });
    pushPackage(
      manager,
      "navbar",
      [
        {
          data: {
            action: "file",
            id: "navbar",
            path: "img/a.png",
            media_type: "image/png",
            role: "asset",
            order: 0,
          },
          payload: bytesOf("IMG"),
        },
        {
          data: {
            action: "file",
            id: "navbar",
            path: "template.html",
            media_type: "text/html",
            role: "template",
            order: 1,
          },
          payload: bytesOf('<div class="box"><img src="cogx-asset://img/a.png"></div>'),
        },
        {
          data: {
            action: "file",
            id: "navbar",
            path: "navbar.css",
            media_type: "text/css",
            role: "style",
            order: 2,
          },
          payload: bytesOf('.box { background: url("cogx-asset://img/a.png"); }'),
        },
        {
          data: {
            action: "file",
            id: "navbar",
            path: "navbar.js",
            media_type: "text/javascript",
            role: "script",
            script_mode: "host",
            order: 3,
          },
          payload: bytesOf(
            "globalThis.calls.push(ctx.root === ctx.host.shadowRoot ? 'root-ok' : 'root-bad'); globalThis.calls.push(ctx.root.innerHTML); ctx.onCleanup(function () { globalThis.calls.push('cleanup'); });",
          ),
        },
      ],
      true,
    );
    await manager.flush();

    expect(created).toHaveLength(1);
    const host = doc.rootHost("navbar");
    expect(host).not.toBeNull();
    // 模板与样式不进入宿主本身，也不影响文档级样式表
    expect(host?.innerHTML).toBe("");
    expect(doc.adoptedStyleSheets).toHaveLength(0);
    const shadowRoot = host?.shadowRoot;
    expect(shadowRoot).not.toBeNull();
    expect(shadowRoot?.adoptedStyleSheets).toHaveLength(1);
    const sheet = shadowRoot?.adoptedStyleSheets[0] as FakeStyleSheet;
    expect(sheet.cssText).toBe('.box { background: url("blob:mock/1"); }');
    expect(shadowRoot?.innerHTML).toBe('<div class="box"><img src="blob:mock/1"></div>');
    expect(globalObject["calls"]).toEqual([
      "root-ok",
      '<div class="box"><img src="blob:mock/1"></div>',
    ]);

    const unmount = injectPush({ action: "unmount", id: "navbar" }, null);
    manager.handlePush(unmount.frame, unmount.payload);
    await manager.flush();
    expect(globalObject["calls"]).toEqual([
      "root-ok",
      '<div class="box"><img src="blob:mock/1"></div>',
      "cleanup",
    ]);
    expect(shadowRoot?.adoptedStyleSheets).toHaveLength(0);
    expect(doc.rootHost("navbar")).toBeNull();
    expect(revoked).toEqual(["blob:mock/1"]);
  });

  // 覆盖：构造样式表不可用时退回 style 元素，页面脚本按 order 顺序执行
  test("样式表回退与 page 脚本顺序", async () => {
    Reflect.deleteProperty(globalThis, "CSSStyleSheet");
    const doc = new FakeDocument(true);
    doc.adoptedStyleSheets = undefined;
    const { urlApi } = createFakeUrlApi();
    const evaluations: string[] = [];
    const manager = createInjectionManager({
      transport: {
        nativeEval: async (script: string) => {
          evaluations.push(script);
        },
      },
      document: doc as unknown as Document,
      urlApi,
    });
    pushPackage(manager, "weblet-content", [
      {
        data: {
          action: "file",
          id: "weblet-content",
          path: "inline-script-2.js",
          media_type: "text/javascript",
          role: "script",
          script_mode: "page",
          order: 5,
        },
        payload: bytesOf("second();"),
      },
      {
        data: {
          action: "file",
          id: "weblet-content",
          path: "inline-script-1.js",
          media_type: "text/javascript",
          role: "script",
          script_mode: "page",
          order: 3,
        },
        payload: bytesOf("first();"),
      },
      {
        data: {
          action: "file",
          id: "weblet-content",
          path: "app.css",
          media_type: "text/css",
          role: "style",
          order: 2,
        },
        payload: bytesOf("body { color: red; }"),
      },
    ]);
    await manager.flush();
    expect(evaluations).toEqual(["first();", "second();"]);
    const host = doc.rootHost("weblet-content");
    expect(host).not.toBeNull();
    const styleElement = host?.children.find((child) => child.tagName === "style");
    expect(styleElement?.textContent).toBe("body { color: red; }");
  });

  // 覆盖：同 id 新包准备失败保留旧实例；新包成功时先清理旧实例再挂载
  test("同 id 替换与准备失败保留旧实例", async () => {
    const doc = new FakeDocument(true);
    const created: string[] = [];
    const revoked: string[] = [];
    let failCreate = false;
    const urlApi: FakeUrlApi = {
      createObjectURL: () => {
        if (failCreate) {
          throw new Error("blob failed");
        }
        const url = `blob:mock/${created.length + 1}`;
        created.push(url);
        return url;
      },
      revokeObjectURL: (url: string) => {
        revoked.push(url);
      },
    };
    const globalObject: Record<string, unknown> = { cleanups: [] as string[] };
    const manager = createInjectionManager({
      transport: {
        nativeEval: async (script: string) => {
          new Function("globalThis", script)(globalObject);
        },
      },
      document: doc as unknown as Document,
      urlApi,
      globalObject,
    });

    const templateOnly = (text: string) => [
      {
        data: {
          action: "file",
          id: "theme",
          path: "template.html",
          media_type: "text/html",
          role: "template",
          order: 1,
        },
        payload: bytesOf(text),
      },
    ];
    pushPackage(manager, "theme", templateOnly('<div id="old">old</div>'));
    await manager.flush();
    expect(doc.rootHost("theme")?.innerHTML).toBe('<div id="old">old</div>');

    // 准备失败：blob 创建报错，旧实例保留
    failCreate = true;
    pushPackage(manager, "theme", [
      {
        data: {
          action: "file",
          id: "theme",
          path: "img/a.png",
          media_type: "image/png",
          role: "asset",
          order: 0,
        },
        payload: bytesOf("IMG"),
      },
      ...templateOnly('<div id="new">new</div>'),
    ]);
    await manager.flush();
    expect(doc.rootHost("theme")?.innerHTML).toBe('<div id="old">old</div>');

    // 准备成功：旧实例替换为新包
    failCreate = false;
    pushPackage(manager, "theme", templateOnly('<div id="new">new</div>'));
    await manager.flush();
    expect(doc.rootHost("theme")?.innerHTML).toBe('<div id="new">new</div>');
    expect(doc.querySelector("[data-cogx-inject-root]")?.children).toHaveLength(1);
  });

  // 覆盖：body 尚未出现时等待 DOMContentLoaded 再挂载
  test("等待 DOMContentLoaded 后挂载", async () => {
    const doc = new FakeDocument(false);
    doc.readyState = "loading";
    const { urlApi } = createFakeUrlApi();
    const manager = createInjectionManager({
      transport: {},
      document: doc as unknown as Document,
      urlApi,
    });
    pushPackage(manager, "theme", [
      {
        data: {
          action: "file",
          id: "theme",
          path: "template.html",
          media_type: "text/html",
          role: "template",
          order: 1,
        },
        payload: bytesOf("<div>wait</div>"),
      },
    ]);
    await Promise.resolve();
    await Promise.resolve();
    expect(doc.rootHost("theme")).toBeNull();
    doc.body = new FakeElement("body", doc);
    doc.readyState = "interactive";
    doc.dispatch("DOMContentLoaded");
    await manager.flush();
    expect(doc.rootHost("theme")?.innerHTML).toBe("<div>wait</div>");
  });

  // 覆盖：一般插件无 nativeEval 时通过内联 script 执行包装后的宿主脚本
  test("无 nativeEval 时通过内联 script 执行宿主脚本", async () => {
    const doc = new FakeDocument(true);
    const globalObject: Record<string, unknown> = { calls: [] as string[] };
    doc.scriptExecutor = (source: string) => {
      new Function("globalThis", source)(globalObject);
    };
    const manager = createInjectionManager({
      transport: {},
      document: doc as unknown as Document,
      globalObject,
    });
    pushPackage(manager, "navbar", [
      {
        data: {
          action: "file",
          id: "navbar",
          path: "navbar.js",
          media_type: "text/javascript",
          role: "script",
          script_mode: "host",
          order: 1,
        },
        payload: bytesOf(
          "globalThis.calls.push('ran'); ctx.onCleanup(function () { globalThis.calls.push('cleanup'); });",
        ),
      },
    ]);
    await manager.flush();
    expect(globalObject["calls"]).toEqual(["ran"]);
    expect(doc.rootHost("navbar")).not.toBeNull();
    const unmount = injectPush({ action: "unmount", id: "navbar" }, null);
    manager.handlePush(unmount.frame, unmount.payload);
    await manager.flush();
    expect(globalObject["calls"]).toEqual(["ran", "cleanup"]);
  });

  // 覆盖：宿主脚本包装串包含临时 holder 引用与源码
  test("宿主脚本包装串引用 holder 与源码", () => {
    const wrapped = buildHostScriptWrapper("__holder__", "ctx.onCleanup(fn);");
    expect(wrapped).toContain('globalThis["__holder__"]');
    expect(wrapped).toContain("ctx.onCleanup(fn);");
    expect(wrapped).toContain("h.done(r,null)");
  });
});
