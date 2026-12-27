// 工作区主窗标签相关的推送解析：只保留 Rust 推送载荷的读取逻辑。

import type { JsonValue } from "@cogx/shared/types/serde_json/JsonValue";

// 从 preset-focus 推送读取目标预设 ID；工作区不匹配或字段缺失返回 null。
export function pushPresetFocusId(data: JsonValue, workspaceId: string): string | null {
  if (typeof data !== "object" || data === null || Array.isArray(data)) {
    return null;
  }
  if (data["workspace_id"] !== workspaceId) {
    return null;
  }
  const presetId = data["preset_id"];
  if (typeof presetId !== "string" || presetId.length === 0) {
    return null;
  }
  return presetId;
}
