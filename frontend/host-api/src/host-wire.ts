// 宿主 API wire 结果形状：与 Rust 返回的 JSON 结构一一对应，字段保持 snake_case。

import type { AuthRecord } from "@cogx/shared/types/AuthRecord";
import type { CacheReportView } from "@cogx/shared/types/CacheReportView";
import type { DockConfig } from "@cogx/shared/types/DockConfig";
import type { GlobalSettings } from "@cogx/shared/types/GlobalSettings";
import type { ImportCandidateView } from "@cogx/shared/types/ImportCandidateView";
import type { ImportOutcomeView } from "@cogx/shared/types/ImportOutcomeView";
import type { MountSourceView } from "@cogx/shared/types/MountSourceView";
import type { PluginBackupView } from "@cogx/shared/types/PluginBackupView";
import type { PluginConfig } from "@cogx/shared/types/PluginConfig";
import type { PluginPermissions } from "@cogx/shared/types/PluginPermissions";
import type { PluginReadme } from "@cogx/shared/types/PluginReadme";
import type { PluginView } from "@cogx/shared/types/PluginView";
import type { PresetView } from "@cogx/shared/types/PresetView";
import type { ResidualReportView } from "@cogx/shared/types/ResidualReportView";
import type { RunningPluginView } from "@cogx/shared/types/RunningPluginView";
import type { TrashEntryView } from "@cogx/shared/types/TrashEntryView";
import type { UiLanguage } from "@cogx/shared/types/UiLanguage";
import type { WorkspaceDataView } from "@cogx/shared/types/WorkspaceDataView";
import type { WorkspaceView } from "@cogx/shared/types/WorkspaceView";
import type { JsonValue } from "@cogx/shared/types/serde_json/JsonValue";

/// 暂存区准备结果：候选来源名与可导入项。
export interface PrepareStagingResult {
  staging_id: string;
  source_name: string;
  candidates: ImportCandidateView[];
}

/// 回收站列表返回：条目、占用与提醒阈值。
export interface TrashListResult {
  entries: TrashEntryView[];
  size_bytes: number;
  warn_bytes: number;
}

/// 权限读取返回：用户授权记录与插件声明权限。
export interface PermissionInfo {
  record: AuthRecord;
  declared: PluginPermissions | null;
}

/// 缓存清理结果：清理的会话数与释放字节数。
export interface CacheCleanResult {
  removed_sessions: number;
  freed_bytes: number;
}

/// 插件配置读取结果：生效值与 schema 定义。
export interface PluginConfigInfo {
  config: PluginConfig;
  schema: JsonValue;
}

/// 备份列表返回解包形状。
export interface BackupListResult {
  backups: PluginBackupView[];
}

/// 备份回退返回解包形状。
export interface BackupRestoreResult {
  restored: boolean;
}

/// 工作区清理结果：释放字节数与涉及的插件数。
export interface WorkspaceCleanupResult {
  freed_bytes: number;
  plugin_count: number;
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
  plugins: RunningPluginView[];
}

/// 单个运行中插件返回解包形状。
export interface RunningPluginResult {
  plugin: RunningPluginView;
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
  dock: DockConfig;
}

/// 批量导入返回解包形状。
export interface ImportStagingResult {
  outcomes: ImportOutcomeView[];
}

/// 剪贴板导入返回解包形状。
export interface ImportClipboardResult {
  outcome: ImportOutcomeView;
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

/// 权限记录返回解包形状。
export interface PermissionRecordResult {
  record: AuthRecord;
}

/// 目录列表返回解包形状。
export interface PermissionDirsResult {
  dirs: string[];
}

/// 数据报告返回解包形状。
export interface WorkspaceDataReportResult {
  report: WorkspaceDataView;
}

/// 残留报告返回解包形状。
export interface ResidualReportResult {
  report: ResidualReportView;
}

/// 插件配置读取返回解包形状。
export interface PluginConfigResult {
  config: PluginConfig;
  schema: JsonValue;
}

/// 插件配置保存返回解包形状。
export interface PluginConfigSaveResult {
  config: PluginConfig;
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

/// 全局设置返回解包形状。
export interface SettingsResult {
  settings: GlobalSettings;
}

/// 当前语言查询返回解包形状；尚未设置时为 null。
export interface LanguageResult {
  language: UiLanguage | null;
}

/// 挂载源列表返回解包形状。
export interface MountSourceListResult {
  sources: MountSourceView[];
}

/// 单个挂载源返回解包形状。
export interface MountSourceResult {
  source: MountSourceView;
}

/// 移除挂载源返回解包形状。
export interface MountSourceRemoveResult {
  removed: boolean;
}

/// 目录选择返回解包形状。
export interface PickDirectoryResult {
  path: string | null;
}

/// 开机自启读取/设置返回解包形状。
export interface AutostartResult {
  enabled: boolean;
}

/// 缓存报告返回解包形状。
export interface CacheReportResult {
  report: CacheReportView;
}

/// 确认应答返回解包形状。
export interface ConfirmRespondResult {
  resolved: boolean;
}

/// 故障处理返回解包形状。
export interface FaultResolveResult {
  resolved: boolean;
}
