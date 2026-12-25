// 导入结果写回：批量导入与剪贴板导入共用的条目状态更新逻辑。

import type { ImportOutcomeView } from "@cogx/shared/types/ImportOutcomeView";
import { t } from "@src/i18n";
import { describeImportFailure } from "@src/upload";
import type { UploadItem } from "@src/control/import-panel/types";

/// 把导入结果按 staging_id 写回条目状态。
export function applyImportOutcomes(items: UploadItem[], outcomes: ImportOutcomeView[]): void {
  const outcomeMap = new Map<string, ImportOutcomeView>();
  for (const outcome of outcomes) {
    outcomeMap.set(outcome.staging_id, outcome);
  }
  for (const item of items) {
    const outcome = item.stagingId !== null ? outcomeMap.get(item.stagingId) : undefined;
    if (outcome === undefined) {
      item.stage = "failed";
      item.error = t("importPanel.missingOutcome");
      continue;
    }
    if (outcome.ok) {
      item.stage = "done";
      item.progress = 100;
      item.results = outcome.plugins;
      item.themeResults = outcome.themes;
      item.candidates = [];
      continue;
    }
    item.stage = "failed";
    item.progress = null;
    item.error = describeImportFailure(outcome.error_code, outcome.error_message);
  }
}
