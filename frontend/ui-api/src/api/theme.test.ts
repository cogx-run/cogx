// 主题域单元测试：校验主题列表、详情、切换、时间表、克隆与删除的参数和原始响应。

import { describe, expect, test } from "bun:test";
import type { ThemeView } from "@cogx/shared/types/ThemeView";
import { createHostApi } from "../host";
import { createFakeTransport } from "../test-support";

// 构造主题资源测试数据。
function buildPreview() {
  return {
    background: "#ffffff",
    foreground: "#0a0a0a",
    card: "#ffffff",
    primary: "#3959a6",
    primary_foreground: "#fafafa",
    secondary: "#e5ebf8",
    accent: "#dfe8fa",
    muted: "#ecf0f9",
    sidebar: "#f2f6fe",
    border: "#d9dee9",
    chart: ["#6b85bd", "#646cb8", "#2264ab", "#52468b", "#0c476a"],
  };
}

function buildTheme(): ThemeView {
  return {
    theme_id: "built-in.origin-red-light",
    source: "built-in",
    title: "素笺白",
    version: "1.0.0",
    author: "CogX",
    description: "默认主题",
    keywords: [],
    ui: ["*"],
    preview: buildPreview(),
  };
}

describe("theme 域", () => {
  // 覆盖：列表、详情、切换、时间表、克隆与删除的对象参数与原始响应。
  test("主题方法参数与返回值", async () => {
    const theme = buildTheme();
    const basePreview = buildPreview();
    const listResult = {
      themes: [theme],
      base_preview: basePreview,
      page: 1,
      page_size: 30,
      total: 1,
      has_more: false,
    };
    const schedule = { enabled: false, rules: [] };
    const { transport, calls } = createFakeTransport((method) => {
      if (method === "theme.list") {
        return listResult;
      }
      if (method === "theme.detail") {
        return { theme, readme: null };
      }
      if (method === "theme.schedule.set") {
        return { schedule };
      }
      if (method === "theme.clone") {
        return { theme };
      }
      return { ok: true };
    });
    const api = createHostApi(transport);
    expect(await api.theme.list()).toEqual(listResult);
    expect(await api.theme.list({ workspace_id: "w-00" })).toEqual(listResult);
    expect(await api.theme.detail({ theme_id: theme.theme_id })).toEqual({ theme, readme: null });
    expect(await api.theme.detail({ workspace_id: "w-00", theme_id: theme.theme_id })).toEqual({
      theme,
      readme: null,
    });
    expect(await api.theme.set({ theme: theme.theme_id })).toEqual({ ok: true });
    expect(await api.theme.set({ workspace_id: "w-00", theme: "" })).toEqual({ ok: true });
    expect(await api.theme.schedule.set({ schedule })).toEqual({ schedule });
    expect(await api.theme.schedule.set({ workspace_id: "w-00", schedule })).toEqual({ schedule });
    expect(await api.theme.clone({ workspace_id: "w-00", theme_id: theme.theme_id })).toEqual({
      theme,
    });
    expect(await api.theme.delete({ theme_id: theme.theme_id })).toEqual({ ok: true });
    expect(await api.theme.delete({ workspace_id: "w-00", theme_id: theme.theme_id })).toEqual({
      ok: true,
    });
    expect(await api.theme.context.set({ domain: "workspace", workspace_id: "w-00" })).toEqual({
      ok: true,
    });
    expect(calls).toEqual([
      { method: "theme.list", params: {} },
      { method: "theme.list", params: { workspace_id: "w-00" } },
      { method: "theme.detail", params: { theme_id: theme.theme_id } },
      { method: "theme.detail", params: { workspace_id: "w-00", theme_id: theme.theme_id } },
      { method: "theme.set", params: { theme: theme.theme_id } },
      { method: "theme.set", params: { workspace_id: "w-00", theme: "" } },
      { method: "theme.schedule.set", params: { schedule } },
      { method: "theme.schedule.set", params: { workspace_id: "w-00", schedule } },
      { method: "theme.clone", params: { workspace_id: "w-00", theme_id: theme.theme_id } },
      { method: "theme.delete", params: { theme_id: theme.theme_id } },
      { method: "theme.delete", params: { workspace_id: "w-00", theme_id: theme.theme_id } },
      { method: "theme.context.set", params: { domain: "workspace", workspace_id: "w-00" } },
    ]);
  });
});
