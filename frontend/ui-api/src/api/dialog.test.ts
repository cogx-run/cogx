// 对话框与弹窗回调域单元测试：校验通知应答、确认应答、故障处理、授权提示与系统对话框。

import { describe, expect, test } from "bun:test";
import { createHostApi } from "../host";
import { createFakeTransport } from "../test-support";

describe("dialog 域", () => {
  // 覆盖：对象参数与原始响应，缺省 title / extensions 时不补字段。
  test("对话框与回调方法参数与返回值", async () => {
    const { transport, calls } = createFakeTransport((method) => {
      if (method === "dialog.confirm_respond" || method === "dialog.fault_resolve") {
        return { resolved: true };
      }
      if (method === "dialog.pick_directory") {
        return { path: "/tmp/selected" };
      }
      if (method === "dialog.pick_files") {
        return { paths: ["/tmp/a.zip", "/tmp/b.html"] };
      }
      return { ok: true };
    });
    const api = createHostApi(transport);
    await api.dialog.notify_ack({ notification_id: "n-1", action: "click" });
    await api.dialog.notify_ack({ notification_id: "n-2", action: "dismiss" });
    expect(await api.dialog.confirm_respond({ request_id: "n-3", confirmed: true })).toEqual({
      resolved: true,
    });
    expect(await api.dialog.fault_resolve({ fault_id: "n-5", action: "restart" })).toEqual({
      resolved: true,
    });
    expect(await api.dialog.auth_dismiss()).toEqual({ ok: true });
    expect(
      await api.dialog.permission_open_center({ workspace_id: "w-00", plugin_id: "local.alpha" }),
    ).toEqual({ ok: true });
    expect(await api.dialog.pick_directory({ title: "选择目录" })).toEqual({
      path: "/tmp/selected",
    });
    expect(await api.dialog.pick_directory()).toEqual({ path: "/tmp/selected" });
    expect(await api.dialog.pick_files({ title: "选择文件", extensions: ["zip", "html"] })).toEqual(
      { paths: ["/tmp/a.zip", "/tmp/b.html"] },
    );
    expect(await api.dialog.pick_files()).toEqual({ paths: ["/tmp/a.zip", "/tmp/b.html"] });
    expect(await api.dialog.native_alert({ title: "标题", message: "内容" })).toEqual({ ok: true });
    expect(
      await api.dialog.native_alert({ title: "标题", message: "内容", level: "warning" }),
    ).toEqual({ ok: true });
    expect(calls).toEqual([
      { method: "dialog.notify_ack", params: { notification_id: "n-1", action: "click" } },
      { method: "dialog.notify_ack", params: { notification_id: "n-2", action: "dismiss" } },
      { method: "dialog.confirm_respond", params: { request_id: "n-3", confirmed: true } },
      { method: "dialog.fault_resolve", params: { fault_id: "n-5", action: "restart" } },
      { method: "dialog.auth_dismiss", params: {} },
      {
        method: "dialog.permission_open_center",
        params: { workspace_id: "w-00", plugin_id: "local.alpha" },
      },
      { method: "dialog.pick_directory", params: { title: "选择目录" } },
      { method: "dialog.pick_directory", params: {} },
      { method: "dialog.pick_files", params: { title: "选择文件", extensions: ["zip", "html"] } },
      { method: "dialog.pick_files", params: {} },
      { method: "dialog.native_alert", params: { title: "标题", message: "内容" } },
      {
        method: "dialog.native_alert",
        params: { title: "标题", message: "内容", level: "warning" },
      },
    ]);
  });
});
