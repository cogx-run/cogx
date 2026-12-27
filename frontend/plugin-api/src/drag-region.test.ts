// 拖拽区单元测试：覆盖命中判断（左键/属性匹配）与内部拖动请求发送。

import { describe, expect, test } from "bun:test";

import { DRAG_REGION_ATTR, installDragRegion, isDragRegionTarget } from "@src/drag-region";

// 构造带 closest 的假事件目标；interactive 表示命中按钮等交互控件。
function fakeTarget(matched: boolean, interactive = false): unknown {
  return {
    closest: (selector: string) => {
      if (selector === `[${DRAG_REGION_ATTR}]` && matched) {
        return {};
      }
      if (interactive && selector.includes("button")) {
        return {};
      }
      return null;
    },
  };
}

// 覆盖：仅左键命中带拖拽区属性的元素才算拖拽触发。
describe("isDragRegionTarget", () => {
  // 覆盖：属性匹配且左键按下时返回 true，其余情况返回 false。
  test("左键命中属性才返回 true", () => {
    expect(isDragRegionTarget(0, fakeTarget(true))).toBe(true);
    expect(isDragRegionTarget(0, fakeTarget(false))).toBe(false);
    expect(isDragRegionTarget(0, fakeTarget(true, true))).toBe(false);
    expect(isDragRegionTarget(2, fakeTarget(true))).toBe(false);
    expect(isDragRegionTarget(0, null)).toBe(false);
    expect(isDragRegionTarget(0, {})).toBe(false);
  });
});

// 覆盖：mousedown 命中拖拽区时阻止默认行为并发送 internal.start_dragging。
describe("installDragRegion", () => {
  // 覆盖：仅左键命中拖拽区时阻止默认行为并发送拖动请求。
  test("左键命中发送请求并 preventDefault，右键与非拖拽区不发送", () => {
    const listeners: Array<(event: MouseEvent) => void> = [];
    const originalDocument = globalThis.document;
    globalThis.document = {
      addEventListener: (
        type: string,
        listener: EventListenerOrEventListenerObject,
        capture?: boolean,
      ) => {
        if (type === "mousedown" && capture === true && typeof listener === "function") {
          listeners.push(listener as (event: MouseEvent) => void);
        }
      },
    } as unknown as Document;
    try {
      const calls: string[] = [];
      installDragRegion({
        async request(method: string): Promise<unknown> {
          calls.push(method);
          return { ok: true };
        },
      });
      expect(listeners.length).toBe(1);
      let prevented = false;
      const hitEvent = {
        button: 0,
        target: fakeTarget(true),
        preventDefault: () => {
          prevented = true;
        },
      } as unknown as MouseEvent;
      listeners[0]?.(hitEvent);
      expect(calls).toEqual(["internal.start_dragging"]);
      expect(prevented).toBe(true);

      listeners[0]?.({
        button: 2,
        target: fakeTarget(true),
        preventDefault: () => {},
      } as unknown as MouseEvent);
      listeners[0]?.({
        button: 0,
        target: fakeTarget(false),
        preventDefault: () => {},
      } as unknown as MouseEvent);
      expect(calls.length).toBe(1);
    } finally {
      globalThis.document = originalDocument;
    }
  });
});
