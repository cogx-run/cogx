// 壁纸同步协议单元测试：覆盖归一化裁剪、消息编解码与非法消息拒绝。

import { describe, expect, test } from "bun:test";
import { clampUnit } from "./protocol";
import { formatUnit } from "./protocol";
import { parsePointerMessage } from "./protocol";

describe("wallpaper protocol", () => {
  // 覆盖：坐标裁剪到 0..1，透明处理非法数值与 4 位小数格式化。
  test("clamps and formats normalized coordinates", () => {
    expect(clampUnit(-1)).toBe(0);
    expect(clampUnit(2)).toBe(1);
    expect(clampUnit(Number.NaN)).toBe(0);
    expect(clampUnit(0.5)).toBe(0.5);
    expect(formatUnit(0.123456)).toBe("0.1235");
  });

  // 覆盖：移动、按下、松开与隐藏消息解析正确，非法前缀或缺失坐标返回 null。
  test("parses pointer messages", () => {
    expect(parsePointerMessage("hide")).toBe("hide");
    expect(parsePointerMessage("m|0.5|0.25")).toEqual({
      kind: "move",
      point: { x: 0.5, y: 0.25, button: 0 },
    });
    expect(parsePointerMessage("d|0.2|0.3|2")).toEqual({
      kind: "down",
      point: { x: 0.2, y: 0.3, button: 2 },
    });
    expect(parsePointerMessage("u|0.9|1.5|0")).toEqual({
      kind: "up",
      point: { x: 0.9, y: 1, button: 0 },
    });
    expect(parsePointerMessage("x|0.5|0.5")).toBeNull();
    expect(parsePointerMessage("m|0.5")).toBeNull();
    expect(parsePointerMessage("d|bad|0.5")).toBeNull();
  });
});
