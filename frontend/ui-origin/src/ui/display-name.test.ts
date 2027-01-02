// 展示名辅助单元测试：插件短名、来源拆分与展示名计算的兜底规则。

import { describe, expect, test } from "bun:test";
import {
  fullPluginId,
  pluginDisplayName,
  pluginShortName,
  pluginSource,
  pluginSourceDisplayName,
  sourceDisplayName,
} from "@src/ui/display-name";

describe("display-name", () => {
  // 覆盖：插件标识按第一个点拆出来源与插件名，非法格式原样返回。
  test("splits plugin id into source and short name", () => {
    expect(pluginShortName("local.my-tool")).toBe("my-tool");
    expect(pluginSource("local.my-tool")).toBe("local");
    expect(pluginShortName("plain")).toBe("plain");
    expect(pluginSource("plain")).toBe("plain");
    expect(pluginShortName(".broken")).toBe(".broken");
  });

  // 覆盖：保留来源走字典、哈希来源显示类型名、未知来源原样兜底。
  test("maps reserved and hashed sources to readable names", () => {
    expect(sourceDisplayName("built-in")).toBe("内置");
    expect(sourceDisplayName("local")).toBe("本地私有");
    expect(sourceDisplayName("mount-0123456789abcdef0123456789abcdef")).toBe("挂载源");
    expect(sourceDisplayName("github-0123456789abcdef0123456789abcdef")).toBe("Github 源");
    expect(sourceDisplayName("net-0123456789abcdef0123456789abcdef")).toBe("网络源");
    expect(sourceDisplayName("custom")).toBe("custom");
  });

  // 覆盖：插件展示名优先 title，空标题回退插件短名；完整标识不做截断。
  test("prefers title and falls back to short name", () => {
    expect(pluginDisplayName({ plugin_id: "local.demo", title: " 极简番茄钟 " })).toBe(
      "极简番茄钟",
    );
    expect(pluginDisplayName({ plugin_id: "local.demo", title: "   " })).toBe("demo");
    expect(pluginDisplayName({ plugin_id: "local.demo" })).toBe("demo");
    expect(pluginSourceDisplayName({ plugin_id: "mount-0123456789abcdef0123456789abcdef.x" })).toBe(
      "挂载源",
    );
    expect(fullPluginId({ plugin_id: "local.demo" })).toBe("local.demo");
  });
});
