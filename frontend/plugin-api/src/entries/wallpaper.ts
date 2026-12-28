// 壁纸镜像鼠标同步注入脚本：普通插件页采集指针事件上报，壁纸镜像页渲染光圈并尽量合成交互事件。
// 仅通过低延迟文本 WebSocket 传输：m|x|y 移动、d|x|y|button 按下、u|x|y|button 松开、hide 隐藏光圈。

type SyncRole = "source" | "wallpaper";

interface SyncConfig {
  role: SyncRole;
  scale: number;
  token: string;
  syncUrl: string;
}

interface PointerPoint {
  x: number;
  y: number;
  button: number;
}

const RECONNECT_DELAY_MS = 600;
const CURSOR_IDLE_SIZE = 28;
const CURSOR_PRESSED_SIZE = 16;
const SYNC_WS_SUFFIX = "/__plugin_api/ws";
const SYNC_PATH = "/__plugin_api/wallpaper-sync";

// 从页面内 JSON script 标签读取对象。
function readJsonScript(id: string): Record<string, unknown> | null {
  const element = document.getElementById(id);
  if (element === null) {
    return null;
  }
  try {
    const parsed: unknown = JSON.parse(element.textContent ?? "");
    if (typeof parsed !== "object" || parsed === null || Array.isArray(parsed)) {
      return null;
    }
    return parsed as Record<string, unknown>;
  } catch {
    return null;
  }
}

// 由插件 WS 地址推导同步中继地址。
function resolveSyncUrl(wsUrl: string): string | null {
  if (wsUrl.endsWith(SYNC_WS_SUFFIX)) {
    return `${wsUrl.slice(0, wsUrl.length - SYNC_WS_SUFFIX.length)}${SYNC_PATH}`;
  }
  try {
    const url = new URL(wsUrl);
    url.pathname = SYNC_PATH;
    url.search = "";
    url.hash = "";
    return url.toString();
  } catch {
    return null;
  }
}

// 读取注入配置：壁纸页有独立配置脚本，普通插件页默认作为事件源。
function readConfig(): SyncConfig | null {
  const bootstrap = readJsonScript("cogx-bootstrap");
  if (bootstrap === null) {
    return null;
  }
  const token = bootstrap["token"];
  const wsUrl = bootstrap["ws_url"];
  if (typeof token !== "string" || token.length === 0 || typeof wsUrl !== "string") {
    return null;
  }
  const syncUrl = resolveSyncUrl(wsUrl);
  if (syncUrl === null) {
    return null;
  }
  const wallpaperConfig = readJsonScript("cogx-wallpaper-config");
  if (wallpaperConfig !== null && wallpaperConfig["role"] === "wallpaper") {
    const rawScale = wallpaperConfig["scale"];
    const scale = typeof rawScale === "number" && Number.isFinite(rawScale) ? rawScale : 100;
    return { role: "wallpaper", scale, token, syncUrl };
  }
  return { role: "source", scale: 100, token, syncUrl };
}

// 限制归一化坐标在 0..1 之间。
function clampUnit(value: number): number {
  if (!Number.isFinite(value)) {
    return 0;
  }
  if (value < 0) {
    return 0;
  }
  if (value > 1) {
    return 1;
  }
  return value;
}

// 以 4 位小数格式化归一化坐标。
function formatUnit(value: number): string {
  return clampUnit(value).toFixed(4);
}

// 把客户端坐标换算成页面内的 0..1 归一化坐标。
function normalizePoint(clientX: number, clientY: number): { x: number; y: number } {
  const width = window.innerWidth > 0 ? window.innerWidth : 1;
  const height = window.innerHeight > 0 ? window.innerHeight : 1;
  return { x: clampUnit(clientX / width), y: clampUnit(clientY / height) };
}

// 解析指针消息：返回类型与坐标；非法消息返回 null。
function parsePointerMessage(
  message: string,
): { kind: "move" | "down" | "up"; point: PointerPoint } | "hide" | null {
  if (message === "hide") {
    return "hide";
  }
  const parts = message.split("|");
  if (parts.length < 3) {
    return null;
  }
  const kind = parts[0];
  const x = Number.parseFloat(parts[1] ?? "");
  const y = Number.parseFloat(parts[2] ?? "");
  const button = Number.parseInt(parts[3] ?? "0", 10);
  if (!Number.isFinite(x) || !Number.isFinite(y)) {
    return null;
  }
  if (kind === "m") {
    return { kind: "move", point: { x: clampUnit(x), y: clampUnit(y), button: 0 } };
  }
  if (kind === "d") {
    return {
      kind: "down",
      point: { x: clampUnit(x), y: clampUnit(y), button: Number.isFinite(button) ? button : 0 },
    };
  }
  if (kind === "u") {
    return {
      kind: "up",
      point: { x: clampUnit(x), y: clampUnit(y), button: Number.isFinite(button) ? button : 0 },
    };
  }
  return null;
}

// 启动事件源：采集指针事件并低延迟上报到同步通道。
function startSource(send: (message: string) => void): void {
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

  const queueMove = (x: number, y: number): void => {
    pendingMove = { x, y };
    if (rafId === null) {
      rafId = window.requestAnimationFrame(flushMove);
    }
  };

  const onPointerMove = (event: PointerEvent): void => {
    const point = normalizePoint(event.clientX, event.clientY);
    queueMove(point.x, point.y);
  };
  const onPointerDown = (event: PointerEvent): void => {
    const point = normalizePoint(event.clientX, event.clientY);
    send(`d|${formatUnit(point.x)}|${formatUnit(point.y)}|${event.button}`);
  };
  const onPointerUp = (event: PointerEvent): void => {
    const point = normalizePoint(event.clientX, event.clientY);
    send(`u|${formatUnit(point.x)}|${formatUnit(point.y)}|${event.button}`);
  };

  window.addEventListener("pointermove", onPointerMove, { capture: true, passive: true });
  window.addEventListener("pointerdown", onPointerDown, { capture: true, passive: true });
  window.addEventListener("pointerup", onPointerUp, { capture: true, passive: true });
  window.addEventListener("pointercancel", onPointerUp, { capture: true, passive: true });
}

// 启动壁纸接收端：应用缩放、渲染光圈并尽量合成指针与点击事件。
function startWallpaper(config: SyncConfig): void {
  let overlay: HTMLDivElement | null = null;
  let lastHover: Element | null = null;
  let pressedTarget: Element | null = null;

  // 应用整体缩放：CSS zoom 触发响应式重排，不拉伸画面。
  const applyScale = (percent: number): void => {
    if (!Number.isFinite(percent) || percent <= 0) {
      return;
    }
    document.documentElement.style.zoom = String(percent / 100);
  };
  applyScale(config.scale);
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
    const width = window.innerWidth > 0 ? window.innerWidth : 1;
    const height = window.innerHeight > 0 ? window.innerHeight : 1;
    const px = nx * width;
    const py = ny * height;
    element.style.display = "block";
    element.style.transform = `translate3d(${px}px, ${py}px, 0) translate(-50%, -50%)`;
  };

  const hideOverlay = (): void => {
    if (overlay !== null) {
      overlay.style.display = "none";
    }
    setPressed(false);
    pressedTarget = null;
    if (lastHover !== null) {
      dispatchPointerOnly(lastHover, "pointerout", buildPointerInit(0, 0, 0, false));
      dispatchMouse(lastHover, "mouseout", buildInit(0, 0, 0, false, null));
      lastHover = null;
    }
  };

  const pointFromUnit = (nx: number, ny: number): { px: number; py: number } => {
    const width = window.innerWidth > 0 ? window.innerWidth : 1;
    const height = window.innerHeight > 0 ? window.innerHeight : 1;
    return { px: nx * width, py: ny * height };
  };

  const targetAt = (nx: number, ny: number): Element | null => {
    const { px, py } = pointFromUnit(nx, ny);
    const found = document.elementFromPoint(px, py);
    if (found !== null) {
      return found;
    }
    return document.body ?? document.documentElement;
  };

  const buildInit = (
    px: number,
    py: number,
    button: number,
    buttons: boolean,
    related: EventTarget | null,
  ): MouseEventInit => {
    return {
      bubbles: true,
      cancelable: true,
      composed: true,
      view: window,
      clientX: px,
      clientY: py,
      button,
      buttons: buttons ? 1 : 0,
      relatedTarget: related,
    };
  };

  const buildPointerInit = (
    px: number,
    py: number,
    button: number,
    pressed: boolean,
  ): PointerEventInit => {
    return {
      bubbles: true,
      cancelable: true,
      composed: true,
      view: window,
      clientX: px,
      clientY: py,
      button,
      buttons: pressed ? 1 : 0,
      pointerId: 1,
      pointerType: "mouse",
      isPrimary: true,
      width: 1,
      height: 1,
      pressure: pressed ? 0.5 : 0,
    };
  };

  const dispatchMouse = (target: Element, type: string, init: MouseEventInit): void => {
    try {
      target.dispatchEvent(new MouseEvent(type, init));
    } catch {
      // 忽略合成失败。
    }
  };

  const dispatchPointerOnly = (target: Element, type: string, init: PointerEventInit): void => {
    try {
      if (typeof PointerEvent === "function") {
        target.dispatchEvent(new PointerEvent(type, init));
        return;
      }
      target.dispatchEvent(new MouseEvent(type, init));
    } catch {
      // 忽略合成失败。
    }
  };

  const focusEditable = (target: Element): void => {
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
  };

  const updateHover = (target: Element | null, init: MouseEventInit): void => {
    if (target === lastHover) {
      return;
    }
    if (lastHover !== null) {
      dispatchPointerOnly(lastHover, "pointerout", init);
      dispatchMouse(lastHover, "mouseout", init);
    }
    lastHover = target;
    if (target !== null) {
      dispatchPointerOnly(target, "pointerover", init);
      dispatchMouse(target, "mouseover", init);
    }
  };

  const handleMove = (point: PointerPoint): void => {
    positionOverlay(point.x, point.y);
    const { px, py } = pointFromUnit(point.x, point.y);
    const init = buildInit(px, py, 0, false, null);
    const target = targetAt(point.x, point.y);
    updateHover(target, init);
    if (target !== null) {
      dispatchPointerOnly(target, "pointermove", buildPointerInit(px, py, 0, false));
      dispatchMouse(target, "mousemove", init);
    }
  };

  const handleDown = (point: PointerPoint): void => {
    setPressed(true);
    positionOverlay(point.x, point.y);
    const px = point.x * (window.innerWidth > 0 ? window.innerWidth : 1);
    const py = point.y * (window.innerHeight > 0 ? window.innerHeight : 1);
    const target = targetAt(point.x, point.y);
    pressedTarget = target;
    if (target === null) {
      return;
    }
    updateHover(target, buildInit(px, py, point.button, true, null));
    dispatchPointerOnly(target, "pointerdown", buildPointerInit(px, py, point.button, true));
    dispatchMouse(target, "mousedown", buildInit(px, py, point.button, true, null));
    focusEditable(target);
  };

  const handleUp = (point: PointerPoint): void => {
    setPressed(false);
    positionOverlay(point.x, point.y);
    const px = point.x * (window.innerWidth > 0 ? window.innerWidth : 1);
    const py = point.y * (window.innerHeight > 0 ? window.innerHeight : 1);
    const target = targetAt(point.x, point.y);
    const downTarget = pressedTarget;
    pressedTarget = null;
    const resolved = target ?? downTarget;
    if (resolved === null) {
      return;
    }
    dispatchPointerOnly(resolved, "pointerup", buildPointerInit(px, py, point.button, false));
    dispatchMouse(resolved, "mouseup", buildInit(px, py, point.button, false, null));
    dispatchMouse(resolved, "click", buildInit(px, py, point.button, false, null));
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

  // 暴露给外层连接循环使用。
  runtimeWindow["__cogxWallpaperReceive"] = receive;
}

// 统一入口：按角色建立同步连接并自动重连。
function boot(): void {
  const config = readConfig();
  if (config === null) {
    return;
  }
  let closed = false;
  let socket: WebSocket | null = null;
  window.addEventListener("pagehide", () => {
    closed = true;
    if (socket !== null) {
      socket.close();
    }
  });

  let receive: ((message: string) => void) | null = null;
  let sendDirect: ((message: string) => void) | null = null;
  if (config.role === "wallpaper") {
    startWallpaper(config);
    const runtimeWindow = window as unknown as Record<string, unknown>;
    const receiver = runtimeWindow["__cogxWallpaperReceive"];
    if (typeof receiver === "function") {
      receive = receiver as (message: string) => void;
    }
  } else {
    startSource((message) => {
      sendDirect?.(message);
    });
  }

  const connect = (): void => {
    if (closed) {
      return;
    }
    let ws: WebSocket;
    try {
      ws = new WebSocket(config.syncUrl);
    } catch {
      window.setTimeout(connect, RECONNECT_DELAY_MS);
      return;
    }
    socket = ws;
    ws.addEventListener("open", () => {
      ws.send(JSON.stringify({ token: config.token, role: config.role }));
    });
    ws.addEventListener("message", (event: MessageEvent) => {
      if (config.role !== "wallpaper") {
        return;
      }
      if (receive !== null) {
        receive(String(event.data));
      }
    });
    ws.addEventListener("close", () => {
      if (socket === ws) {
        socket = null;
      }
      if (!closed) {
        window.setTimeout(connect, RECONNECT_DELAY_MS);
      }
    });
    ws.addEventListener("error", () => {
      // close 事件会触发重连。
    });
    sendDirect = (message: string): void => {
      if (ws.readyState === WebSocket.OPEN) {
        ws.send(message);
      }
    };
  };

  connect();
}

boot();
