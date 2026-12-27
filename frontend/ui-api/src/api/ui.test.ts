// 宿主界面域单元测试：校验 UI 包管理、语言读写与开发者工具开关。

import { describe, expect, test } from "bun:test";
import type { UiView } from "@cogx/shared/types/UiView";
import { createHostApi } from "../host";
import { createFakeTransport } from "../test-support";

// 构造 UI 资源测试数据。
function buildUi(): UiView {
  return {
    ui_id: "built-in.origin",
    source: "built-in",
    title: "Origin",
    version: "1.0.0",
    author: "CogX",
    description: "默认界面",
    keywords: [],
  };
}

describe("ui 域", () => {
  // 覆盖：UI 列表、详情、切换、语言读取/保存与开发者工具。
  test("界面方法参数与返回值", async () => {
    const ui = buildUi();
    const { transport, calls } = createFakeTransport((method) => {
      if (method === "ui.list") {
        return { uis: [ui], page: 1, page_size: 30, total: 1, has_more: false };
      }
      if (method === "ui.detail") {
        return { ui, readme: null };
      }
      if (method === "ui.language.get") {
        return { language: "zh-cn" };
      }
      if (method === "ui.language.set") {
        return { language: "en" };
      }
      return { ok: true };
    });
    const api = createHostApi(transport);
    expect(await api.ui.list()).toEqual({
      uis: [ui],
      page: 1,
      page_size: 30,
      total: 1,
      has_more: false,
    });
    expect(await api.ui.detail({ ui_id: ui.ui_id })).toEqual({ ui, readme: null });
    expect(await api.ui.set({ ui_id: ui.ui_id })).toEqual({ ok: true });
    expect(await api.ui.language.get()).toEqual({ language: "zh-cn" });
    expect(await api.ui.language.set({ language: "en" })).toEqual({ language: "en" });
    expect(await api.ui.devtools.open({ window_label: "control" })).toEqual({ ok: true });
    expect(await api.ui.devtools.open()).toEqual({ ok: true });
    expect(calls).toEqual([
      { method: "ui.list", params: {} },
      { method: "ui.detail", params: { ui_id: ui.ui_id } },
      { method: "ui.set", params: { ui_id: ui.ui_id } },
      { method: "ui.language.get", params: {} },
      { method: "ui.language.set", params: { language: "en" } },
      { method: "ui.devtools.open", params: { window_label: "control" } },
      { method: "ui.devtools.open", params: {} },
    ]);
  });
});
