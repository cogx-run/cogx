// 控制中心工作区页：插件管理、数据管理、残留数据全部从上到下依次排开。

import type { PluginDataView } from "@shared/types/PluginDataView";
import type { PluginView } from "@shared/types/PluginView";
import type { ResidualEntryView } from "@shared/types/ResidualEntryView";
import type { ResidualReportView } from "@shared/types/ResidualReportView";
import type { WorkspaceDataView } from "@shared/types/WorkspaceDataView";
import type { WorkspaceView } from "@shared/types/WorkspaceView";
import type { JsonValue } from "@shared/types/serde_json/JsonValue";
import type { HostClient } from "@src/api/client";
import { errorMessage } from "@src/api/error";
import { createImportPanel } from "@src/control/import-panel";
import { createPermissionEditor } from "@src/control/permission-editor";
import { collectPluginSources, filterPlugins } from "@src/control/plugin-filter";
import type { EnabledFilter } from "@src/control/plugin-filter";
import { clearElement, createElement } from "@src/ui/dom";
import { formatBytes, formatTime } from "@src/ui/format";

export interface WorkspacePanelHooks {
  getWorkspace(): WorkspaceView | null;
  onWorkspacesChanged(): Promise<void>;
}

export interface WorkspacePanel {
  element: HTMLElement;
  refresh(): Promise<void>;
  handlePush(event: string, data: JsonValue): boolean;
}

const CARD_CLASS = "flex flex-col gap-3 rounded-lg border border-slate-200 bg-white p-4 shadow-sm";
const INPUT_CLASS =
  "rounded border border-slate-300 bg-white px-2 py-1 text-xs text-slate-900 placeholder:text-slate-400 focus:border-sky-500 focus:outline-none";
const SECONDARY_BUTTON_CLASS =
  "rounded border border-slate-300 bg-white px-2 py-1 text-xs text-slate-700 hover:border-sky-500 hover:text-sky-700";
const DANGER_BUTTON_CLASS =
  "rounded border border-rose-300 bg-white px-2 py-1 text-xs text-rose-600 hover:bg-rose-50";

// 启动阶段中文名。
function phaseText(phase: string): string {
  if (phase === "token_ready") {
    return "令牌就绪";
  }
  if (phase === "cogx_api_ready") {
    return "API 就绪";
  }
  if (phase === "page_ready") {
    return "页面就绪";
  }
  return phase;
}

/// 创建工作区管理面板。
export function createWorkspacePanel(
  client: HostClient,
  hooks: WorkspacePanelHooks,
): WorkspacePanel {
  const { api } = client;
  let plugins: PluginView[] = [];
  let dataReport: WorkspaceDataView | null = null;
  let residualReport: ResidualReportView | null = null;
  let searchText = "";
  let sourceFilter = "all";
  let enabledFilter: EnabledFilter = "all";
  let loading = false;
  let refreshQueued = false;

  const root = createElement("section", "flex flex-col gap-5");
  const noticeBox = createElement(
    "div",
    "hidden rounded border border-amber-300 bg-amber-50 px-3 py-2 text-xs text-amber-700",
  );
  root.appendChild(noticeBox);

  // ===== 插件管理 =====
  const pluginCard = createElement("div", CARD_CLASS);
  const pluginHeader = createElement("div", "flex flex-wrap items-center justify-between gap-2");
  const pluginTitleBox = createElement("div", "flex flex-col gap-0.5");
  const headerTitle = createElement("h2", "text-sm font-semibold text-slate-900", "插件管理");
  const headerMeta = createElement("p", "text-xs text-slate-500", "请选择工作区");
  pluginTitleBox.appendChild(headerTitle);
  pluginTitleBox.appendChild(headerMeta);
  const refreshButton = createElement("button", SECONDARY_BUTTON_CLASS, "刷新全部数据");
  refreshButton.type = "button";
  pluginHeader.appendChild(pluginTitleBox);
  pluginHeader.appendChild(refreshButton);
  pluginCard.appendChild(pluginHeader);

  const pluginFilterRow = createElement("div", "flex flex-wrap items-center gap-2");
  const searchInput = createElement("input", `${INPUT_CLASS} w-64`);
  searchInput.placeholder = "搜索名称、标识或插件名";
  const sourceSelect = createElement("select", INPUT_CLASS);
  const enabledSelect = createElement("select", INPUT_CLASS);
  for (const option of [
    { value: "all", text: "全部状态" },
    { value: "enabled", text: "已启用" },
    { value: "disabled", text: "已禁用" },
  ]) {
    const element = createElement("option", "", option.text);
    element.value = option.value;
    enabledSelect.appendChild(element);
  }
  const pluginCountText = createElement("span", "text-[11px] text-slate-500");
  pluginFilterRow.appendChild(searchInput);
  pluginFilterRow.appendChild(sourceSelect);
  pluginFilterRow.appendChild(enabledSelect);
  pluginFilterRow.appendChild(pluginCountText);
  pluginCard.appendChild(pluginFilterRow);

  const importPanel = createImportPanel(client, {
    getWorkspaceId: () => {
      const workspace = hooks.getWorkspace();
      if (workspace === null || !workspace.open) {
        return null;
      }
      return workspace.workspace_id;
    },
    onImported: async () => {
      await refresh();
    },
  });
  pluginCard.appendChild(importPanel.element);
  const pluginList = createElement("div", "flex flex-col gap-2");
  pluginCard.appendChild(pluginList);
  root.appendChild(pluginCard);

  // ===== 数据管理 =====
  const dataCard = createElement("div", CARD_CLASS);
  dataCard.appendChild(createElement("h2", "text-sm font-semibold text-slate-900", "数据管理"));
  const dataSummaryCard = createElement(
    "div",
    "flex flex-wrap items-center justify-between gap-3 rounded border border-slate-200 bg-slate-50/70 p-3",
  );
  const dataSummaryBox = createElement("div", "flex flex-col gap-1");
  const dataTotals = createElement("p", "text-xs text-slate-800", "暂无占用数据");
  const dataMemory = createElement("p", "text-[11px] text-slate-500", "CogX 自身内存：—");
  const dataCollected = createElement(
    "p",
    "text-[10px] text-slate-500",
    "占用快照采集后写入 usage 日志",
  );
  dataSummaryBox.appendChild(dataTotals);
  dataSummaryBox.appendChild(dataMemory);
  dataSummaryBox.appendChild(dataCollected);
  const refreshDataButton = createElement("button", SECONDARY_BUTTON_CLASS, "刷新指标");
  refreshDataButton.type = "button";
  dataSummaryCard.appendChild(dataSummaryBox);
  dataSummaryCard.appendChild(refreshDataButton);
  dataCard.appendChild(dataSummaryCard);
  const dataList = createElement("div", "flex flex-col gap-2");
  dataCard.appendChild(dataList);
  root.appendChild(dataCard);

  // ===== 残留数据 =====
  const residualCard = createElement("div", CARD_CLASS);
  residualCard.appendChild(createElement("h2", "text-sm font-semibold text-slate-900", "残留数据"));
  const residualSummaryCard = createElement(
    "div",
    "flex flex-wrap items-center justify-between gap-3 rounded border border-slate-200 bg-slate-50/70 p-3",
  );
  const residualTotalText = createElement("p", "text-xs text-slate-800", "暂无残留数据");
  const cleanupAllButton = createElement("button", DANGER_BUTTON_CLASS, "一键清理全部残留");
  cleanupAllButton.type = "button";
  residualSummaryCard.appendChild(residualTotalText);
  residualSummaryCard.appendChild(cleanupAllButton);
  residualCard.appendChild(residualSummaryCard);
  const residualList = createElement("div", "flex flex-col gap-2");
  residualCard.appendChild(residualList);
  root.appendChild(residualCard);

  function setNotice(message: string | null): void {
    if (message === null || message.length === 0) {
      noticeBox.className = "hidden";
      noticeBox.textContent = "";
      return;
    }
    noticeBox.className =
      "rounded border border-amber-300 bg-amber-50 px-3 py-2 text-xs text-amber-700";
    noticeBox.textContent = message;
  }

  function currentWorkspace(): WorkspaceView | null {
    const workspace = hooks.getWorkspace();
    if (workspace === null || !workspace.open) {
      return null;
    }
    return workspace;
  }

  function renderHeader(): void {
    const workspace = hooks.getWorkspace();
    if (workspace === null) {
      headerTitle.textContent = "插件管理";
      headerMeta.textContent = "请选择或登记工作区";
      return;
    }
    const openText = workspace.open ? "已打开" : "未打开";
    headerTitle.textContent = `${workspace.name}（${workspace.workspace_id}）`;
    headerMeta.textContent = `${workspace.path} · ${openText}`;
  }

  function dataMap(): Map<string, PluginDataView> {
    const map = new Map<string, PluginDataView>();
    if (dataReport === null) {
      return map;
    }
    for (const plugin of dataReport.plugins) {
      map.set(plugin.plugin_id, plugin);
    }
    return map;
  }

  function renderSourceOptions(): void {
    const sources = collectPluginSources(plugins);
    const current = sourceFilter;
    clearElement(sourceSelect);
    const allOption = createElement("option", "", "全部来源");
    allOption.value = "all";
    sourceSelect.appendChild(allOption);
    for (const source of sources) {
      const option = createElement("option", "", source);
      option.value = source;
      sourceSelect.appendChild(option);
    }
    if (current === "all" || sources.includes(current)) {
      sourceSelect.value = current;
    } else {
      sourceFilter = "all";
      sourceSelect.value = "all";
    }
  }

  function renderPluginList(): void {
    renderSourceOptions();
    clearElement(pluginList);
    const workspace = hooks.getWorkspace();
    if (workspace === null || !workspace.open) {
      pluginCountText.textContent = "";
      pluginList.appendChild(
        createElement(
          "p",
          "text-xs text-slate-400",
          "请先选择并打开工作区，再管理插件与导入源码。",
        ),
      );
      return;
    }
    if (plugins.length === 0) {
      pluginCountText.textContent = "0 个插件";
      pluginList.appendChild(
        createElement("p", "text-xs text-slate-400", "该工作区没有发现插件目录。"),
      );
      return;
    }
    const filtered = filterPlugins(plugins, {
      search: searchText,
      source: sourceFilter,
      enabled: enabledFilter,
    });
    pluginCountText.textContent = `显示 ${filtered.length} / ${plugins.length} 个插件`;
    if (filtered.length === 0) {
      pluginList.appendChild(
        createElement("p", "text-xs text-slate-400", "没有匹配搜索条件的插件"),
      );
      return;
    }
    const stats = dataMap();
    for (const plugin of filtered) {
      pluginList.appendChild(renderPluginCard(plugin, workspace, stats.get(plugin.plugin_id)));
    }
  }

  async function runAction(
    operation: () => Promise<void>,
    refreshWorkspaces = false,
  ): Promise<void> {
    setNotice(null);
    try {
      await operation();
      if (refreshWorkspaces) {
        await hooks.onWorkspacesChanged();
      } else {
        await refresh();
      }
    } catch (error) {
      setNotice(errorMessage(error));
    }
  }

  function pluginActionButton(
    label: string,
    handler: () => Promise<void>,
    tone: "normal" | "danger" = "normal",
    refreshWorkspaces = false,
  ): HTMLButtonElement {
    const button = createElement(
      "button",
      tone === "danger" ? DANGER_BUTTON_CLASS : SECONDARY_BUTTON_CLASS,
      label,
    );
    button.type = "button";
    button.addEventListener("click", () => {
      void runAction(handler, refreshWorkspaces);
    });
    return button;
  }

  function renderPluginCard(
    plugin: PluginView,
    workspace: WorkspaceView,
    stats: PluginDataView | undefined,
  ): HTMLElement {
    const card = createElement(
      "div",
      "flex flex-col gap-1 rounded border border-slate-200 bg-slate-50/70 p-3",
    );
    const top = createElement("div", "flex items-center justify-between gap-2");
    const nameBox = createElement("div", "min-w-0");
    nameBox.appendChild(
      createElement("p", "truncate text-xs font-medium text-slate-900", plugin.title),
    );
    nameBox.appendChild(
      createElement(
        "p",
        "truncate text-[11px] text-slate-500",
        `${plugin.plugin_id} · v${plugin.version} · ${plugin.source}`,
      ),
    );
    top.appendChild(nameBox);
    const badges = createElement("div", "flex shrink-0 items-center gap-1");
    const tags: Array<{ text: string; className: string }> = [];
    if (!plugin.installed) {
      tags.push({ text: "本机没有代码", className: "bg-slate-200 text-slate-600" });
    }
    tags.push(
      plugin.favorited
        ? { text: "已收藏", className: "bg-sky-100 text-sky-700" }
        : { text: "未收藏", className: "bg-slate-200 text-slate-600" },
    );
    tags.push(
      plugin.enabled
        ? { text: "已启用", className: "bg-emerald-100 text-emerald-700" }
        : { text: "已禁用", className: "bg-slate-200 text-slate-600" },
    );
    if (plugin.running) {
      tags.push({ text: "运行中", className: "bg-amber-100 text-amber-700" });
    }
    for (const tag of tags) {
      badges.appendChild(
        createElement("span", `rounded px-1.5 py-0.5 text-[10px] ${tag.className}`, tag.text),
      );
    }
    top.appendChild(badges);
    card.appendChild(top);
    if (plugin.description.length > 0) {
      card.appendChild(createElement("p", "text-xs text-slate-600", plugin.description));
    }
    if (stats !== undefined) {
      const lastWrite =
        stats.last_write_at === null ? "" : ` · 最后写入 ${formatTime(stats.last_write_at)}`;
      card.appendChild(
        createElement(
          "p",
          "text-[11px] text-slate-500",
          `代码 ${formatBytes(stats.code_bytes)} · 数据 ${formatBytes(stats.data_bytes)} / 配额 ${formatBytes(stats.quota_bytes)}${lastWrite}`,
        ),
      );
    }
    if (!plugin.installed) {
      return card;
    }
    if (plugin.favorited) {
      const reloadLabel = createElement(
        "label",
        "flex items-center gap-1.5 text-[11px] text-slate-600",
      );
      const reloadCheckbox = createElement("input");
      reloadCheckbox.type = "checkbox";
      reloadCheckbox.checked = plugin.auto_reload;
      reloadCheckbox.title = "监听该插件目录，编辑器保存后自动刷新页面；不改变授权，默认关闭";
      reloadCheckbox.addEventListener("change", () => {
        const next = reloadCheckbox.checked;
        void runAction(async () => {
          await api.setPluginAutoReload(workspace.workspace_id, plugin.plugin_id, next);
          setNotice(`已${next ? "开启" : "关闭"} ${plugin.title} 代码变动自动重载`);
        });
      });
      reloadLabel.appendChild(reloadCheckbox);
      reloadLabel.appendChild(document.createTextNode("代码变动后自动重载"));
      card.appendChild(reloadLabel);
    }
    const actions = createElement("div", "mt-1 flex flex-wrap items-center gap-1.5");
    actions.appendChild(
      pluginActionButton(plugin.favorited ? "取消收藏" : "收藏", async () => {
        await api.setPluginFavorite(workspace.workspace_id, plugin.plugin_id, !plugin.favorited);
      }),
    );
    if (plugin.favorited) {
      actions.appendChild(
        pluginActionButton(plugin.enabled ? "禁用" : "启用", async () => {
          await api.setPluginEnabled(workspace.workspace_id, plugin.plugin_id, !plugin.enabled);
        }),
      );
    }
    if (!plugin.favorited || !plugin.enabled) {
      actions.appendChild(
        pluginActionButton(
          "启用并打开",
          async () => {
            if (!plugin.favorited) {
              await api.setPluginFavorite(workspace.workspace_id, plugin.plugin_id, true);
            }
            if (!plugin.enabled) {
              await api.setPluginEnabled(workspace.workspace_id, plugin.plugin_id, true);
            }
            if (!workspace.open) {
              await api.openWorkspace(workspace.workspace_id);
            }
            await api.openPlugin(workspace.workspace_id, plugin.plugin_id);
          },
          "normal",
          !workspace.open,
        ),
      );
    }
    if (plugin.running) {
      actions.appendChild(
        pluginActionButton(
          "关闭",
          async () => {
            await api.closePlugin(workspace.workspace_id, plugin.plugin_id);
          },
          "danger",
        ),
      );
    } else if (plugin.enabled) {
      actions.appendChild(
        pluginActionButton(
          "打开",
          async () => {
            if (!workspace.open) {
              await api.openWorkspace(workspace.workspace_id);
            }
            await api.openPlugin(workspace.workspace_id, plugin.plugin_id);
          },
          "normal",
          !workspace.open,
        ),
      );
    }
    card.appendChild(actions);
    card.appendChild(createPermissionEditor(api, workspace.workspace_id, plugin.plugin_id));
    return card;
  }

  function renderDataSection(): void {
    clearElement(dataList);
    const workspace = hooks.getWorkspace();
    if (workspace === null || !workspace.open) {
      dataTotals.textContent = "请先选择并打开工作区";
      dataMemory.textContent = "CogX 自身内存：—";
      dataCollected.textContent = "占用快照采集后写入 usage 日志";
      return;
    }
    if (dataReport === null) {
      dataTotals.textContent = "暂无占用数据，点击“刷新指标”采集";
      dataMemory.textContent = "CogX 自身内存：—";
      dataCollected.textContent = "占用快照采集后写入 usage 日志";
      return;
    }
    dataTotals.textContent = `代码占用 ${formatBytes(dataReport.total_code_bytes)} · 数据占用 ${formatBytes(dataReport.total_data_bytes)} · ${dataReport.plugins.length} 个插件`;
    dataMemory.textContent =
      dataReport.cogx_memory_bytes === null
        ? "CogX 自身内存：—（本平台暂不提供）"
        : `CogX 自身内存：${formatBytes(dataReport.cogx_memory_bytes)}（仅界面展示，不落盘）`;
    dataCollected.textContent = `采集时间 ${formatTime(dataReport.collected_at)} · 占用快照已写入 usage 日志`;
    if (dataReport.plugins.length === 0) {
      dataList.appendChild(
        createElement("p", "text-xs text-slate-400", "该工作区没有可统计的插件"),
      );
      return;
    }
    for (const plugin of dataReport.plugins) {
      dataList.appendChild(renderDataCard(plugin, workspace, dataReport));
    }
  }

  function renderDataCard(
    plugin: PluginDataView,
    workspace: WorkspaceView,
    report: WorkspaceDataView,
  ): HTMLElement {
    const card = createElement(
      "div",
      "flex flex-col gap-1.5 rounded border border-slate-200 bg-slate-50/70 p-3",
    );
    const top = createElement("div", "flex flex-wrap items-center justify-between gap-2");
    const titleBox = createElement("div", "flex min-w-0 flex-col gap-0.5");
    titleBox.appendChild(
      createElement("span", "truncate text-xs font-medium text-slate-900", plugin.title),
    );
    titleBox.appendChild(createElement("span", "text-[10px] text-slate-500", plugin.plugin_id));
    top.appendChild(titleBox);
    const percent =
      plugin.quota_bytes > 0
        ? Math.min(100, (plugin.data_bytes / plugin.quota_bytes) * 100).toFixed(1)
        : "0.0";
    top.appendChild(
      createElement(
        "span",
        "rounded bg-slate-200 px-1.5 py-0.5 text-[10px] text-slate-600",
        `配额已用 ${percent}%`,
      ),
    );
    card.appendChild(top);
    const grid = createElement("div", "grid grid-cols-2 gap-1 text-[11px] text-slate-600");
    grid.appendChild(createElement("span", "", `代码占用：${formatBytes(plugin.code_bytes)}`));
    grid.appendChild(
      createElement(
        "span",
        "",
        `数据占用：${formatBytes(plugin.data_bytes)} / ${formatBytes(plugin.quota_bytes)}`,
      ),
    );
    grid.appendChild(createElement("span", "", `最近写入：${formatTime(plugin.last_write_at)}`));
    grid.appendChild(
      createElement(
        "span",
        "",
        plugin.memory_bytes === null
          ? "内存估算：—（本平台不提供按实例估算）"
          : `内存估算：${formatBytes(plugin.memory_bytes)}`,
      ),
    );
    card.appendChild(grid);

    if (plugin.startup_phases.length === 0) {
      card.appendChild(createElement("p", "text-[10px] text-slate-500", "暂无启动耗时记录"));
    } else {
      const phasesRow = createElement("div", "flex flex-wrap items-center gap-1");
      phasesRow.appendChild(createElement("span", "text-[10px] text-slate-500", "最近启动："));
      for (const phase of plugin.startup_phases) {
        let tone = "bg-slate-200 text-slate-700";
        if (phase.level.toLowerCase() === "error") {
          tone = "bg-rose-100 text-rose-700";
        } else if (phase.level.toLowerCase() === "warn") {
          tone = "bg-amber-100 text-amber-700";
        }
        const chip = createElement(
          "span",
          `rounded px-1.5 py-0.5 text-[10px] ${tone}`,
          `${phaseText(phase.phase)} ${phase.elapsed_ms} ms`,
        );
        if (phase.message !== null && phase.message.length > 0) {
          chip.title = phase.message;
        }
        phasesRow.appendChild(chip);
      }
      card.appendChild(phasesRow);
    }

    const actions = createElement("div", "flex flex-wrap items-center gap-1.5");
    const resetButton = createElement("button", DANGER_BUTTON_CLASS, "重置数据");
    resetButton.type = "button";
    resetButton.addEventListener("click", () => {
      if (
        !window.confirm(
          `确定清空 ${plugin.title} 的数据吗？将删除 ${formatBytes(plugin.data_bytes)}，运行中的实例会先关闭。`,
        )
      ) {
        return;
      }
      void runAction(async () => {
        const freed = await api.deletePluginStorage(workspace.workspace_id, plugin.plugin_id);
        setNotice(`已重置 ${plugin.title} 数据，释放 ${formatBytes(freed)}`);
      });
    });
    actions.appendChild(resetButton);
    actions.appendChild(
      createElement(
        "span",
        "text-[10px] text-slate-500",
        `本次采集于 ${formatTime(report.collected_at)}`,
      ),
    );
    card.appendChild(actions);
    return card;
  }

  function residualTag(text: string, className = "bg-slate-200 text-slate-600"): HTMLElement {
    return createElement("span", `rounded px-1.5 py-0.5 text-[10px] ${className}`, text);
  }

  function renderResidualSection(): void {
    clearElement(residualList);
    const workspace = hooks.getWorkspace();
    if (workspace === null || !workspace.open) {
      residualTotalText.textContent = "请先选择并打开工作区";
      cleanupAllButton.disabled = true;
      return;
    }
    if (residualReport === null) {
      residualTotalText.textContent = "暂无残留数据";
      cleanupAllButton.disabled = true;
      return;
    }
    residualTotalText.textContent = `待清理残留 ${formatBytes(residualReport.total_bytes)} · ${residualReport.entries.length} 个插件`;
    cleanupAllButton.disabled = residualReport.entries.length === 0;
    if (residualReport.entries.length === 0) {
      residualList.appendChild(
        createElement("p", "text-xs text-slate-400", "没有待清理的残留数据"),
      );
      return;
    }
    for (const entry of residualReport.entries) {
      residualList.appendChild(renderResidualCard(entry, workspace));
    }
  }

  function renderResidualCard(entry: ResidualEntryView, workspace: WorkspaceView): HTMLElement {
    const card = createElement(
      "div",
      "flex flex-col gap-1.5 rounded border border-slate-200 bg-slate-50/70 p-3",
    );
    const top = createElement("div", "flex flex-wrap items-center justify-between gap-2");
    const titleBox = createElement("div", "flex min-w-0 flex-col gap-0.5");
    titleBox.appendChild(
      createElement("span", "truncate text-xs font-medium text-slate-900", entry.plugin_id),
    );
    const tags = createElement("div", "flex flex-wrap items-center gap-1");
    if (entry.has_code) {
      tags.appendChild(residualTag("本机有代码"));
    } else {
      tags.appendChild(residualTag("待安装插件", "bg-amber-100 text-amber-700"));
    }
    if (entry.has_storage) {
      tags.appendChild(residualTag("插件数据", "bg-sky-100 text-sky-700"));
    }
    if (entry.has_auth) {
      tags.appendChild(residualTag("授权记录", "bg-purple-100 text-purple-700"));
    }
    if (entry.has_config) {
      tags.appendChild(residualTag("配置文件", "bg-emerald-100 text-emerald-700"));
    }
    if (entry.has_backups) {
      tags.appendChild(residualTag("备份"));
    }
    titleBox.appendChild(tags);
    top.appendChild(titleBox);
    top.appendChild(
      createElement(
        "span",
        "text-[11px] text-slate-500",
        `残留合计 ${formatBytes(entry.size_bytes)}`,
      ),
    );
    card.appendChild(top);

    const actions = createElement("div", "flex flex-wrap items-center gap-1.5");
    if (entry.has_config) {
      const button = createElement("button", SECONDARY_BUTTON_CLASS, "重置配置");
      button.type = "button";
      button.addEventListener("click", () => {
        if (
          !window.confirm(
            `确定删除 ${entry.plugin_id} 的配置文件吗？该插件残留合计 ${formatBytes(entry.size_bytes)}。`,
          )
        ) {
          return;
        }
        void runAction(async () => {
          const freed = await api.resetPluginConfig(workspace.workspace_id, entry.plugin_id);
          setNotice(`已重置配置，释放 ${formatBytes(freed)}`);
        });
      });
      actions.appendChild(button);
    }
    if (entry.has_storage) {
      const button = createElement("button", DANGER_BUTTON_CLASS, "删除数据");
      button.type = "button";
      button.addEventListener("click", () => {
        if (
          !window.confirm(
            `确定删除 ${entry.plugin_id} 的数据吗？该插件残留合计 ${formatBytes(entry.size_bytes)}。`,
          )
        ) {
          return;
        }
        void runAction(async () => {
          const freed = await api.deletePluginStorage(workspace.workspace_id, entry.plugin_id);
          setNotice(`已删除数据，释放 ${formatBytes(freed)}`);
        });
      });
      actions.appendChild(button);
    }
    if (entry.has_auth) {
      const button = createElement("button", DANGER_BUTTON_CLASS, "清除授权");
      button.type = "button";
      button.addEventListener("click", () => {
        if (
          !window.confirm(
            `确定清除 ${entry.plugin_id} 的授权记录吗？该插件残留合计 ${formatBytes(entry.size_bytes)}。`,
          )
        ) {
          return;
        }
        void runAction(async () => {
          const freed = await api.clearPluginAuth(workspace.workspace_id, entry.plugin_id);
          setNotice(`已清除授权，释放 ${formatBytes(freed)}`);
        });
      });
      actions.appendChild(button);
    }
    if (actions.childElementCount > 0) {
      card.appendChild(actions);
    }
    return card;
  }

  async function cleanupAllResiduals(): Promise<void> {
    const workspace = currentWorkspace();
    if (workspace === null || residualReport === null) {
      return;
    }
    if (residualReport.entries.length === 0) {
      return;
    }
    if (
      !window.confirm(
        `确定一键清理全部残留数据吗？将释放 ${formatBytes(residualReport.total_bytes)}，涉及 ${residualReport.entries.length} 个未收藏插件。`,
      )
    ) {
      return;
    }
    await runAction(async () => {
      const result = await api.cleanupResiduals(workspace.workspace_id);
      setNotice(
        `已清理 ${result.plugin_count} 个插件的残留，释放 ${formatBytes(result.freed_bytes)}`,
      );
    });
  }

  async function refresh(): Promise<void> {
    renderHeader();
    renderSourceOptions();
    const workspace = hooks.getWorkspace();
    if (workspace === null || !workspace.open) {
      plugins = [];
      dataReport = null;
      residualReport = null;
      renderSourceOptions();
      renderPluginList();
      renderDataSection();
      renderResidualSection();
      importPanel.refresh();
      return;
    }
    if (loading) {
      refreshQueued = true;
      return;
    }
    loading = true;
    try {
      const [pluginList, report, residuals] = await Promise.all([
        api.listPlugins(workspace.workspace_id),
        api.getWorkspaceDataReport(workspace.workspace_id),
        api.listResiduals(workspace.workspace_id),
      ]);
      plugins = pluginList;
      dataReport = report;
      residualReport = residuals;
    } catch (error) {
      setNotice(errorMessage(error));
    } finally {
      loading = false;
      renderPluginList();
      renderDataSection();
      renderResidualSection();
      importPanel.refresh();
      if (refreshQueued) {
        refreshQueued = false;
        void refresh();
      }
    }
  }

  function handlePush(event: string, data: JsonValue): boolean {
    if (importPanel.handlePush(event, data)) {
      return true;
    }
    if (event !== "plugins-changed") {
      return false;
    }
    let changedWorkspace: string | null = null;
    if (typeof data === "object" && data !== null && !Array.isArray(data)) {
      const value = data["workspace_id"];
      if (typeof value === "string") {
        changedWorkspace = value;
      }
    }
    const workspace = hooks.getWorkspace();
    if (
      changedWorkspace === null ||
      workspace === null ||
      changedWorkspace === workspace.workspace_id
    ) {
      void refresh();
    }
    return true;
  }

  refreshButton.addEventListener("click", () => {
    void refresh();
  });
  searchInput.addEventListener("input", () => {
    searchText = searchInput.value;
    renderPluginList();
  });
  sourceSelect.addEventListener("change", () => {
    sourceFilter = sourceSelect.value;
    renderPluginList();
  });
  enabledSelect.addEventListener("change", () => {
    enabledFilter = enabledSelect.value as EnabledFilter;
    renderPluginList();
  });
  refreshDataButton.addEventListener("click", () => {
    void refresh();
  });
  cleanupAllButton.addEventListener("click", () => {
    void cleanupAllResiduals();
  });

  renderHeader();
  renderSourceOptions();
  renderPluginList();
  renderDataSection();
  renderResidualSection();

  return { element: root, refresh, handlePush };
}
