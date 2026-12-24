// 导入进度推送处理：把宿主推送的 import-progress 应用到对应待导入条目。

import type { JsonValue } from "@cogx/shared/types/serde_json/JsonValue";
import type { UploadItem } from "@src/control/import-panel/types";

/// 按 staging_id 匹配条目并更新阶段与百分比；不匹配任何条目时静默忽略。
export function applyImportProgress(items: UploadItem[], data: JsonValue): void {
  if (typeof data !== "object" || data === null || Array.isArray(data)) {
    return;
  }
  const stagingId = data["staging_id"];
  const phase = data["phase"];
  const current = data["current"];
  const total = data["total"];
  if (typeof stagingId !== "string") {
    return;
  }
  let percent: number | null = null;
  if (typeof current === "number" && typeof total === "number" && total > 0) {
    percent = Math.min(100, Math.max(0, Math.round((current / total) * 100)));
  }
  for (const item of items) {
    if (item.stagingId !== stagingId) {
      continue;
    }
    if (phase === "extracting") {
      item.stage = "extracting";
      item.progress = percent;
    } else if (phase === "importing") {
      item.stage = "importing";
      item.progress = percent;
    }
    break;
  }
}
