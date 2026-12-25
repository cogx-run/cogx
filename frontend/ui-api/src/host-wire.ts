// 宿主 API wire 结果形状：与 Rust 返回的 JSON 结构一一对应，字段保持 snake_case。

import type { AuthRecord } from "@cogx/shared/types/AuthRecord";
import type { ImportCandidateView } from "@cogx/shared/types/ImportCandidateView";
import type { ImportOutcomeView } from "@cogx/shared/types/ImportOutcomeView";
import type { ImportPathOutcomeView } from "@cogx/shared/types/ImportPathOutcomeView";
import type { PluginConfig } from "@cogx/shared/types/PluginConfig";
import type { PluginReadme } from "@cogx/shared/types/PluginReadme";
import type { PluginView } from "@cogx/shared/types/PluginView";
import type { PresetView } from "@cogx/shared/types/PresetView";
import type { RunningPluginView } from "@cogx/shared/types/RunningPluginView";
import type { ThemeScheduleConfig } from "@cogx/shared/types/ThemeScheduleConfig";
import type { ThemeView } from "@cogx/shared/types/ThemeView";
import type { TrashEntryView } from "@cogx/shared/types/TrashEntryView";
import type { UiLanguage } from "@cogx/shared/types/UiLanguage";
import type { UiView } from "@cogx/shared/types/UiView";
import type { WorkspaceView } from "@cogx/shared/types/WorkspaceView";
import type { PermissionRecordView } from "@cogx/shared/types/PermissionRecordView";

/// 暂存区准备结果：候选来源名与可导入项。
export interface PrepareStagingResult {
  staging_id: string;
  source_name: string;
  candidates: ImportCandidateView[];
}

/// 插件详情结果。
export interface PluginDetailResult {
  plugin: PluginView;
  readme: PluginReadme | null;
}

/// 权限读取返回：用户授权记录。
export interface PermissionDetailResult {
  record: AuthRecord;
}

/// 权限列表返回。
export interface PermissionListResult {
  records: PermissionRecordView[];
}

/// 插件配置读取/保存返回。
export interface PluginConfigResult {
  config: PluginConfig;
}

/// 工作区清理结果：释放字节数、涉及的插件数与残留主题备份数。
export interface WorkspaceCleanupResult {
  freed_bytes: number;
  plugin_count: number;
  theme_backup_count: number;
}

/// 工作区列表返回解包形状。
export interface WorkspaceListResult {
  workspaces: WorkspaceView[];
}

/// 单个工作区返回解包形状。
export interface WorkspaceResult {
  workspace: WorkspaceView;
}

/// 插件列表返回解包形状。
export interface PluginListResult {
  plugins: PluginView[];
}

/// 单个插件返回解包形状。
export interface PluginResult {
  plugin: PluginView;
}

/// 运行中插件列表返回解包形状。
export interface RunningPluginListResult {
  instances: RunningPluginView[];
}

/// 单个运行中插件返回解包形状。
export interface RunningPluginResult {
  instance: RunningPluginView;
}

/// 分屏预设列表返回解包形状。
export interface PresetListResult {
  presets: PresetView[];
}

/// 单个分屏预设返回解包形状。
export interface PresetResult {
  preset: PresetView;
}

/// 删除分屏预设返回解包形状。
export interface PresetDeleteResult {
  removed: boolean;
}

/// 程序坞配置返回解包形状。
export interface DockResult {
  dock: import("@cogx/shared/types/DockConfig").DockConfig;
}

/// 批量导入返回解包形状。
export interface ImportStagingResult {
  outcomes: ImportOutcomeView[];
}

/// 剪贴板导入返回解包形状。
export interface ImportClipboardResult {
  outcome: ImportOutcomeView;
}

/// 本地路径创建导入会话返回解包形状。
export interface ImportFromPathsResult {
  outcomes: ImportPathOutcomeView[];
}

/// 回收站条目返回解包形状。
export interface TrashEntryResult {
  entry: TrashEntryView;
}

/// 回收站清除单个条目返回解包形状。
export interface TrashPurgeResult {
  removed: boolean;
}

/// 回收站清空返回解包形状。
export interface TrashEmptyResult {
  removed: number;
}

/// 目录列表返回解包形状。
export interface PermissionDirsResult {
  dirs: string[];
}

/// 数据报告返回解包形状。
export interface WorkspaceDataReportResult {
  report: import("@cogx/shared/types/WorkspaceDataView").WorkspaceDataView;
}

/// 残留报告返回解包形状。
export interface ResidualReportResult {
  report: import("@cogx/shared/types/ResidualReportView").ResidualReportView;
}

/// 插件说明书返回解包形状。
export interface PluginReadmeResult {
  readme: PluginReadme | null;
}

/// 删除插件返回解包形状。
export interface PluginDeleteResult {
  removed: boolean;
}

/// 清除站点数据返回解包形状。
export interface SiteDataClearResult {
  cleared: boolean;
}

/// 当前语言查询返回解包形状；尚未设置时为 null。
export interface LanguageResult {
  language: UiLanguage | null;
}

/// 挂载源列表返回解包形状。
export interface MountSourceListResult {
  sources: import("@cogx/shared/types/MountSourceView").MountSourceView[];
}

/// 单个挂载源返回解包形状。
export interface MountSourceResult {
  source: import("@cogx/shared/types/MountSourceView").MountSourceView;
}

/// 移除挂载源返回解包形状。
export interface MountSourceRemoveResult {
  removed: boolean;
}

/// 目录选择返回解包形状。
export interface PickDirectoryResult {
  path: string | null;
}

/// 文件选择返回解包形状；取消时 `paths` 为空数组。
export interface PickFilesResult {
  paths: string[];
}

/// 开机自启读取/设置返回解包形状。
export interface AutostartResult {
  enabled: boolean;
}

/// 确认应答返回解包形状。
export interface ConfirmRespondResult {
  resolved: boolean;
}

/// 故障处理返回解包形状。
export interface FaultResolveResult {
  resolved: boolean;
}

/// 主题详情返回解包形状。
export interface ThemeDetailResult {
  theme: ThemeView;
  readme: PluginReadme | null;
}

/// UI 详情返回解包形状。
export interface UiDetailResult {
  ui: UiView;
  readme: PluginReadme | null;
}

/// 主题时间表返回解包形状。
export interface ThemeScheduleResult {
  schedule: ThemeScheduleConfig;
}

/// 全局设置返回解包形状。
export interface SettingsResult {
  settings: import("@cogx/shared/types/GlobalSettings").GlobalSettings;
}

/// 备份列表返回解包形状。
export interface BackupListResult {
  backups: import("@cogx/shared/types/BackupView").BackupView[];
}

/// 备份回退返回解包形状。
export interface BackupRestoreResult {
  restored: boolean;
}

/// 缓存清理结果：清理的会话数与释放字节数。
export interface CacheCleanResult {
  removed_sessions: number;
  freed_bytes: number;
}
