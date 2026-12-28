// 壁纸镜像接收端：应用整体缩放、渲染彩色鼠标光圈，并尽力在对应坐标合成指针与点击事件。

import { parsePointerMessage } from "./protocol";
import type { PointerPoint } from "./protocol";

const CURSOR_IDLE_SIZE = 28;
const CURSOR_PRESSED_SIZE = 16;

// 把 0..1 归一化坐标换算成页面 CSS 像素坐标。
function pointFromUnit(nx: number, ny: number): { px: number; py: number } {
  const width = window.innerWidth > 0 ? window.innerWidth : 1;
  const height = window.innerHeight > 0 ? window.innerHeight : 1;
  return { px: nx * width, py: ny * height };
}

// 构建鼠标事件初始化参数。
function mouseInit(px: number, py: number, button: number, pressed: boolean): MouseEventInit {
  return {
    bubbles: true,
    cancelable: true,
    composed: true,
    view: window,
    clientX: px,
    clientY: py,
    button,
    buttons: pressed ? 1 : 0,
  };
}

// 构建指针事件初始化参数。
function pointerInit(px: number, py: number, button: number, pressed: boolean): PointerEventInit {
  return {
    ...mouseInit(px, py, button, pressed),
    pointerId: 1,
    pointerType: "mouse",
    isPrimary: true,
    width: 1,
    height: 1,
    pressure: pressed ? 0.5 : 0,
  };
}

// 派发鼠标事件；页面限制合成事件时忽略失败。
function dispatchMouse(target: Element, type: string, init: MouseEventInit): void {
  try {
    target.dispatchEvent(new MouseEvent(type, init));
  } catch {
    // 忽略合成失败，保持同步连接存活。
  }
}

// 派发指针事件；环境不支持 PointerEvent 时退回鼠标事件。
function dispatchPointer(target: Element, type: string, init: PointerEventInit): void {
  try {
    if (typeof PointerEvent === "function") {
      target.dispatchEvent(new PointerEvent(type, init));
      return;
    }
    target.dispatchEvent(new MouseEvent(type, init));
  } catch {
    // 忽略合成失败。
  }
}

// 输入类控件在按下时尝试聚焦，便于键盘同步输入。
function focusEditable(target: Element): void {
  if (
    target instanceof HTMLInputElement ||
    target instanceof HTMLTextAreaElement ||
    target instanceof HTMLSelectElement
  ) {
    try {
      target.focus({ preventScroll: true });
    } catch {
      // 聚焦失败不影响其他交互。
    }
  }
}

// 启动壁纸覆盖层并返回消息接收函数；整体缩放比例通过 CSS zoom 生效。
export function startWallpaperOverlay(scalePercent: number): (message: string) => void {
  let overlay: HTMLDivElement | null = null;
  let lastHover: Element | null = null;
  let pressedTarget: Element | null = null;

  const applyScale = (percent: number): void => {
    if (!Number.isFinite(percent) || percent <= 0) {
      return;
    }
    document.documentElement.style.zoom = String(percent / 100);
  };
  applyScale(scalePercent);
  const runtimeWindow = window as unknown as Record<string, unknown>;
  runtimeWindow["__cogxWallpaperSetScale"] = (percent: unknown): void => {
    if (typeof percent === "number") {
      applyScale(percent);
    }
  };

  const ensureOverlay = (): HTMLDivElement | null => {
    if (overlay !== null) {
      return overlay;
    }
    if (document.body === null) {
      return null;
    }
    const element = document.createElement("div");
    element.setAttribute("data-cogx-wallpaper-cursor", "true");
    element.style.position = "fixed";
    element.style.left = "0px";
    element.style.top = "0px";
    element.style.width = `${CURSOR_IDLE_SIZE}px`;
    element.style.height = `${CURSOR_IDLE_SIZE}px`;
    element.style.borderRadius = "50%";
    element.style.boxSizing = "border-box";
    element.style.pointerEvents = "none";
    element.style.zIndex = "2147483647";
    element.style.background = "rgba(79, 140, 255, 0.32)";
    element.style.border = "2px solid rgba(79, 140, 255, 0.95)";
    element.style.boxShadow = "0 0 14px rgba(79, 140, 255, 0.7)";
    element.style.transition =
      "width 60ms ease, height 60ms ease, background-color 60ms ease, border-color 60ms ease";
    element.style.display = "none";
    document.body.appendChild(element);
    overlay = element;
    return element;
  };

  const setPressed = (pressed: boolean): void => {
    const element = ensureOverlay();
    if (element === null) {
      return;
    }
    const size = pressed ? CURSOR_PRESSED_SIZE : CURSOR_IDLE_SIZE;
    element.style.width = `${size}px`;
    element.style.height = `${size}px`;
    element.style.background = pressed ? "rgba(24, 74, 210, 0.78)" : "rgba(79, 140, 255, 0.32)";
    element.style.borderColor = pressed ? "rgba(12, 48, 170, 1)" : "rgba(79, 140, 255, 0.95)";
    element.style.boxShadow = pressed
      ? "0 0 18px rgba(20, 70, 200, 0.85)"
      : "0 0 14px rgba(79, 140, 255, 0.7)";
  };

  const positionOverlay = (nx: number, ny: number): void => {
    const element = ensureOverlay();
    if (element === null) {
      return;
    }
    const { px, py } = pointFromUnit(nx, ny);
    element.style.display = "block";
    element.style.transform = `translate3d(${px}px, ${py}px, 0) translate(-50%, -50%)`;
  };

  const targetAt = (nx: number, ny: number): Element | null => {
    const { px, py } = pointFromUnit(nx, ny);
    return document.elementFromPoint(px, py) ?? document.body ?? document.documentElement;
  };

  const hideOverlay = (): void => {
    if (overlay !== null) {
      overlay.style.display = "none";
    }
    setPressed(false);
    pressedTarget = null;
    if (lastHover !== null) {
      const init = mouseInit(0, 0, 0, false);
      dispatchPointer(lastHover, "pointerout", pointerInit(0, 0, 0, false));
      dispatchMouse(lastHover, "mouseout", init);
      lastHover = null;
    }
  };

  const updateHover = (target: Element | null, init: MouseEventInit): void => {
    if (target === lastHover) {
      return;
    }
    if (lastHover !== null) {
      const outInit = mouseInit(0, 0, 0, false);
      dispatchPointer(lastHover, "pointerout", pointerInit(0, 0, 0, false));
      dispatchMouse(lastHover, "mouseout", outInit);
    }
    lastHover = target;
    if (target !== null) {
      dispatchPointer(
        target,
        "pointerover",
        pointerInit(init.clientX ?? 0, init.clientY ?? 0, 0, false),
      );
      dispatchMouse(target, "mouseover", init);
    }
  };

  const handleMove = (point: PointerPoint): void => {
    positionOverlay(point.x, point.y);
    const { px, py } = pointFromUnit(point.x, point.y);
    const init = mouseInit(px, py, 0, false);
    const target = targetAt(point.x, point.y);
    updateHover(target, init);
    if (target !== null) {
      dispatchPointer(target, "pointermove", pointerInit(px, py, 0, false));
      dispatchMouse(target, "mousemove", init);
    }
  };

  const handleDown = (point: PointerPoint): void => {
    setPressed(true);
    positionOverlay(point.x, point.y);
    const { px, py } = pointFromUnit(point.x, point.y);
    const target = targetAt(point.x, point.y);
    pressedTarget = target;
    if (target === null) {
      return;
    }
    updateHover(target, mouseInit(px, py, point.button, true));
    dispatchPointer(target, "pointerdown", pointerInit(px, py, point.button, true));
    dispatchMouse(target, "mousedown", mouseInit(px, py, point.button, true));
    focusEditable(target);
  };

  const handleUp = (point: PointerPoint): void => {
    setPressed(false);
    positionOverlay(point.x, point.y);
    const { px, py } = pointFromUnit(point.x, point.y);
    const target = targetAt(point.x, point.y) ?? pressedTarget;
    pressedTarget = null;
    if (target === null) {
      return;
    }
    dispatchPointer(target, "pointerup", pointerInit(px, py, point.button, false));
    dispatchMouse(target, "mouseup", mouseInit(px, py, point.button, false));
    dispatchMouse(target, "click", mouseInit(px, py, point.button, false));
  };

  const receive = (message: string): void => {
    const parsed = parsePointerMessage(message);
    if (parsed === null) {
      return;
    }
    if (parsed === "hide") {
      hideOverlay();
      return;
    }
    if (parsed.kind === "move") {
      handleMove(parsed.point);
      return;
    }
    if (parsed.kind === "down") {
      handleDown(parsed.point);
      return;
    }
    handleUp(parsed.point);
  };
  return receive;
}
