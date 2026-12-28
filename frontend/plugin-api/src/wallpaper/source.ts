// 壁纸同步事件源：监听页面指针事件，移动按动画帧合并后低延迟上报，按下与松开立即上报。

import { clampUnit, formatUnit } from "./protocol";

// 把客户端坐标换算成页面内的 0..1 归一化坐标。
function normalizePoint(clientX: number, clientY: number): { x: number; y: number } {
  const width = window.innerWidth > 0 ? window.innerWidth : 1;
  const height = window.innerHeight > 0 ? window.innerHeight : 1;
  return { x: clampUnit(clientX / width), y: clampUnit(clientY / height) };
}

// 启动事件源：采集指针事件并通过 send 回调上报；页面销毁时无需额外清理。
export function startPointerSource(send: (message: string) => void): void {
  let pendingMove: { x: number; y: number } | null = null;
  let rafId: number | null = null;

  const flushMove = (): void => {
    rafId = null;
    if (pendingMove === null) {
      return;
    }
    const point = pendingMove;
    pendingMove = null;
    send(`m|${formatUnit(point.x)}|${formatUnit(point.y)}`);
  };

  const onPointerMove = (event: PointerEvent): void => {
    const point = normalizePoint(event.clientX, event.clientY);
    pendingMove = point;
    if (rafId === null) {
      rafId = window.requestAnimationFrame(flushMove);
    }
  };

  const sendAction = (prefix: "d" | "u", event: PointerEvent): void => {
    const point = normalizePoint(event.clientX, event.clientY);
    send(`${prefix}|${formatUnit(point.x)}|${formatUnit(point.y)}|${event.button}`);
  };

  window.addEventListener("pointermove", onPointerMove, { capture: true, passive: true });
  window.addEventListener("pointerdown", (event) => sendAction("d", event), {
    capture: true,
    passive: true,
  });
  window.addEventListener("pointerup", (event) => sendAction("u", event), {
    capture: true,
    passive: true,
  });
  window.addEventListener("pointercancel", (event) => sendAction("u", event), {
    capture: true,
    passive: true,
  });
}
