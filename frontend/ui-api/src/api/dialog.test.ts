// 对话框与弹窗回调域单元测试：校验通知应答、确认应答、故障处理、授权提示与系统对话框。

import { describe, expect, test } from "bun:test";
import { createHostApi } from "@cogx/ui-api/host";
import { createFakeTransport } from "@cogx/ui-api/test-support";

describe("dialog 域", () => {
  // 覆盖：通知/确认/故障/授权提示回调、目录选择与原生提示的参数映射。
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
    await api.dialog.notifyAck("n-1", "click");
    await api.dialog.notifyAck("n-2", "dismiss");
    expect(await api.dialog.confirmRespond("n-3", true)).toBe(true);
    expect(await api.dialog.faultResolve("n-5", "restart")).toBe(true);
    await api.dialog.authDismiss();
    await api.dialog.permissionOpenCenter("w-00", "local.alpha");
    expect(await api.dialog.pickDirectory("选择目录")).toBe("/tmp/selected");
    expect(await api.dialog.pickDirectory()).toBe("/tmp/selected");
    expect(await api.dialog.pickFiles("选择文件", ["zip", "html"])).toEqual([
      "/tmp/a.zip",
      "/tmp/b.html",
    ]);
    expect(await api.dialog.pickFiles()).toEqual(["/tmp/a.zip", "/tmp/b.html"]);
    await api.dialog.nativeAlert("标题", "内容");
    await api.dialog.nativeAlert("标题", "内容", "warning");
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
