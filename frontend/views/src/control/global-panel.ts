// 控制中心全局管理页：工作区管理、启动偏好、全局日志、缓存管理从上到下依次排开。

import type { CacheReportView } from "@shared/types/CacheReportView";
import type { GlobalSettings } from "@shared/types/GlobalSettings";
import type { ImportSessionView } from "@shared/types/ImportSessionView";
import type { LogEntryView } from "@shared/types/LogEntryView";
import type { StartupMode } from "@shared/types/StartupMode";
import type { WorkspaceView } from "@shared/types/WorkspaceView";
import type { HostClient } from "@src/api/client";
import type { LogFilterParams } from "@src/api/host";
import { errorMessage } from "@src/api/error";
import { clearElement, createElement } from "@src/ui/dom";
import { basename, formatBytes, formatTime } from "@src/ui/format";

export interface GlobalPanelHooks {
  getWorkspaces(): WorkspaceView[];
  onWorkspacesChanged(): Promise<void>;
  onOpenWorkspace(workspaceId: string): void;
}

export interface GlobalPanel {
  element: HTMLElement;
  refresh(): Promise<void>;
}

const LOG_PAGE_SIZE = 200;

const INPUT_CLASS =
  "rounded border border-slate-300 bg-white px-2 py-1 text-xs text-slate-900 placeholder:text-slate-400 focus:border-sky-500 focus:outline-none";
const READONLY_INPUT_CLASS =
  "rounded border border-slate-300 bg-slate-50 px-2 py-1 text-xs text-slate-700 placeholder:text-slate-400 focus:border-sky-500 focus:outline-none";
const CARD_CLASS = "flex flex-col gap-3 rounded-lg border border-slate-200 bg-white p-4 shadow-sm";
const PRIMARY_BUTTON_CLASS =
  "rounded bg-sky-600 px-3 py-1 text-xs font-medium text-white hover:bg-sky-500 disabled:cursor-not-allowed disabled:bg-slate-200 disabled:text-slate-400";
const SECONDARY_BUTTON_CLASS =
  "rounded border border-slate-300 bg-white px-2 py-1 text-xs text-slate-700 hover:border-sky-500 hover:text-sky-700";
const DANGER_BUTTON_CLASS =
  "rounded border border-rose-300 bg-white px-2 py-1 text-xs text-rose-600 hover:bg-rose-50";

// 日志级别徽标样式。
function levelClass(level: string): string {
  const lowered = level.toLowerCase();
  if (lowered === "error") {
    return "bg-rose-100 text-rose-700";
  }
  if (lowered === "warn" || lowered === "warning") {
    return "bg-amber-100 text-amber-700";
  }
  return "bg-sky-100 text-sky-700";
}

// 日志类型中文名。
function logTypeText(logType: string): string {
  if (logType === "startup") {
    return "启动";
  }
  if (logType === "usage") {
    return "占用";
  }
  return "系统";
}

// 导入会话状态中文名。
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

// 是否允许二次导入。
function canReimport(session: ImportSessionView): boolean {
  return (
    session.status === "imported" ||
    session.status === "extracted" ||
    session.status === "import_failed" ||
    session.status === "uploaded"
  );
}

/// 创建全局管理页。
export function createGlobalPanel(client: HostClient, hooks: GlobalPanelHooks): GlobalPanel {
  const { api } = client;
  let settings: GlobalSettings = {
    startup_mode: "restore_last_workspace",
    batch_startup_enabled: true,
  };
  let logEntries: LogEntryView[] = [];
  let logHasMore = false;
  let logLoading = false;
  let showFullPath = false;
  let cacheReport: CacheReportView | null = null;
  let reimportWorkspaceId = "";
  let workspaceNotice: string | null = null;

  const root = createElement("section", "flex flex-col gap-5");

  // ===== 工作区管理 =====
  const workspacesCard = createElement("div", CARD_CLASS);
  workspacesCard.appendChild(
    createElement("h2", "text-sm font-semibold text-slate-900", "工作区管理"),
  );
  workspacesCard.appendChild(
    createElement(
      "p",
      "text-xs text-slate-500",
      "所有工作区都在这里登记与开关；登记后才会出现在“工作区”页的选项中。",
    ),
  );
  const workspaceList = createElement("div", "flex flex-col gap-2");
  workspacesCard.appendChild(workspaceList);
  const workspaceForm = createElement(
    "div",
    "flex flex-wrap items-center gap-2 border-t border-slate-200 pt-3",
  );
  const workspacePathInput = createElement("input", `${READONLY_INPUT_CLASS} min-w-64 flex-1`);
  workspacePathInput.readOnly = true;
  workspacePathInput.placeholder = "点击“选择目录”选择本地文件夹";
  const chooseWorkspaceButton = createElement("button", SECONDARY_BUTTON_CLASS, "选择目录");
  chooseWorkspaceButton.type = "button";
  const workspaceNameInput = createElement("input", `${INPUT_CLASS} w-40`);
  workspaceNameInput.placeholder = "名称（可选）";
  const workspaceStartupLabel = createElement(
    "label",
    "flex items-center gap-1.5 text-xs text-slate-600",
  );
  const workspaceStartupCheckbox = createElement("input");
  workspaceStartupCheckbox.type = "checkbox";
  workspaceStartupLabel.appendChild(workspaceStartupCheckbox);
  workspaceStartupLabel.appendChild(document.createTextNode("随 CogX 启动打开"));
  const registerWorkspaceButton = createElement("button", PRIMARY_BUTTON_CLASS, "登记并打开");
  registerWorkspaceButton.type = "button";
  workspaceForm.appendChild(workspacePathInput);
  workspaceForm.appendChild(chooseWorkspaceButton);
  workspaceForm.appendChild(workspaceNameInput);
  workspaceForm.appendChild(workspaceStartupLabel);
  workspaceForm.appendChild(registerWorkspaceButton);
  workspacesCard.appendChild(workspaceForm);
  const workspaceNoticeBox = createElement("p", "text-xs text-amber-600");
  workspacesCard.appendChild(workspaceNoticeBox);
  root.appendChild(workspacesCard);

  // ===== 启动偏好 =====
  const startupCard = createElement("div", CARD_CLASS);
  startupCard.appendChild(createElement("h2", "text-sm font-semibold text-slate-900", "启动偏好"));
  startupCard.appendChild(
    createElement(
      "p",
      "text-xs text-slate-500",
      "前两项二选一，第三项独立叠加；手动打开的 Solo 挂件不参与恢复。",
    ),
  );
  const startupOptions = createElement("div", "flex flex-col gap-2");
  const restoreLabel = createElement("label", "flex items-start gap-2 text-xs text-slate-800");
  const restoreRadio = createElement("input");
  restoreRadio.type = "radio";
  restoreRadio.name = "startup-mode";
  restoreRadio.value = "restore_last_workspace";
  const restoreText = createElement("span", "flex flex-col gap-0.5");
  restoreText.appendChild(createElement("span", "font-medium", "恢复上次的工作区（默认）"));
  restoreText.appendChild(
    createElement("span", "text-[11px] text-slate-500", "启动后直接唤醒退出前最后使用的那个工作区"),
  );
  restoreLabel.appendChild(restoreRadio);
  restoreLabel.appendChild(restoreText);
  startupOptions.appendChild(restoreLabel);

  const controlLabel = createElement("label", "flex items-start gap-2 text-xs text-slate-800");
  const controlRadio = createElement("input");
  controlRadio.type = "radio";
  controlRadio.name = "startup-mode";
  controlRadio.value = "open_control_center";
  const controlText = createElement("span", "flex flex-col gap-0.5");
  controlText.appendChild(createElement("span", "font-medium", "直接打开控制中心"));
  controlText.appendChild(
    createElement("span", "text-[11px] text-slate-500", "启动时不展开上次的工作区，先看全局"),
  );
  controlLabel.appendChild(controlRadio);
  controlLabel.appendChild(controlText);
  startupOptions.appendChild(controlLabel);

  const batchLabel = createElement("label", "flex items-start gap-2 text-xs text-slate-800");
  const batchCheckbox = createElement("input");
  batchCheckbox.type = "checkbox";
  const batchText = createElement("span", "flex flex-col gap-0.5");
  batchText.appendChild(createElement("span", "font-medium", "随系统启动时批量拉起"));
  batchText.appendChild(
    createElement(
      "span",
      "text-[11px] text-slate-500",
      "按工作区顺序打开勾选了“随 CogX 启动”的工作区",
    ),
  );
  batchLabel.appendChild(batchCheckbox);
  batchLabel.appendChild(batchText);
  startupOptions.appendChild(batchLabel);
  startupCard.appendChild(startupOptions);
  const startupNotice = createElement("p", "text-xs text-sky-600");
  startupCard.appendChild(startupNotice);
  root.appendChild(startupCard);

  // ===== 全局日志 =====
  const logsCard = createElement("div", CARD_CLASS);
  logsCard.appendChild(createElement("h2", "text-sm font-semibold text-slate-900", "全局日志"));
  logsCard.appendChild(
    createElement(
      "p",
      "text-xs text-slate-500",
      "按类型、级别、工作区、插件筛选；导出当前筛选结果；按日期范围清理。",
    ),
  );
  const filterRow = createElement("div", "flex flex-wrap items-center gap-2 text-xs");
  const typeSelect = createElement("select", INPUT_CLASS);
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
  filterRow.appendChild(createElement("span", "text-slate-500", "类型"));
  filterRow.appendChild(typeSelect);

  const levelBoxes: { value: string; checkbox: HTMLInputElement }[] = [];
  for (const level of [
    { value: "info", text: "Info" },
    { value: "warn", text: "Warn" },
    { value: "error", text: "Error" },
  ]) {
    const label = createElement("label", "flex items-center gap-1 text-slate-700");
    const checkbox = createElement("input");
    checkbox.type = "checkbox";
    checkbox.value = level.value;
    label.appendChild(checkbox);
    label.appendChild(createElement("span", "", level.text));
    filterRow.appendChild(label);
    levelBoxes.push({ value: level.value, checkbox });
  }

  const workspaceSelect = createElement("select", INPUT_CLASS);
  filterRow.appendChild(createElement("span", "ml-2 text-slate-500", "工作区"));
  filterRow.appendChild(workspaceSelect);

  const pluginInput = createElement("input", `${INPUT_CLASS} w-44`);
  pluginInput.placeholder = "插件标识（如 local.alpha）";
  filterRow.appendChild(pluginInput);
  logsCard.appendChild(filterRow);

  const actionRow = createElement("div", "flex flex-wrap items-center gap-2");
  const queryButton = createElement("button", PRIMARY_BUTTON_CLASS, "查询");
  queryButton.type = "button";
  const exportButton = createElement("button", SECONDARY_BUTTON_CLASS, "导出当前筛选结果");
  exportButton.type = "button";
  const fullPathLabel = createElement("label", "flex items-center gap-1 text-xs text-slate-600");
  const fullPathCheckbox = createElement("input");
  fullPathCheckbox.type = "checkbox";
  fullPathLabel.appendChild(fullPathCheckbox);
  fullPathLabel.appendChild(createElement("span", "", "显示导出文件完整路径"));
  const fromDateInput = createElement("input", INPUT_CLASS);
  fromDateInput.type = "date";
  const toDateInput = createElement("input", INPUT_CLASS);
  toDateInput.type = "date";
  const cleanupButton = createElement("button", DANGER_BUTTON_CLASS, "清理日期范围内日志");
  cleanupButton.type = "button";
  actionRow.appendChild(queryButton);
  actionRow.appendChild(exportButton);
  actionRow.appendChild(fullPathLabel);
  actionRow.appendChild(createElement("span", "text-xs text-slate-500", "起始日期"));
  actionRow.appendChild(fromDateInput);
  actionRow.appendChild(createElement("span", "text-xs text-slate-500", "结束日期"));
  actionRow.appendChild(toDateInput);
  actionRow.appendChild(cleanupButton);
  logsCard.appendChild(actionRow);

  const logNoticeBox = createElement("p", "text-xs text-amber-600");
  const exportInfo = createElement("p", "text-xs text-emerald-600");
  const cleanupInfo = createElement("p", "text-xs text-emerald-600");
  logsCard.appendChild(logNoticeBox);
  logsCard.appendChild(exportInfo);
  logsCard.appendChild(cleanupInfo);

  const logList = createElement("div", "flex max-h-[480px] flex-col gap-2 overflow-y-auto pr-1");
  logsCard.appendChild(logList);
  const loadMoreRow = createElement("div", "flex items-center justify-between gap-2");
  const logCountText = createElement("span", "text-[11px] text-slate-500");
  const loadMoreButton = createElement("button", SECONDARY_BUTTON_CLASS, "加载更多");
  loadMoreButton.type = "button";
  loadMoreRow.appendChild(logCountText);
  loadMoreRow.appendChild(loadMoreButton);
  logsCard.appendChild(loadMoreRow);
  root.appendChild(logsCard);

  // ===== 缓存管理 =====
  const cacheCard = createElement("div", CARD_CLASS);
  cacheCard.appendChild(createElement("h2", "text-sm font-semibold text-slate-900", "缓存管理"));
  const cacheTop = createElement("div", "flex flex-wrap items-center justify-between gap-2");
  const cacheSummaryBox = createElement("div", "flex flex-col gap-0.5");
  const cacheTotalText = createElement("span", "text-xs font-medium text-slate-800", "缓存总计");
  const cacheRootText = createElement("span", "break-all text-[11px] text-slate-500");
  cacheSummaryBox.appendChild(cacheTotalText);
  cacheSummaryBox.appendChild(cacheRootText);
  const cacheButtons = createElement("div", "flex flex-wrap items-center gap-2");
  const cacheTargetSelect = createElement("select", INPUT_CLASS);
  const refreshCacheButton = createElement("button", SECONDARY_BUTTON_CLASS, "刷新缓存");
  refreshCacheButton.type = "button";
  const clearCacheButton = createElement("button", DANGER_BUTTON_CLASS, "清空全部缓存");
  clearCacheButton.type = "button";
  cacheButtons.appendChild(cacheTargetSelect);
  cacheButtons.appendChild(refreshCacheButton);
  cacheButtons.appendChild(clearCacheButton);
  cacheTop.appendChild(cacheSummaryBox);
  cacheTop.appendChild(cacheButtons);
  cacheCard.appendChild(cacheTop);
  const cacheNoticeBox = createElement("p", "text-xs text-amber-600");
  cacheCard.appendChild(cacheNoticeBox);
  const cacheList = createElement("div", "flex flex-col gap-2");
  cacheCard.appendChild(cacheList);
  root.appendChild(cacheCard);

  function setWorkspaceNotice(message: string | null): void {
    workspaceNotice = message;
    workspaceNoticeBox.textContent = workspaceNotice ?? "";
  }

  function setLogNotice(message: string | null): void {
    logNoticeBox.textContent = message ?? "";
  }

  function setCacheNotice(message: string | null): void {
    cacheNoticeBox.textContent = message ?? "";
  }

  function applySettingsToControls(): void {
    restoreRadio.checked = settings.startup_mode === "restore_last_workspace";
    controlRadio.checked = settings.startup_mode === "open_control_center";
    batchCheckbox.checked = settings.batch_startup_enabled;
  }

  function renderWorkspaceManager(): void {
    clearElement(workspaceList);
    const workspaces = hooks.getWorkspaces();
    if (workspaces.length === 0) {
      workspaceList.appendChild(
        createElement("p", "text-xs text-slate-400", "还没有登记的工作区，请在下方选择目录登记。"),
      );
      return;
    }
    for (const workspace of workspaces) {
      const card = createElement(
        "div",
        "flex flex-wrap items-center justify-between gap-2 rounded border border-slate-200 bg-slate-50/70 p-3",
      );
      const info = createElement("div", "flex min-w-0 flex-col gap-0.5");
      const nameRow = createElement("div", "flex items-center gap-2");
      nameRow.appendChild(
        createElement("span", "truncate text-xs font-medium text-slate-900", workspace.name),
      );
      nameRow.appendChild(
        createElement(
          "span",
          workspace.open
            ? "rounded bg-emerald-100 px-1.5 py-0.5 text-[10px] text-emerald-700"
            : "rounded bg-slate-200 px-1.5 py-0.5 text-[10px] text-slate-600",
          workspace.open ? "已打开" : "未打开",
        ),
      );
      info.appendChild(nameRow);
      info.appendChild(
        createElement(
          "p",
          "truncate text-[11px] text-slate-500",
          `${workspace.workspace_id} · ${workspace.path}`,
        ),
      );
      card.appendChild(info);
      const controls = createElement("div", "flex flex-wrap items-center gap-2");
      const openButton = createElement(
        "button",
        SECONDARY_BUTTON_CLASS,
        workspace.open ? "关闭工作区" : "打开工作区",
      );
      openButton.type = "button";
      openButton.addEventListener("click", () => {
        void (async () => {
          try {
            if (workspace.open) {
              await api.closeWorkspace(workspace.workspace_id);
            } else {
              await api.openWorkspace(workspace.workspace_id);
            }
            await hooks.onWorkspacesChanged();
            setWorkspaceNotice(`${workspace.name} 已${workspace.open ? "关闭" : "打开"}`);
          } catch (error) {
            setWorkspaceNotice(errorMessage(error));
          }
        })();
      });
      controls.appendChild(openButton);
      const startupToggleLabel = createElement(
        "label",
        "flex items-center gap-1 text-[11px] text-slate-600",
      );
      const startupToggle = createElement("input");
      startupToggle.type = "checkbox";
      startupToggle.checked = workspace.open_on_startup;
      startupToggle.addEventListener("change", () => {
        const next = startupToggle.checked;
        void (async () => {
          try {
            await api.setWorkspaceOpenOnStartup(workspace.workspace_id, next);
            await hooks.onWorkspacesChanged();
            setWorkspaceNotice(`${workspace.name} 随启动已${next ? "开启" : "关闭"}`);
          } catch (error) {
            setWorkspaceNotice(errorMessage(error));
          }
        })();
      });
      startupToggleLabel.appendChild(startupToggle);
      startupToggleLabel.appendChild(document.createTextNode("随 CogX 启动"));
      controls.appendChild(startupToggleLabel);
      card.appendChild(controls);
      workspaceList.appendChild(card);
    }
  }

  async function pickWorkspaceDirectory(): Promise<void> {
    chooseWorkspaceButton.disabled = true;
    chooseWorkspaceButton.textContent = "等待选择…";
    try {
      const path = await api.pickDirectory("选择工作区目录");
      if (path !== null && path.length > 0) {
        workspacePathInput.value = path;
        setWorkspaceNotice(null);
      }
    } catch (error) {
      setWorkspaceNotice(errorMessage(error));
    } finally {
      chooseWorkspaceButton.disabled = false;
      chooseWorkspaceButton.textContent = "选择目录";
    }
  }

  async function registerWorkspace(): Promise<void> {
    const path = workspacePathInput.value.trim();
    if (path.length === 0) {
      setWorkspaceNotice("请先点击“选择目录”选择工作区文件夹");
      return;
    }
    const name = workspaceNameInput.value.trim();
    try {
      const workspace = await api.registerWorkspace(
        path,
        name.length > 0 ? name : undefined,
        workspaceStartupCheckbox.checked,
      );
      await api.openWorkspace(workspace.workspace_id);
      workspacePathInput.value = "";
      workspaceNameInput.value = "";
      workspaceStartupCheckbox.checked = false;
      await hooks.onWorkspacesChanged();
      setWorkspaceNotice(`已登记并打开工作区：${workspace.name}（${workspace.workspace_id}）`);
    } catch (error) {
      setWorkspaceNotice(errorMessage(error));
    }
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
    clearElement(cacheTargetSelect);
    if (openWorkspaces.length === 0) {
      const empty = createElement("option", "", "无已打开工作区");
      empty.value = "";
      cacheTargetSelect.appendChild(empty);
      reimportWorkspaceId = "";
      return;
    }
    let found = false;
    for (const workspace of openWorkspaces) {
      const option = createElement(
        "option",
        "",
        `导入到 ${workspace.name}（${workspace.workspace_id}）`,
      );
      option.value = workspace.workspace_id;
      cacheTargetSelect.appendChild(option);
      if (workspace.workspace_id === reimportWorkspaceId) {
        found = true;
      }
    }
    if (!found) {
      reimportWorkspaceId = openWorkspaces[0]?.workspace_id ?? "";
    }
    cacheTargetSelect.value = reimportWorkspaceId;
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

  function renderLogChrome(): void {
    logCountText.textContent = logLoading
      ? "正在加载…"
      : `已显示 ${logEntries.length} 条${logHasMore ? "（还有更多）" : ""}`;
    loadMoreButton.disabled = !logHasMore || logLoading;
    loadMoreButton.className =
      logHasMore && !logLoading
        ? SECONDARY_BUTTON_CLASS
        : "rounded border border-slate-200 px-2 py-1 text-xs text-slate-400";
  }

  function renderLogs(): void {
    clearElement(logList);
    if (!logLoading && logEntries.length === 0) {
      logList.appendChild(
        createElement("p", "py-4 text-center text-xs text-slate-400", "没有匹配的日志记录"),
      );
      return;
    }
    for (const entry of logEntries) {
      const card = createElement(
        "div",
        "flex flex-col gap-1 rounded border border-slate-200 bg-slate-50/70 px-3 py-2",
      );
      const row = createElement("div", "flex flex-wrap items-center gap-2 text-[11px]");
      row.appendChild(createElement("span", "text-slate-500", entry.time));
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
          "rounded bg-slate-200 px-1.5 py-0.5 text-[10px] text-slate-600",
          logTypeText(entry.log_type),
        ),
      );
      if (entry.event !== null && entry.event.length > 0) {
        row.appendChild(createElement("span", "font-medium text-slate-800", entry.event));
      }
      if (entry.result !== null && entry.result.length > 0) {
        row.appendChild(createElement("span", "text-slate-600", entry.result));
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
          "ml-auto rounded border border-sky-300 px-1.5 py-0.5 text-[10px] text-sky-700 hover:bg-sky-50",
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
          "ml-auto rounded border border-rose-300 px-1.5 py-0.5 text-[10px] text-rose-600 hover:bg-rose-50",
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
        card.appendChild(createElement("p", "break-all text-[11px] text-slate-600", entry.message));
      }
      const details = createElement("details", "text-[11px] text-slate-500");
      details.appendChild(createElement("summary", "cursor-pointer select-none", "详情"));
      const pre = createElement(
        "pre",
        "mt-1 overflow-x-auto rounded bg-slate-100 p-2 text-[10px] text-slate-700",
      );
      pre.textContent = JSON.stringify(entry.raw, null, 2);
      details.appendChild(pre);
      card.appendChild(details);
      logList.appendChild(card);
    }
  }

  async function loadLogs(reset: boolean): Promise<void> {
    if (logLoading) {
      return;
    }
    logLoading = true;
    if (reset) {
      setLogNotice(null);
      exportInfo.textContent = "";
      cleanupInfo.textContent = "";
    }
    renderLogChrome();
    try {
      const offset = reset ? 0 : logEntries.length;
      const result = await api.queryLogs({
        ...currentLogFilter(),
        offset,
        limit: LOG_PAGE_SIZE,
      });
      logEntries = reset ? result.entries : logEntries.concat(result.entries);
      logHasMore = result.has_more;
    } catch (error) {
      setLogNotice(errorMessage(error));
    } finally {
      logLoading = false;
      renderLogs();
      renderLogChrome();
    }
  }

  async function exportLogs(): Promise<void> {
    try {
      const result = await api.exportLogs(currentLogFilter());
      const displayPath = showFullPath ? result.path : basename(result.path);
      exportInfo.textContent = `已导出 ${result.count} 条（${formatBytes(result.bytes)}）：${displayPath}`;
      setLogNotice(null);
    } catch (error) {
      setLogNotice(errorMessage(error));
    }
  }

  async function cleanupLogs(): Promise<void> {
    const fromDate = fromDateInput.value.trim();
    const toDate = toDateInput.value.trim();
    if (fromDate.length === 0 && toDate.length === 0) {
      setLogNotice("请至少选择起始日期或结束日期");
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
      cleanupInfo.textContent = `已删除 ${result.deleted_files} 个日志文件，释放 ${formatBytes(result.freed_bytes)}`;
      setLogNotice(null);
      await loadLogs(true);
    } catch (error) {
      setLogNotice(errorMessage(error));
    }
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
      cacheTotalText.textContent = "缓存总计";
      cacheRootText.textContent = "点击“刷新缓存”读取缓存占用";
      return;
    }
    cacheTotalText.textContent = `缓存总计 ${formatBytes(cacheReport.total_bytes)} · ${cacheReport.sessions.length} 个导入会话`;
    cacheRootText.textContent = cacheReport.cache_root;
    if (cacheReport.sessions.length === 0) {
      cacheList.appendChild(createElement("p", "text-xs text-slate-400", "缓存区里没有导入会话"));
      return;
    }
    for (const session of cacheReport.sessions) {
      const card = createElement(
        "div",
        "flex flex-col gap-1.5 rounded border border-slate-200 bg-slate-50/70 p-3",
      );
      const top = createElement("div", "flex flex-wrap items-center justify-between gap-2");
      const titleBox = createElement("div", "flex min-w-0 flex-col gap-0.5");
      titleBox.appendChild(
        createElement("span", "truncate text-xs font-medium text-slate-800", session.source_name),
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
          "rounded bg-slate-200 px-1.5 py-0.5 text-[10px] text-slate-600",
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
        card.appendChild(createElement("p", "break-all text-[11px] text-rose-600", session.error));
      }
      if (session.imports.length > 0) {
        const historyBox = createElement("div", "flex flex-col gap-0.5");
        historyBox.appendChild(createElement("span", "text-[10px] text-slate-500", "导入历史"));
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
          SECONDARY_BUTTON_CLASS,
          session.status === "imported" ? "二次导入" : "导入",
        );
        reimportButton.type = "button";
        reimportButton.addEventListener("click", () => {
          void reimportSession(session);
        });
        actions.appendChild(reimportButton);
      }
      const cleanButton = createElement("button", DANGER_BUTTON_CLASS, "清理此会话");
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
      setCacheNotice("请先登记并打开一个目标工作区，再二次导入");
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
      hooks.onWorkspacesChanged();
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

  restoreRadio.addEventListener("change", () => {
    void saveSettings();
  });
  controlRadio.addEventListener("change", () => {
    void saveSettings();
  });
  batchCheckbox.addEventListener("change", () => {
    void saveSettings();
  });
  chooseWorkspaceButton.addEventListener("click", () => {
    void pickWorkspaceDirectory();
  });
  registerWorkspaceButton.addEventListener("click", () => {
    void registerWorkspace();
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
    renderWorkspaceManager();
    refreshWorkspaceOptions();
    try {
      settings = await api.getSettings();
      applySettingsToControls();
    } catch (error) {
      startupNotice.textContent = errorMessage(error);
    }
    await Promise.all([loadLogs(true), loadCache()]);
  }

  applySettingsToControls();
  renderWorkspaceManager();
  refreshWorkspaceOptions();
  renderLogChrome();
  renderLogs();
  renderCache();

  return { element: root, refresh };
}
