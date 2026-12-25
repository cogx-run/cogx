// 源码导入面板共享类型与样式常量。

import type { ImportCandidateView } from "@cogx/shared/types/ImportCandidateView";
import type { ImportedPluginView } from "@cogx/shared/types/ImportedPluginView";
import type { ImportedThemeView } from "@cogx/shared/types/ImportedThemeView";
import type { JsonValue } from "@cogx/shared/types/serde_json/JsonValue";

/// 面板与所在页面之间的挂钩：当前打开的工作区与导入完成后的刷新。
export interface ImportPanelHooks {
  getWorkspaceId(): string | null;
  onImported(): Promise<void>;
}

/// 导入面板对外接口：挂载元素、消费进度推送、刷新工作区可用状态与卸载清理。
export interface ImportPanel {
  element: HTMLElement;
  handlePush(event: string, data: JsonValue): boolean;
  refresh(): void;
  dispose(): void;
}

export type ItemStage = "uploading" | "extracting" | "ready" | "importing" | "done" | "failed";

/// 单条待导入项：上传到暂存区、解析候选、批量导入与进度展示共用同一结构。
export interface UploadItem {
  key: string;
  displayName: string;
  kind: "zip" | "html" | "directory";
  stage: ItemStage;
  progress: number | null;
  stagingId: string | null;
  candidates: ImportCandidateView[];
  results: ImportedPluginView[];
  themeResults: ImportedThemeView[];
  error: string;
  /// 单 HTML 导入时用户可编辑的最终标题。
  titleDraft: string;
  /// 单 HTML 导入时用户可编辑的最终插件目录名。
  pluginNameDraft: string;
}

export const MAX_CONCURRENT_UPLOADS = 2;
export const DROP_ZONE_BASE =
  "flex flex-col items-center justify-center gap-1 rounded border border-dashed border-border bg-muted/50 px-3 py-4 text-center text-xs text-muted-foreground";
export const DROP_ZONE_ACTIVE =
  "flex flex-col items-center justify-center gap-1 rounded border border-dashed border-ring bg-muted px-3 py-4 text-center text-xs text-accent-foreground";
