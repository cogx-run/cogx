// 壁纸同步文本协议：归一化坐标与指针消息编解码（m|x|y 移动、d|x|y|button 按下、u|x|y|button 松开、hide 隐藏）。

/// 指针事件数据：归一化坐标与鼠标按键编号。
export interface PointerPoint {
  x: number;
  y: number;
  button: number;
}

/// 解析后的同步消息。
export type ParsedPointerMessage = { kind: "move" | "down" | "up"; point: PointerPoint } | "hide";

// 限制归一化坐标在 0..1 之间。
export function clampUnit(value: number): number {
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
export function formatUnit(value: number): string {
  return clampUnit(value).toFixed(4);
}

// 解析一条同步消息；非法格式返回 null。
export function parsePointerMessage(message: string): ParsedPointerMessage | null {
  if (message === "hide") {
    return "hide";
  }
  const parts = message.split("|");
  if (parts.length < 3) {
    return null;
  }
  const kind = parts[0];
  if (kind !== "m" && kind !== "d" && kind !== "u") {
    return null;
  }
  const x = Number.parseFloat(parts[1] ?? "");
  const y = Number.parseFloat(parts[2] ?? "");
  if (!Number.isFinite(x) || !Number.isFinite(y)) {
    return null;
  }
  const parsedButton = Number.parseInt(parts[3] ?? "0", 10);
  const button = Number.isFinite(parsedButton) ? Math.max(0, parsedButton) : 0;
  const point: PointerPoint = { x: clampUnit(x), y: clampUnit(y), button };
  if (kind === "m") {
    return { kind: "move", point: { ...point, button: 0 } };
  }
  return { kind: kind === "d" ? "down" : "up", point };
}
