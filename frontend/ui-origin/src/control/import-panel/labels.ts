// 导入项列表文案：阶段名称、语气样式与候选/结果摘要。

import type { ImportResourceKind } from "@cogx/shared/types/ImportResourceKind";
import { t } from "@src/i18n";
import type { UploadItem } from "@src/control/import-panel/types";

/// 当前阶段展示文案：上传/解压/导入有进度时拼接百分比。
export function stageText(item: UploadItem): string {
  if (item.stage === "uploading") {
    return item.progress !== null
      ? t("importPanel.stageUploadingPct", { percent: item.progress })
      : t("importPanel.stageUploading");
  }
  if (item.stage === "extracting") {
    return item.kind === "zip"
      ? t("importPanel.stageExtractingZip")
      : t("importPanel.stageExtracting");
  }
  if (item.stage === "ready") {
    return t("importPanel.stageReady");
  }
  if (item.stage === "importing") {
    return item.progress !== null
      ? t("importPanel.stageImportingPct", { percent: item.progress })
      : t("importPanel.stageImporting");
  }
  if (item.stage === "done") {
    return t("importPanel.stageDone");
  }
  return t("importPanel.stageFailed");
}

/// 阶段文字颜色：完成用前景色，失败用危险色，其余用次要前景色。
export function stageTone(item: UploadItem): string {
  if (item.stage === "done") {
    return "text-foreground";
  }
  if (item.stage === "failed") {
    return "text-destructive";
  }
  return "text-muted-foreground";
}

/// 进行中阶段才显示进度条。
export function isItemActive(item: UploadItem): boolean {
  return item.stage === "uploading" || item.stage === "extracting" || item.stage === "importing";
}

/// 单条资源摘要：统一“类型 原名（标题）→ 最终名”，主题有额外标题时一并展示。
export function resourceLine(
  kind: ImportResourceKind,
  originalName: string,
  finalName: string,
  title: string | null,
): string {
  const label = t(kind === "theme" ? "importPanel.kindTheme" : "importPanel.kindPlugin");
  const trimmedTitle = title?.trim() ?? "";
  if (kind === "theme" && trimmedTitle.length > 0 && trimmedTitle !== originalName) {
    return `${label} ${originalName}（${trimmedTitle}）→ ${finalName}`;
  }
  return `${label} ${originalName} → ${finalName}`;
}

/// 待导入候选摘要；没有候选时返回 null，由模板展示错误提示。
export function readySummary(item: UploadItem): string | null {
  if (item.candidates.length === 0) {
    return null;
  }
  const names: string[] = [];
  for (const candidate of item.candidates) {
    names.push(
      resourceLine(
        candidate.kind,
        candidate.original_name,
        candidate.resource_name,
        candidate.title,
      ),
    );
  }
  return t("importPanel.willImport", { names: names.join(t("common.listSeparator")) });
}

/// 导入完成摘要：列出成功导入的插件与主题。
export function doneSummary(item: UploadItem): string {
  const names: string[] = [];
  for (const result of item.results) {
    names.push(resourceLine("plugin", result.original_name, result.plugin_name, null));
  }
  for (const theme of item.themeResults) {
    names.push(resourceLine("theme", theme.original_name, theme.theme_name, null));
  }
  if (names.length === 0) {
    return t("importPanel.importDone");
  }
  return t("importPanel.imported", { names: names.join(t("common.listSeparator")) });
}
