// 注入管理器单元测试。

// 覆盖宿主脚本执行与包装串内容。
import { describe, expect, test } from "bun:test";
import { buildHostScriptWrapper, createInjectionManager } from "@src/injection";
import { FakeDocument, bytesOf, injectPush, pushPackage } from "@src/injection/test-support";

describe("createInjectionManager", () => {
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
