// Solo 窗口拖拽区：插件给元素标 `data-cogx-drag-region`，左键按下时经内部方法请宿主拖动窗口。

import { PLUGIN_METHOD_INTERNAL_START_DRAGGING } from "@cogx/shared/types/methods";
import type { JsonValue } from "@cogx/shared/types/serde_json/JsonValue";

/// 拖拽区属性名；插件通过该属性声明可拖拽区域。
export const DRAG_REGION_ATTR = "data-cogx-drag-region";

/// 交互控件选择器：位于拖拽区内的按钮、链接与输入控件不触发窗口拖动。
const INTERACTIVE_SELECTOR =
  "button, a[href], input, select, textarea, label, summary, [role='button'], [contenteditable='true']";

/// 最小传输接口，避免拖拽模块依赖具体 WS 实现。
export interface DragTransport {
  request(method: string, params: JsonValue): Promise<unknown>;
}

// 判断一次按下事件是否命中拖拽区且为鼠标左键。
export function isDragRegionTarget(button: number, target: unknown): boolean {
  if (button !== 0) {
    return false;
  }
  if (typeof target !== "object" || target === null) {
    return false;
  }
  const candidate = target as { closest?: (selector: string) => unknown };
  if (typeof candidate.closest !== "function") {
    return false;
  }
  if (candidate.closest(INTERACTIVE_SELECTOR) !== null) {
    return false;
  }
  return candidate.closest(`[${DRAG_REGION_ATTR}]`) !== null;
}

/// 安装全局拖拽区监听：捕获阶段处理，请求宿主对当前窗口执行系统拖动。
///
/// Dock iframe 下宿主收到请求会直接忽略；只有 Solo 独立窗口会真正开始拖动。
export function installDragRegion(transport: DragTransport): void {
  document.addEventListener(
    "mousedown",
    (event) => {
      if (!isDragRegionTarget(event.button, event.target)) {
        return;
      }
      event.preventDefault();
      void transport.request(PLUGIN_METHOD_INTERNAL_START_DRAGGING, {}).catch(() => {});
    },
    true,
  );
}
