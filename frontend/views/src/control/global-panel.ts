// 控制中心全局管理面板：启动偏好、全局日志（筛选/导出/清理）与缓存管理。

import type { CacheReportView } from "@shared/types/CacheReportView";
import type { GlobalSettings } from "@shared/types/GlobalSettings";
import type { ImportSessionView } from "@shared/types/ImportSessionView";
import type { LogEntryView } from "@shared/types/LogEntryView";
import type { MountSourceView } from "@shared/types/MountSourceView";
import type { StartupMode } from "@shared/types/StartupMode";
import type { WorkspaceView } from "@shared/types/WorkspaceView";
import type { HostClient } from "@src/api/client";
import type { LogFilterParams } from "@src/api/host";
import { errorMessage } from "@src/api/error";
import { clearElement, createElement } from "@src/ui/dom";
import { basename, formatBytes, formatTime } from "@src/ui/format";

export interface GlobalPanelHooks {
  getWorkspaces(): WorkspaceView[];
  onImported(): void;
  onOpenWorkspace(workspaceId: string): void;
}

export interface GlobalPanel {
  element: HTMLElement;
  refresh(): Promise<void>;
}

type GlobalTab = "startup" | "logs" | "cache" | "sources";

const LOG_PAGE_SIZE = 200;

// 日志级别对应的徽标样式。
function levelClass(level: string): string {
  const lowered = level.toLowerCase();
  if (lowered === "error") {
    return "bg-rose-900 text-rose-200";
  }
  if (lowered === "warn" || lowered === "warning") {
    return "bg-amber-900 text-amber-200";
  }
  return "bg-sky-900 text-sky-200";
}

// 日志类型的中文展示名。
function logTypeText(logType: string): string {
  if (logType === "startup") {
    return "启动";
  }
  if (logType === "usage") {
    return "占用";
  }
  return "系统";
}

// 导入会话状态的中文展示名。
function sessionStatusText(status: string): string {
  switch (status) {
    case "uploading":
      return "上传中";
    case "uploaded":
      return "等待解压";
    case "extracting":
      return "解压中";
    case "extracted":
      return "待导入";
    case "interrupted":
      return "上传被中断";
    case "failed":
      return "准备失败";
    case "imported":
      return "已导入";
    case "import_failed":
      return "导入失败";
    case "corrupted":
      return "会话记录损坏";
    default:
      return status;
  }
}

// 判断会话是否允许再次导入（已导入、待导入、失败或已解压压缩包）。
function canReimport(session: ImportSessionView): boolean {
  return (
    session.status === "imported" ||
    session.status === "extracted" ||
    session.status === "import_failed" ||
    session.status === "uploaded"
  );
}

/// 创建全局管理面板。
export function createGlobalPanel(client: HostClient, hooks: GlobalPanelHooks): GlobalPanel {
  const { api } = client;
  let activeTab: GlobalTab = "startup";
  let settings: GlobalSettings = {
    startup_mode: "restore_last_workspace",
    batch_startup_enabled: true,
  };
  let logEntries: LogEntryView[] = [];
  let logHasMore = false;
  let logLoading = false;
  let logNotice: string | null = null;
  let exportText = "";
  let cleanupText = "";
  let showFullPath = false;
  let cacheReport: CacheReportView | null = null;
  let cacheNotice: string | null = null;
  let reimportWorkspaceId = "";
  let mountSources: MountSourceView[] = [];
  let sourceNotice: string | null = null;

  const root = createElement("section", "flex min-h-0 flex-1 flex-col gap-4");
  const tabBar = createElement("div", "flex shrink-0 gap-2");
  const startupTabButton = createElement(
    "button",
    "rounded border border-slate-700 px-3 py-1 text-xs",
    "启动偏好",
  );
  const logsTabButton = createElement(
    "button",
    "rounded border border-slate-700 px-3 py-1 text-xs",
    "全局日志",
  );
  const cacheTabButton = createElement(
    "button",
    "rounded border border-slate-700 px-3 py-1 text-xs",
    "缓存管理",
  );
  const sourcesTabButton = createElement(
    "button",
    "rounded border border-slate-700 px-3 py-1 text-xs",
    "挂载源",
  );
  startupTabButton.type = "button";
  logsTabButton.type = "button";
  cacheTabButton.type = "button";
  sourcesTabButton.type = "button";
  tabBar.appendChild(startupTabButton);
  tabBar.appendChild(logsTabButton);
  tabBar.appendChild(cacheTabButton);
  tabBar.appendChild(sourcesTabButton);
  root.appendChild(tabBar);

  // ===== 启动偏好区 =====
  const startupSection = createElement("section", "flex flex-col gap-3");
  const startupCard = createElement(
    "div",
    "flex flex-col gap-3 rounded border border-slate-800 bg-slate-900/40 p-4",
  );
  startupCard.appendChild(createElement("h2", "text-sm font-semibold", "启动偏好"));
  startupCard.appendChild(
    createElement(
      "p",
      "text-[11px] text-slate-400",
      "前两项二选一，第三项独立叠加；手动打开的 Solo 挂件不参与恢复。",
    ),
  );

  const restoreLabel = createElement("label", "flex items-start gap-2 text-xs");
  const restoreRadio = createElement("input");
  restoreRadio.type = "radio";
  restoreRadio.name = "startup-mode";
  restoreRadio.value = "restore_last_workspace";
  const restoreText = createElement("span", "flex flex-col gap-0.5");
  restoreText.appendChild(createElement("span", "text-slate-200", "恢复上次的工作区（默认）"));
  restoreText.appendChild(
    createElement("span", "text-[10px] text-slate-500", "启动后直接唤醒退出前最后使用的那个工作区"),
  );
  restoreLabel.appendChild(restoreRadio);
  restoreLabel.appendChild(restoreText);
  startupCard.appendChild(restoreLabel);

  const controlLabel = createElement("label", "flex items-start gap-2 text-xs");
  const controlRadio = createElement("input");
  controlRadio.type = "radio";
  controlRadio.name = "startup-mode";
  controlRadio.value = "open_control_center";
  const controlText = createElement("span", "flex flex-col gap-0.5");
  controlText.appendChild(createElement("span", "text-slate-200", "直接打开控制中心"));
  controlText.appendChild(
    createElement("span", "text-[10px] text-slate-500", "启动时不展开上次的工作区，先看全局"),
  );
  controlLabel.appendChild(controlRadio);
  controlLabel.appendChild(controlText);
  startupCard.appendChild(controlLabel);

  const batchLabel = createElement("label", "flex items-start gap-2 text-xs");
  const batchCheckbox = createElement("input");
  batchCheckbox.type = "checkbox";
  const batchText = createElement("span", "flex flex-col gap-0.5");
  batchText.appendChild(createElement("span", "text-slate-200", "随系统启动时批量拉起"));
  batchText.appendChild(
    createElement(
      "span",
      "text-[10px] text-slate-500",
      "按工作区顺序打开勾选了“随 CogX 启动”的工作区",
    ),
  );
  batchLabel.appendChild(batchCheckbox);
  batchLabel.appendChild(batchText);
  startupCard.appendChild(batchLabel);

  const startupNotice = createElement("p", "text-[11px] text-sky-300");
  startupCard.appendChild(startupNotice);
  startupSection.appendChild(startupCard);

  // ===== 全局日志区 =====
  const logsSection = createElement("section", "flex min-h-0 flex-1 flex-col gap-3");
  const logFilterCard = createElement(
    "div",
    "flex shrink-0 flex-col gap-2 rounded border border-slate-800 bg-slate-900/40 p-3",
  );
  const filterRow = createElement("div", "flex flex-wrap items-center gap-2 text-[11px]");
  const typeSelect = createElement(
    "select",
    "rounded border border-slate-700 bg-slate-900 px-2 py-1 text-[11px]",
  );
  for (const option of [
    { value: "", text: "全部类型" },
    { value: "system", text: "系统与审计" },
    { value: "startup", text: "启动耗时" },
    { value: "usage", text: "占用快照" },
  ]) {
    const element = createElement("option", "", option.text);
    element.value = option.value;
    typeSelect.appendChild(element);
  }
  filterRow.appendChild(createElement("span", "text-slate-400", "类型"));
  filterRow.appendChild(typeSelect);

  const levelBoxes: { value: string; checkbox: HTMLInputElement }[] = [];
  for (const level of [
    { value: "info", text: "Info" },
    { value: "warn", text: "Warn" },
    { value: "error", text: "Error" },
  ]) {
    const label = createElement("label", "flex items-center gap-1 text-slate-300");
    const checkbox = createElement("input");
    checkbox.type = "checkbox";
    checkbox.value = level.value;
    label.appendChild(checkbox);
    label.appendChild(createElement("span", "", level.text));
    filterRow.appendChild(label);
    levelBoxes.push({ value: level.value, checkbox });
  }

  const workspaceSelect = createElement(
    "select",
    "rounded border border-slate-700 bg-slate-900 px-2 py-1 text-[11px]",
  );
  filterRow.appendChild(createElement("span", "ml-2 text-slate-400", "工作区"));
  filterRow.appendChild(workspaceSelect);

  const pluginInput = createElement(
    "input",
    "w-36 rounded border border-slate-700 bg-slate-900 px-2 py-1 text-[11px]",
  );
  pluginInput.placeholder = "插件标识（如 local.alpha）";
  filterRow.appendChild(pluginInput);
  logFilterCard.appendChild(filterRow);

  const actionRow = createElement("div", "flex flex-wrap items-center gap-2");
  const queryButton = createElement(
    "button",
    "rounded bg-sky-600 px-3 py-1 text-[11px] font-medium hover:bg-sky-500",
    "查询",
  );
  queryButton.type = "button";
  const exportButton = createElement(
    "button",
    "rounded border border-slate-700 px-3 py-1 text-[11px] hover:border-sky-500",
    "导出当前筛选结果",
  );
  exportButton.type = "button";
  const fullPathLabel = createElement(
    "label",
    "flex items-center gap-1 text-[11px] text-slate-400",
  );
  const fullPathCheckbox = createElement("input");
  fullPathCheckbox.type = "checkbox";
  fullPathLabel.appendChild(fullPathCheckbox);
  fullPathLabel.appendChild(createElement("span", "", "显示导出文件完整路径"));
  const fromDateInput = createElement(
    "input",
    "rounded border border-slate-700 bg-slate-900 px-2 py-1 text-[11px]",
  );
  fromDateInput.type = "date";
  const toDateInput = createElement(
    "input",
    "rounded border border-slate-700 bg-slate-900 px-2 py-1 text-[11px]",
  );
  toDateInput.type = "date";
  const cleanupButton = createElement(
    "button",
    "rounded border border-rose-700 px-3 py-1 text-[11px] text-rose-200 hover:bg-rose-950",
    "清理日期范围内日志",
  );
  cleanupButton.type = "button";
  actionRow.appendChild(queryButton);
  actionRow.appendChild(exportButton);
  actionRow.appendChild(fullPathLabel);
  actionRow.appendChild(createElement("span", "ml-2 text-[11px] text-slate-400", "起始日期"));
  actionRow.appendChild(fromDateInput);
  actionRow.appendChild(createElement("span", "text-[11px] text-slate-400", "结束日期"));
  actionRow.appendChild(toDateInput);
  actionRow.appendChild(cleanupButton);
  logFilterCard.appendChild(actionRow);

  const logNoticeBox = createElement("p", "text-[11px] text-amber-300");
  const exportInfo = createElement("p", "text-[11px] text-emerald-300");
  const cleanupInfo = createElement("p", "text-[11px] text-emerald-300");
  logFilterCard.appendChild(logNoticeBox);
  logFilterCard.appendChild(exportInfo);
  logFilterCard.appendChild(cleanupInfo);
  logsSection.appendChild(logFilterCard);

  const logList = createElement("div", "flex min-h-0 flex-1 flex-col gap-2 overflow-y-auto pr-1");
  logsSection.appendChild(logList);
  const loadMoreRow = createElement("div", "flex shrink-0 items-center justify-between gap-2");
  const loadMoreButton = createElement(
    "button",
    "rounded border border-slate-700 px-3 py-1 text-[11px] hover:border-sky-500",
    "加载更多",
  );
  loadMoreButton.type = "button";
  const logCountText = createElement("span", "text-[11px] text-slate-500");
  loadMoreRow.appendChild(logCountText);
  loadMoreRow.appendChild(loadMoreButton);
  logsSection.appendChild(loadMoreRow);

  // ===== 缓存管理区 =====
  const cacheSection = createElement("section", "flex flex-col gap-3");
  const cacheCard = createElement(
    "div",
    "flex flex-col gap-2 rounded border border-slate-800 bg-slate-900/40 p-3",
  );
  const cacheTop = createElement("div", "flex flex-wrap items-center justify-between gap-2");
  const cacheSummary = createElement("div", "flex flex-col gap-0.5");
  const cacheTotalText = createElement("span", "text-xs font-medium text-slate-200", "缓存管理");
  const cacheRootText = createElement("span", "break-all text-[10px] text-slate-500");
  cacheSummary.appendChild(cacheTotalText);
  cacheSummary.appendChild(cacheRootText);
  const cacheButtons = createElement("div", "flex flex-wrap items-center gap-2");
  const refreshCacheButton = createElement(
    "button",
    "rounded border border-slate-700 px-2 py-1 text-[11px] hover:border-sky-500",
    "刷新缓存",
  );
  refreshCacheButton.type = "button";
  const clearCacheButton = createElement(
    "button",
    "rounded border border-rose-700 px-2 py-1 text-[11px] text-rose-200 hover:bg-rose-950",
    "清空全部缓存",
  );
  clearCacheButton.type = "button";
  const cacheTargetSelect = createElement(
    "select",
    "rounded border border-slate-700 bg-slate-900 px-2 py-1 text-[11px]",
  );
  cacheButtons.appendChild(cacheTargetSelect);
  cacheButtons.appendChild(refreshCacheButton);
  cacheButtons.appendChild(clearCacheButton);
  cacheTop.appendChild(cacheSummary);
  cacheTop.appendChild(cacheButtons);
  cacheCard.appendChild(cacheTop);
  const cacheNoticeBox = createElement("p", "text-[11px] text-amber-300");
  cacheCard.appendChild(cacheNoticeBox);
  cacheSection.appendChild(cacheCard);
  const cacheList = createElement("div", "flex flex-col gap-2");
  cacheSection.appendChild(cacheList);

  // ===== 挂载源区 =====
  const sourcesSection = createElement("section", "flex flex-col gap-3");
  const sourceCard = createElement(
    "div",
    "flex flex-col gap-2 rounded border border-slate-800 bg-slate-900/40 p-3",
  );
  sourceCard.appendChild(createElement("h2", "text-sm font-semibold", "挂载源"));
  sourceCard.appendChild(
    createElement(
      "p",
      "text-[11px] text-slate-400",
      "登记本地目录为挂载源：代码留在原地不复制，不合规目录直接忽略，CogX 不会写入挂载目录。",
    ),
  );
  const sourceForm = createElement("div", "flex flex-wrap items-center gap-2");
  const sourcePathInput = createElement(
    "input",
    "min-w-64 flex-1 rounded border border-slate-700 bg-slate-900 px-2 py-1 text-xs",
  );
  sourcePathInput.placeholder = "本地目录绝对路径";
  const registerSourceButton = createElement(
    "button",
    "rounded bg-sky-600 px-3 py-1 text-[11px] font-medium hover:bg-sky-500",
    "登记挂载源",
  );
  registerSourceButton.type = "button";
  sourceForm.appendChild(sourcePathInput);
  sourceForm.appendChild(registerSourceButton);
  sourceCard.appendChild(sourceForm);
  const sourceNoticeBox = createElement("p", "text-[11px] text-amber-300");
  sourceCard.appendChild(sourceNoticeBox);
  sourcesSection.appendChild(sourceCard);
  const sourcesList = createElement("div", "flex flex-col gap-2");
  sourcesSection.appendChild(sourcesList);

  root.appendChild(startupSection);
  root.appendChild(logsSection);
  root.appendChild(cacheSection);
  root.appendChild(sourcesSection);

  function setLogNotice(message: string | null): void {
    logNotice = message;
    logNoticeBox.textContent = logNotice ?? "";
  }

  function setCacheNotice(message: string | null): void {
    cacheNotice = message;
    cacheNoticeBox.textContent = cacheNotice ?? "";
  }

  function setSourceNotice(message: string | null): void {
    sourceNotice = message;
    sourceNoticeBox.textContent = sourceNotice ?? "";
  }

  function applyTabStyles(): void {
    const base = "rounded border px-3 py-1 text-xs";
    startupTabButton.className =
      activeTab === "startup"
        ? `${base} border-sky-500 bg-sky-950/60 text-sky-200`
        : `${base} border-slate-700 text-slate-300 hover:border-slate-500`;
    logsTabButton.className =
      activeTab === "logs"
        ? `${base} border-sky-500 bg-sky-950/60 text-sky-200`
        : `${base} border-slate-700 text-slate-300 hover:border-slate-500`;
    cacheTabButton.className =
      activeTab === "cache"
        ? `${base} border-sky-500 bg-sky-950/60 text-sky-200`
        : `${base} border-slate-700 text-slate-300 hover:border-slate-500`;
    sourcesTabButton.className =
      activeTab === "sources"
        ? `${base} border-sky-500 bg-sky-950/60 text-sky-200`
        : `${base} border-slate-700 text-slate-300 hover:border-slate-500`;
    startupSection.className = activeTab === "startup" ? "flex flex-col gap-3" : "hidden";
    logsSection.className = activeTab === "logs" ? "flex min-h-0 flex-1 flex-col gap-3" : "hidden";
    cacheSection.className = activeTab === "cache" ? "flex flex-col gap-3" : "hidden";
    sourcesSection.className = activeTab === "sources" ? "flex flex-col gap-3" : "hidden";
  }

  function applySettingsToControls(): void {
    restoreRadio.checked = settings.startup_mode === "restore_last_workspace";
    controlRadio.checked = settings.startup_mode === "open_control_center";
    batchCheckbox.checked = settings.batch_startup_enabled;
  }

  async function saveSettings(): Promise<void> {
    const mode: StartupMode = controlRadio.checked
      ? "open_control_center"
      : "restore_last_workspace";
    try {
      settings = await api.setSettings({
        startup_mode: mode,
        batch_startup_enabled: batchCheckbox.checked,
      });
      startupNotice.textContent = "启动偏好已保存";
      applySettingsToControls();
    } catch (error) {
      startupNotice.textContent = errorMessage(error);
    }
  }

  function refreshWorkspaceOptions(): void {
    const workspaces = hooks.getWorkspaces();
    const currentLogWorkspace = workspaceSelect.value;
    clearElement(workspaceSelect);
    const allOption = createElement("option", "", "全部工作区");
    allOption.value = "";
    workspaceSelect.appendChild(allOption);
    for (const workspace of workspaces) {
      const option = createElement("option", "", `${workspace.name}（${workspace.workspace_id}）`);
      option.value = workspace.workspace_id;
      workspaceSelect.appendChild(option);
    }
    if (workspaces.some((item) => item.workspace_id === currentLogWorkspace)) {
      workspaceSelect.value = currentLogWorkspace;
    } else {
      workspaceSelect.value = "";
    }

    const openWorkspaces = workspaces.filter((item) => item.open);
    const currentTarget = reimportWorkspaceId;
    clearElement(cacheTargetSelect);
    if (openWorkspaces.length === 0) {
      const empty = createElement("option", "", "无已打开工作区");
      empty.value = "";
      cacheTargetSelect.appendChild(empty);
      reimportWorkspaceId = "";
    } else {
      let found = false;
      for (const workspace of openWorkspaces) {
        const option = createElement(
          "option",
          "",
          `导入到 ${workspace.name}（${workspace.workspace_id}）`,
        );
        option.value = workspace.workspace_id;
        cacheTargetSelect.appendChild(option);
        if (workspace.workspace_id === currentTarget) {
          found = true;
        }
      }
      if (!found) {
        reimportWorkspaceId = openWorkspaces[0]?.workspace_id ?? "";
      }
      cacheTargetSelect.value = reimportWorkspaceId;
    }
  }

  function currentLogFilter(): LogFilterParams {
    const levels: string[] = [];
    for (const box of levelBoxes) {
      if (box.checkbox.checked) {
        levels.push(box.value);
      }
    }
    const filter: LogFilterParams = {};
    if (typeSelect.value.length > 0) {
      filter.log_type = typeSelect.value;
    }
    if (levels.length > 0) {
      filter.levels = levels;
    }
    if (workspaceSelect.value.length > 0) {
      filter.workspace_id = workspaceSelect.value;
    }
    const pluginText = pluginInput.value.trim();
    if (pluginText.length > 0) {
      filter.plugin_id = pluginText;
    }
    return filter;
  }

  async function loadLogs(reset: boolean): Promise<void> {
    if (logLoading) {
      return;
    }
    logLoading = true;
    if (reset) {
      logNotice = null;
      exportText = "";
      cleanupText = "";
    }
    renderLogChrome();
    try {
      const offset = reset ? 0 : logEntries.length;
      const result = await api.queryLogs({
        ...currentLogFilter(),
        offset,
        limit: LOG_PAGE_SIZE,
      });
      if (reset) {
        logEntries = result.entries;
      } else {
        logEntries = logEntries.concat(result.entries);
      }
      logHasMore = result.has_more;
    } catch (error) {
      logNotice = errorMessage(error);
    } finally {
      logLoading = false;
      renderLogs();
      renderLogChrome();
    }
  }

  function renderLogChrome(): void {
    logNoticeBox.textContent = logNotice ?? "";
    exportInfo.textContent = exportText;
    cleanupInfo.textContent = cleanupText;
    logCountText.textContent = logLoading
      ? "正在加载…"
      : `已显示 ${logEntries.length} 条${logHasMore ? "（还有更多）" : ""}`;
    loadMoreButton.disabled = !logHasMore || logLoading;
    loadMoreButton.className =
      logHasMore && !logLoading
        ? "rounded border border-slate-700 px-3 py-1 text-[11px] hover:border-sky-500"
        : "rounded border border-slate-800 px-3 py-1 text-[11px] text-slate-600";
  }

  function renderLogs(): void {
    clearElement(logList);
    if (!logLoading && logEntries.length === 0) {
      logList.appendChild(
        createElement("p", "py-4 text-center text-xs text-slate-500", "没有匹配的日志记录"),
      );
      return;
    }
    for (const entry of logEntries) {
      const card = createElement(
        "div",
        "flex flex-col gap-1 rounded border border-slate-800 bg-slate-900/40 px-3 py-2",
      );
      const row = createElement("div", "flex flex-wrap items-center gap-2 text-[11px]");
      row.appendChild(createElement("span", "text-slate-400", entry.time));
      row.appendChild(
        createElement(
          "span",
          `rounded px-1.5 py-0.5 text-[10px] ${levelClass(entry.level)}`,
          entry.level.toUpperCase(),
        ),
      );
      row.appendChild(
        createElement(
          "span",
          "rounded bg-slate-800 px-1.5 py-0.5 text-[10px] text-slate-300",
          logTypeText(entry.log_type),
        ),
      );
      if (entry.event !== null && entry.event.length > 0) {
        row.appendChild(createElement("span", "font-medium text-slate-200", entry.event));
      }
      if (entry.result !== null && entry.result.length > 0) {
        row.appendChild(createElement("span", "text-slate-300", entry.result));
      }
      if (entry.elapsed_ms !== null && entry.elapsed_ms !== undefined) {
        row.appendChild(createElement("span", "text-slate-500", `${entry.elapsed_ms} ms`));
      }
      if (entry.workspace_id !== null || entry.plugin_id !== null) {
        const identity = [entry.workspace_id ?? "", entry.plugin_id ?? ""]
          .filter((item) => item.length > 0)
          .join(" · ");
        row.appendChild(createElement("span", "text-slate-500", identity));
      }
      if (entry.result === "PERMISSION_DENIED" && entry.workspace_id !== null) {
        const jumpButton = createElement(
          "button",
          "ml-auto rounded border border-sky-700 px-1.5 py-0.5 text-[10px] text-sky-200 hover:bg-sky-950",
          "前往授权管理",
        );
        jumpButton.type = "button";
        const workspaceId = entry.workspace_id;
        jumpButton.addEventListener("click", () => {
          hooks.onOpenWorkspace(workspaceId);
        });
        row.appendChild(jumpButton);
      }
      if (
        entry.event === "plugin.rate_limit" &&
        entry.workspace_id !== null &&
        entry.plugin_id !== null
      ) {
        const workspaceId = entry.workspace_id;
        const pluginId = entry.plugin_id;
        const disableButton = createElement(
          "button",
          "ml-auto rounded border border-rose-700 px-1.5 py-0.5 text-[10px] text-rose-200 hover:bg-rose-950",
          "禁用该插件",
        );
        disableButton.type = "button";
        disableButton.addEventListener("click", () => {
          if (!window.confirm(`确定禁用插件 ${pluginId} 吗？将关闭其运行中的实例。`)) {
            return;
          }
          void (async () => {
            try {
              await api.setPluginEnabled(workspaceId, pluginId, false);
              setLogNotice(`已禁用插件 ${pluginId}`);
            } catch (error) {
              setLogNotice(errorMessage(error));
            }
            renderLogChrome();
          })();
        });
        row.appendChild(disableButton);
      }
      card.appendChild(row);
      if (entry.message !== null && entry.message.length > 0) {
        card.appendChild(createElement("p", "break-all text-[11px] text-slate-400", entry.message));
      }
      const details = createElement("details", "text-[11px] text-slate-400");
      details.appendChild(createElement("summary", "cursor-pointer select-none", "详情"));
      const pre = createElement(
        "pre",
        "mt-1 overflow-x-auto rounded bg-slate-950 p-2 text-[10px] text-slate-400",
      );
      pre.textContent = JSON.stringify(entry.raw, null, 2);
      details.appendChild(pre);
      card.appendChild(details);
      logList.appendChild(card);
    }
  }

  async function exportLogs(): Promise<void> {
    try {
      const result = await api.exportLogs(currentLogFilter());
      const displayPath = showFullPath ? result.path : basename(result.path);
      exportText = `已导出 ${result.count} 条（${formatBytes(result.bytes)}）：${displayPath}`;
      setLogNotice(null);
    } catch (error) {
      setLogNotice(errorMessage(error));
    }
    renderLogChrome();
  }

  async function cleanupLogs(): Promise<void> {
    const fromDate = fromDateInput.value.trim();
    const toDate = toDateInput.value.trim();
    if (fromDate.length === 0 && toDate.length === 0) {
      setLogNotice("请至少选择起始日期或结束日期");
      renderLogChrome();
      return;
    }
    let rangeText = `${toDate} 及之前`;
    if (fromDate.length > 0 && toDate.length > 0) {
      rangeText = `${fromDate} 至 ${toDate}`;
    } else if (fromDate.length > 0) {
      rangeText = `${fromDate} 及之后`;
    }
    if (!window.confirm(`确定删除 ${rangeText} 的日志吗？此操作不可恢复。`)) {
      return;
    }
    try {
      const params: { log_type?: string; from_date?: string; to_date?: string } = {};
      if (typeSelect.value.length > 0) {
        params.log_type = typeSelect.value;
      }
      if (fromDate.length > 0) {
        params.from_date = fromDate;
      }
      if (toDate.length > 0) {
        params.to_date = toDate;
      }
      const result = await api.cleanupLogs(params);
      cleanupText = `已删除 ${result.deleted_files} 个日志文件，释放 ${formatBytes(result.freed_bytes)}`;
      setLogNotice(null);
      await loadLogs(true);
    } catch (error) {
      setLogNotice(errorMessage(error));
    }
    renderLogChrome();
  }

  async function loadCache(): Promise<void> {
    try {
      cacheReport = await api.listCache();
      setCacheNotice(null);
    } catch (error) {
      setCacheNotice(errorMessage(error));
    }
    renderCache();
  }

  function renderCache(): void {
    clearElement(cacheList);
    if (cacheReport === null) {
      cacheTotalText.textContent = "缓存管理";
      cacheRootText.textContent = "点击“刷新缓存”读取缓存占用";
      return;
    }
    cacheTotalText.textContent = `缓存总计 ${formatBytes(cacheReport.total_bytes)} · ${cacheReport.sessions.length} 个导入会话`;
    cacheRootText.textContent = cacheReport.cache_root;
    if (cacheReport.sessions.length === 0) {
      cacheList.appendChild(createElement("p", "text-xs text-slate-500", "缓存区里没有导入会话"));
      return;
    }
    for (const session of cacheReport.sessions) {
      const card = createElement(
        "div",
        "flex flex-col gap-1.5 rounded border border-slate-800 bg-slate-900/40 p-3",
      );
      const top = createElement("div", "flex flex-wrap items-center justify-between gap-2");
      const titleBox = createElement("div", "flex min-w-0 flex-col gap-0.5");
      titleBox.appendChild(
        createElement("span", "truncate text-xs font-medium", session.source_name),
      );
      titleBox.appendChild(
        createElement(
          "span",
          "text-[10px] text-slate-500",
          `${session.kind} · ${session.staging_id} · ${formatBytes(session.dir_bytes)} · 更新 ${formatTime(session.updated_at)}`,
        ),
      );
      top.appendChild(titleBox);
      top.appendChild(
        createElement(
          "span",
          "rounded bg-slate-800 px-1.5 py-0.5 text-[10px] text-slate-300",
          sessionStatusText(session.status),
        ),
      );
      card.appendChild(top);
      card.appendChild(
        createElement(
          "p",
          "text-[10px] text-slate-500",
          `原始大小 ${formatBytes(session.size_bytes)} · 文件数 ${session.file_count} · 创建 ${formatTime(session.created_at)}`,
        ),
      );
      if (session.error !== null && session.error.length > 0) {
        card.appendChild(createElement("p", "break-all text-[11px] text-rose-300", session.error));
      }
      if (session.imports.length > 0) {
        const historyBox = createElement("div", "flex flex-col gap-0.5");
        historyBox.appendChild(createElement("span", "text-[10px] text-slate-400", "导入历史"));
        for (const history of session.imports) {
          const names: string[] = [];
          for (const plugin of history.plugins) {
            names.push(plugin.plugin_name);
          }
          historyBox.appendChild(
            createElement(
              "span",
              "text-[10px] text-slate-500",
              `${history.workspace_id} · ${formatTime(history.imported_at)} · ${names.join("、")}`,
            ),
          );
        }
        card.appendChild(historyBox);
      }
      const actions = createElement("div", "flex flex-wrap items-center gap-1.5");
      if (canReimport(session)) {
        const reimportButton = createElement(
          "button",
          "rounded border border-sky-700 px-2 py-0.5 text-[11px] text-sky-200 hover:bg-sky-950",
          session.status === "imported" ? "二次导入" : "导入",
        );
        reimportButton.type = "button";
        reimportButton.addEventListener("click", () => {
          void reimportSession(session);
        });
        actions.appendChild(reimportButton);
      }
      const cleanButton = createElement(
        "button",
        "rounded border border-rose-700 px-2 py-0.5 text-[11px] text-rose-200 hover:bg-rose-950",
        "清理此会话",
      );
      cleanButton.type = "button";
      cleanButton.addEventListener("click", () => {
        void cleanSession(session);
      });
      actions.appendChild(cleanButton);
      card.appendChild(actions);
      cacheList.appendChild(card);
    }
  }

  async function reimportSession(session: ImportSessionView): Promise<void> {
    if (reimportWorkspaceId.length === 0) {
      setCacheNotice("请先在“工作区”板块打开一个目标工作区，再二次导入");
      return;
    }
    setCacheNotice(null);
    try {
      await api.prepareStaging(session.staging_id);
      const outcomes = await api.importStaging(reimportWorkspaceId, [session.staging_id]);
      const outcome = outcomes[0];
      if (outcome === undefined || !outcome.ok) {
        setCacheNotice(outcome?.error_message ?? "导入失败");
        return;
      }
      const names: string[] = [];
      for (const plugin of outcome.plugins) {
        names.push(plugin.plugin_name);
      }
      setCacheNotice(`已导入到 ${reimportWorkspaceId}：${names.join("、")}`);
      hooks.onImported();
      await loadCache();
    } catch (error) {
      setCacheNotice(errorMessage(error));
    }
  }

  async function cleanSession(session: ImportSessionView): Promise<void> {
    if (
      !window.confirm(
        `确定删除导入会话“${session.source_name}”吗？将释放 ${formatBytes(session.dir_bytes)}。`,
      )
    ) {
      return;
    }
    try {
      const result = await api.cleanCache([session.staging_id], false);
      setCacheNotice(`已清理会话，释放 ${formatBytes(result.freed_bytes)}`);
      await loadCache();
    } catch (error) {
      setCacheNotice(errorMessage(error));
    }
  }

  async function clearAllCache(): Promise<void> {
    if (cacheReport === null) {
      await loadCache();
    }
    const total = cacheReport === null ? 0 : cacheReport.total_bytes;
    if (
      !window.confirm(`确定清空全部缓存吗？将释放 ${formatBytes(total)}；已导入的插件不受影响。`)
    ) {
      return;
    }
    try {
      const result = await api.cleanCache([], true);
      setCacheNotice(`已清空缓存，释放 ${formatBytes(result.freed_bytes)}`);
      await loadCache();
    } catch (error) {
      setCacheNotice(errorMessage(error));
    }
  }

  async function loadMountSources(): Promise<void> {
    try {
      mountSources = await api.listMountSources();
      setSourceNotice(null);
    } catch (error) {
      setSourceNotice(errorMessage(error));
    }
    renderMountSources();
  }

  function renderMountSources(): void {
    clearElement(sourcesList);
    if (mountSources.length === 0) {
      sourcesList.appendChild(createElement("p", "text-xs text-slate-500", "还没有登记的挂载源"));
      return;
    }
    for (const source of mountSources) {
      const card = createElement(
        "div",
        "flex flex-col gap-1.5 rounded border border-slate-800 bg-slate-900/40 p-3",
      );
      const top = createElement("div", "flex flex-wrap items-center justify-between gap-2");
      const titleBox = createElement("div", "flex min-w-0 flex-col gap-0.5");
      titleBox.appendChild(createElement("span", "truncate text-xs font-medium", source.source_id));
      titleBox.appendChild(
        createElement("span", "break-all text-[10px] text-slate-500", source.path),
      );
      top.appendChild(titleBox);
      top.appendChild(
        createElement(
          "span",
          source.available
            ? "rounded bg-emerald-900 px-1.5 py-0.5 text-[10px] text-emerald-200"
            : "rounded bg-rose-900 px-1.5 py-0.5 text-[10px] text-rose-200",
          source.available ? "目录可用" : "目录不可用",
        ),
      );
      card.appendChild(top);
      card.appendChild(
        createElement(
          "p",
          "text-[10px] text-slate-500",
          `${source.plugins.length} 个插件 · 更新 ${formatTime(source.updated_at)}`,
        ),
      );
      if (source.plugins.length > 0) {
        const pluginBox = createElement("div", "flex flex-col gap-0.5");
        for (const plugin of source.plugins) {
          pluginBox.appendChild(
            createElement(
              "span",
              "text-[11px] text-slate-300",
              `${plugin.plugin_name} · ${plugin.title} · v${plugin.version}`,
            ),
          );
        }
        card.appendChild(pluginBox);
      }
      const actions = createElement("div", "flex flex-wrap items-center gap-1.5");
      const rescanButton = createElement(
        "button",
        "rounded border border-slate-700 px-2 py-0.5 text-[11px] hover:border-sky-500",
        "重新扫描",
      );
      rescanButton.type = "button";
      rescanButton.addEventListener("click", () => {
        void (async () => {
          try {
            const updated = await api.rescanMountSource(source.source_id);
            await loadMountSources();
            setSourceNotice(`已重新扫描 ${source.source_id}：${updated.plugins.length} 个插件`);
            hooks.onImported();
          } catch (error) {
            setSourceNotice(errorMessage(error));
          }
        })();
      });
      const removeButton = createElement(
        "button",
        "rounded border border-rose-700 px-2 py-0.5 text-[11px] text-rose-200 hover:bg-rose-950",
        "移除挂载源",
      );
      removeButton.type = "button";
      removeButton.addEventListener("click", () => {
        if (
          !window.confirm(
            `确定移除挂载源“${source.path}”吗？只移除登记，不删除本地目录与工作区数据。`,
          )
        ) {
          return;
        }
        void (async () => {
          try {
            await api.removeMountSource(source.source_id);
            await loadMountSources();
            setSourceNotice(`已移除挂载源 ${source.source_id}`);
            hooks.onImported();
          } catch (error) {
            setSourceNotice(errorMessage(error));
          }
        })();
      });
      actions.appendChild(rescanButton);
      actions.appendChild(removeButton);
      card.appendChild(actions);
      sourcesList.appendChild(card);
    }
  }

  async function registerMountSource(): Promise<void> {
    const path = sourcePathInput.value.trim();
    if (path.length === 0) {
      setSourceNotice("请填写本地目录绝对路径");
      return;
    }
    try {
      const source = await api.registerMountSource(path);
      sourcePathInput.value = "";
      await loadMountSources();
      setSourceNotice(
        `已登记挂载源：${source.source_id}（扫描到 ${source.plugins.length} 个插件）`,
      );
      hooks.onImported();
    } catch (error) {
      setSourceNotice(errorMessage(error));
    }
  }

  function selectTab(tab: GlobalTab): void {
    activeTab = tab;
    applyTabStyles();
    if (tab === "logs") {
      void loadLogs(true);
    } else if (tab === "cache") {
      void loadCache();
    } else if (tab === "sources") {
      void loadMountSources();
    }
  }

  startupTabButton.addEventListener("click", () => {
    selectTab("startup");
  });
  logsTabButton.addEventListener("click", () => {
    selectTab("logs");
  });
  cacheTabButton.addEventListener("click", () => {
    selectTab("cache");
  });
  sourcesTabButton.addEventListener("click", () => {
    selectTab("sources");
  });
  registerSourceButton.addEventListener("click", () => {
    void registerMountSource();
  });
  sourcePathInput.addEventListener("keydown", (event) => {
    if (event.key === "Enter") {
      event.preventDefault();
      void registerMountSource();
    }
  });
  restoreRadio.addEventListener("change", () => {
    void saveSettings();
  });
  controlRadio.addEventListener("change", () => {
    void saveSettings();
  });
  batchCheckbox.addEventListener("change", () => {
    void saveSettings();
  });
  queryButton.addEventListener("click", () => {
    void loadLogs(true);
  });
  exportButton.addEventListener("click", () => {
    void exportLogs();
  });
  fullPathCheckbox.addEventListener("change", () => {
    showFullPath = fullPathCheckbox.checked;
  });
  cleanupButton.addEventListener("click", () => {
    void cleanupLogs();
  });
  loadMoreButton.addEventListener("click", () => {
    void loadLogs(false);
  });
  logList.addEventListener("scroll", () => {
    if (logList.scrollTop + logList.clientHeight >= logList.scrollHeight - 24) {
      if (logHasMore && !logLoading) {
        void loadLogs(false);
      }
    }
  });
  refreshCacheButton.addEventListener("click", () => {
    void loadCache();
  });
  clearCacheButton.addEventListener("click", () => {
    void clearAllCache();
  });
  cacheTargetSelect.addEventListener("change", () => {
    reimportWorkspaceId = cacheTargetSelect.value;
  });

  async function refresh(): Promise<void> {
    refreshWorkspaceOptions();
    try {
      settings = await api.getSettings();
      applySettingsToControls();
    } catch (error) {
      startupNotice.textContent = errorMessage(error);
    }
    if (activeTab === "logs") {
      await loadLogs(true);
    } else if (activeTab === "cache") {
      await loadCache();
    } else if (activeTab === "sources") {
      await loadMountSources();
    } else {
      renderCache();
    }
  }

  applyTabStyles();
  applySettingsToControls();
  refreshWorkspaceOptions();
  renderLogChrome();
  renderLogs();
  renderCache();
  renderMountSources();

  return { element: root, refresh };
}
