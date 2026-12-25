// 启动阶段文案单元测试：已知阶段查字典，未知阶段原样返回。

import { describe, expect, test } from "bun:test";
import { phaseText } from "@src/ui/phase";

describe("phaseText", () => {
  // 覆盖：已知阶段翻译为字典键，未知阶段原样返回。
  test("已知阶段与未知阶段", () => {
    const t = (key: string) => key;
    expect(phaseText("token_ready", t)).toBe("phase.token_ready");
    expect(phaseText("plugin_api_ready", t)).toBe("phase.plugin_api_ready");
    expect(phaseText("page_ready", t)).toBe("phase.page_ready");
    expect(phaseText("custom", t)).toBe("custom");
  });
});
