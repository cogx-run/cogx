// 注入管理器单元测试。

// 覆盖挂载、Shadow DOM、样式回退、替换失败与等待 body。
import { afterEach, describe, expect, test } from "bun:test";
import { createInjectionManager } from "@src/injection";
import {
  FakeDocument,
  FakeElement,
  FakeStyleSheet,
  type FakeUrlApi,
  bytesOf,
  createFakeUrlApi,
  injectPush,
  installFakeStyleSheet,
  pushPackage,
  restoreStyleSheet,
} from "@src/injection/test-support";

afterEach(() => {
  restoreStyleSheet();
});

describe("createInjectionManager", () => {
  // 覆盖：模板、样式、资源与脚本按顺序挂载，卸载倒序执行清理并回收资源
  test("挂载注入包并在卸载时清理", async () => {
    installFakeStyleSheet();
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
    installFakeStyleSheet();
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
});
