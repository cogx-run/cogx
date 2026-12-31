// 宿主 API 根对象单元测试：校验声明式路由生成的命名空间方法与入参转发。

import { describe, expect, test } from "bun:test";
import { createHostApi } from "./host";
import { createFakeTransport } from "./test-support";

describe("createHostApi", () => {
  // 覆盖：路由树方法被装配成命名空间函数，并按 wire 方法名与入参转发。
  test("装配命名空间方法并转发请求", async () => {
    const { transport, calls } = createFakeTransport(() => ({ ok: true }));
    const api = createHostApi(transport);

    await api.workspace.list();
    await api.plugin.run({ workspace_id: "w-00", plugin_id: "local.demo" });
    await api.instance.set_window({
      workspace_id: "w-00",
      plugin_id: "local.demo",
      titlebar: false,
    });
    await api.import.from_clipboard();
    await api.log.reveal();

    expect(calls).toEqual([
      { method: "workspace.list", params: {} },
      {
        method: "plugin.run",
        params: { workspace_id: "w-00", plugin_id: "local.demo" },
      },
      {
        method: "instance.set_window",
        params: { workspace_id: "w-00", plugin_id: "local.demo", titlebar: false },
      },
      { method: "import.from_clipboard", params: {} },
      { method: "log.reveal", params: {} },
    ]);
  });

  // 覆盖：导入域同时挂载 WS 方法与 HTTP 上传方法。
  test("导入域包含 WS 方法与上传方法", () => {
    const { transport } = createFakeTransport(() => ({}));
    const api = createHostApi(transport);
    expect(typeof api.import.prepare).toBe("function");
    expect(typeof api.import.commit).toBe("function");
    expect(typeof api.import.from_paths).toBe("function");
    expect(typeof api.import.from_clipboard).toBe("function");
    expect(typeof api.import.upload_file).toBe("function");
    expect(typeof api.import.upload_directory).toBe("function");
  });
});
