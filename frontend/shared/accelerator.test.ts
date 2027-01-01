// 组合键辅助单元测试：解析、归一化、事件匹配与显示格式。

import { describe, expect, test } from "bun:test";
import {
  acceleratorFromEvent,
  acceleratorMatchesEvent,
  formatAccelerator,
  normalizeAccelerator,
  parseAccelerator,
} from "./accelerator";

// 构造最小键盘事件对象，供匹配测试使用。
function keyEvent(code: string, init: Partial<KeyboardEvent> = {}): KeyboardEvent {
  return {
    code,
    isComposing: false,
    metaKey: false,
    ctrlKey: false,
    altKey: false,
    shiftKey: false,
    key: "",
    ...init,
  } as KeyboardEvent;
}

describe("accelerator", () => {
  // 覆盖：别名与修饰键顺序归一化，非法文本返回 null。
  test("normalizes modifiers and keys", () => {
    expect(normalizeAccelerator("shift+mod+b")).toBe("Mod+Shift+B");
    expect(normalizeAccelerator("ctrl+alt+space")).toBe("Ctrl+Alt+Space");
    expect(normalizeAccelerator("Mod+NotAKey")).toBeNull();
    expect(normalizeAccelerator("Ctrl+Ctrl+A")).toBeNull();
    // 别名表与 Rust 归一化保持一致
    expect(normalizeAccelerator("return")).toBe("Enter");
    expect(normalizeAccelerator("spacebar")).toBe("Space");
    expect(normalizeAccelerator("del")).toBe("Delete");
    expect(normalizeAccelerator("ins")).toBe("Insert");
    expect(normalizeAccelerator("pgup")).toBe("PageUp");
    expect(normalizeAccelerator("pgdn")).toBe("PageDown");
    expect(normalizeAccelerator("dot")).toBe("Period");
  });

  // 覆盖：macOS 上 Mod 匹配 Cmd、Ctrl 匹配 Control；其它平台 Mod 匹配 Ctrl。
  test("matches events per platform", () => {
    expect(
      acceleratorMatchesEvent(
        "Mod+Shift+E",
        keyEvent("KeyE", { metaKey: true, shiftKey: true }),
        true,
      ),
    ).toBe(true);
    expect(
      acceleratorMatchesEvent(
        "Mod+Shift+E",
        keyEvent("KeyE", { ctrlKey: true, shiftKey: true }),
        true,
      ),
    ).toBe(false);
    expect(
      acceleratorMatchesEvent(
        "Mod+Shift+E",
        keyEvent("KeyE", { ctrlKey: true, shiftKey: true }),
        false,
      ),
    ).toBe(true);
    expect(acceleratorMatchesEvent("Ctrl+Tab", keyEvent("Tab", { ctrlKey: true }), true)).toBe(
      true,
    );
    expect(acceleratorMatchesEvent("Ctrl+Tab", keyEvent("Tab", { metaKey: true }), true)).toBe(
      false,
    );
  });

  // 覆盖：由事件生成规范组合键，纯修饰键返回 null，显示格式随平台变化。
  test("builds accelerator from event and formats for display", () => {
    expect(acceleratorFromEvent(keyEvent("KeyK", { metaKey: true }), true)).toBe("Mod+K");
    expect(acceleratorFromEvent(keyEvent("KeyK", { ctrlKey: true, altKey: true }), true)).toBe(
      "Ctrl+Alt+K",
    );
    expect(acceleratorFromEvent(keyEvent("KeyK", { ctrlKey: true }), false)).toBe("Mod+K");
    expect(acceleratorFromEvent(keyEvent("ControlLeft", { ctrlKey: true }), false)).toBeNull();
    expect(formatAccelerator("Mod+B", true)).toBe("Cmd+B");
    expect(formatAccelerator("Mod+B", false)).toBe("Ctrl+B");
    expect(parseAccelerator("Ctrl+Alt+T")).toEqual({
      mod: false,
      ctrl: true,
      alt: true,
      shift: false,
      key: "T",
    });
  });
});
