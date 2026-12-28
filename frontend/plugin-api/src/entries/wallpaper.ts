// 壁纸镜像鼠标同步入口：读取宿主注入配置，按角色启动事件源或壁纸光圈覆盖层并维护同步连接。

import { readWallpaperSyncConfig } from "@src/wallpaper/config";
import { startWallpaperOverlay } from "@src/wallpaper/overlay";
import { startPointerSource } from "@src/wallpaper/source";

const RECONNECT_DELAY_MS = 600;

// 建立同步连接：首条消息发送令牌与角色握手，断开后自动重连。
function connectSync(
  config: NonNullable<ReturnType<typeof readWallpaperSyncConfig>>,
  onMessage: ((message: string) => void) | null,
  onSendChange: (send: ((message: string) => void) | null) => void,
): void {
  let closed = false;
  let socket: WebSocket | null = null;
  window.addEventListener("pagehide", () => {
    closed = true;
    if (socket !== null) {
      socket.close();
    }
  });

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
      if (config.role === "wallpaper" && onMessage !== null) {
        onMessage(String(event.data));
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
    onSendChange((message: string) => {
      if (ws.readyState === WebSocket.OPEN) {
        ws.send(message);
      }
    });
  };

  connect();
}

// 入口：读取配置并按角色启动事件源与接收端。
function boot(): void {
  const config = readWallpaperSyncConfig();
  if (config === null) {
    return;
  }
  let send: ((message: string) => void) | null = null;
  let receive: ((message: string) => void) | null = null;
  if (config.role === "wallpaper") {
    receive = startWallpaperOverlay(config.scale);
  } else {
    startPointerSource((message) => {
      send?.(message);
    });
  }
  connectSync(config, receive, (next) => {
    send = next;
  });
}

boot();
