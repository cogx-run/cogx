// 控制中心页面：左侧工作区列表与登记表单，右侧插件列表（收藏/启用/打开/关闭）。

import type { PluginView } from "@shared/types/PluginView";
import type { WorkspaceView } from "@shared/types/WorkspaceView";
import type { JsonValue } from "@shared/types/serde_json/JsonValue";
import type { HostClient } from "@src/api/client";
import { errorMessage } from "@src/api/error";
import { createImportPanel } from "@src/control/import-panel";
import { createPermissionEditor } from "@src/control/permission-editor";
import { clearElement, createElement } from "@src/ui/dom";

interface ControlState {
  workspaces: WorkspaceView[];
  selectedId: string | null;
  plugins: PluginView[];
  notice: string | null;
}

// 挂载控制中心界面并接入宿主推送刷新。
export function mountControlPage(client: HostClient, root: HTMLElement): void {
  const { api, transport } = client;
  const state: ControlState = {
    workspaces: [],
    selectedId: null,
    plugins: [],
    notice: null,
  };

  root.className = "flex h-screen w-screen bg-slate-950 text-sm text-slate-100";
  clearElement(root);

  const sidebar = createElement(
    "aside",
    "flex w-80 shrink-0 flex-col gap-4 overflow-y-auto border-r border-slate-800 p-4",
  );
  const title = createElement("h1", "text-lg font-semibold", "CogX 控制中心");
  sidebar.appendChild(title);
  sidebar.appendChild(createElement("p", "text-xs text-slate-400", "选择工作区并管理插件启停"));

  const workspaceTitle = createElement("h2", "text-xs font-medium text-slate-400", "工作区");
  sidebar.appendChild(workspaceTitle);
  const workspaceList = createElement("div", "flex flex-col gap-2");
  sidebar.appendChild(workspaceList);

  const form = createElement(
    "form",
    "mt-2 flex flex-col gap-2 rounded border border-slate-800 p-3",
  );
  form.appendChild(createElement("h2", "text-xs font-medium text-slate-400", "登记工作区"));
  const pathInput = createElement(
    "input",
    "w-full rounded border border-slate-700 bg-slate-900 px-2 py-1 text-xs",
  );
  pathInput.placeholder = "工作区目录绝对路径";
  form.appendChild(pathInput);
  const nameInput = createElement(
    "input",
    "w-full rounded border border-slate-700 bg-slate-900 px-2 py-1 text-xs",
  );
  nameInput.placeholder = "名称（可选）";
  form.appendChild(nameInput);
  const startupLabel = createElement("label", "flex items-center gap-2 text-xs text-slate-300");
  const startupCheckbox = createElement("input");
  startupCheckbox.type = "checkbox";
  startupLabel.appendChild(startupCheckbox);
  startupLabel.appendChild(document.createTextNode("随 CogX 启动打开"));
  form.appendChild(startupLabel);
  const registerButton = createElement(
    "button",
    "rounded bg-sky-600 px-3 py-1.5 text-xs font-medium hover:bg-sky-500",
    "登记并打开",
  );
  registerButton.type = "submit";
  form.appendChild(registerButton);
  sidebar.appendChild(form);

  const main = createElement("main", "flex min-w-0 flex-1 flex-col gap-4 overflow-y-auto p-6");
  const header = createElement("header", "flex flex-col gap-1");
  const headerTitle = createElement("h2", "text-base font-semibold", "插件列表");
  const headerMeta = createElement("p", "text-xs text-slate-400", "请选择左侧工作区");
  header.appendChild(headerTitle);
  header.appendChild(headerMeta);
  main.appendChild(header);
  const notice = createElement(
    "div",
    "hidden rounded border border-amber-700 bg-amber-950/60 px-3 py-2 text-xs text-amber-200",
  );
  main.appendChild(notice);
  const importPanel = createImportPanel(client, {
    getWorkspaceId: () => {
      if (state.selectedId === null) {
        return null;
      }
      const workspace = selectedWorkspace();
      if (workspace === null || !workspace.open) {
        return null;
      }
      return state.selectedId;
    },
    onImported: () => refreshPlugins(),
  });
  main.appendChild(importPanel.element);
  const pluginList = createElement("div", "flex flex-col gap-2");
  main.appendChild(pluginList);

  root.appendChild(sidebar);
  root.appendChild(main);

  function setNotice(message: string | null): void {
    state.notice = message;
    if (message === null || message.length === 0) {
      notice.className = "hidden";
      notice.textContent = "";
      return;
    }
    notice.className =
      "rounded border border-amber-700 bg-amber-950/60 px-3 py-2 text-xs text-amber-200";
    notice.textContent = message;
  }

  function selectedWorkspace(): WorkspaceView | null {
    if (state.selectedId === null) {
      return null;
    }
    for (const workspace of state.workspaces) {
      if (workspace.workspace_id === state.selectedId) {
        return workspace;
      }
    }
    return null;
  }

  async function refreshPlugins(): Promise<void> {
    const workspace = selectedWorkspace();
    if (state.selectedId === null || workspace === null || !workspace.open) {
      state.plugins = [];
      renderPlugins();
      return;
    }
    try {
      state.plugins = await api.listPlugins(state.selectedId);
      renderPlugins();
    } catch (error) {
      setNotice(errorMessage(error));
    }
  }

  async function refreshWorkspaces(preferredId: string | null = state.selectedId): Promise<void> {
    try {
      state.workspaces = await api.listWorkspaces();
    } catch (error) {
      setNotice(errorMessage(error));
      return;
    }
    const exists =
      preferredId !== null &&
      state.workspaces.some((workspace) => workspace.workspace_id === preferredId);
    if (exists) {
      state.selectedId = preferredId;
    } else if (state.workspaces.length > 0) {
      state.selectedId = state.workspaces[0]?.workspace_id ?? null;
    } else {
      state.selectedId = null;
    }
    renderWorkspaces();
    renderHeader();
    await refreshPlugins();
  }

  async function runAction(action: () => Promise<void>): Promise<void> {
    setNotice(null);
    try {
      await action();
    } catch (error) {
      setNotice(errorMessage(error));
    }
  }

  function renderHeader(): void {
    const workspace = selectedWorkspace();
    if (workspace === null) {
      headerTitle.textContent = "插件列表";
      headerMeta.textContent = "请选择左侧工作区";
    } else {
      headerTitle.textContent = `插件列表 · ${workspace.name}`;
      const openText = workspace.open ? "已打开" : "未打开";
      headerMeta.textContent = `${workspace.workspace_id} · ${workspace.path} · ${openText}`;
    }
    importPanel.refresh();
  }

  function renderWorkspaces(): void {
    clearElement(workspaceList);
    if (state.workspaces.length === 0) {
      workspaceList.appendChild(
        createElement("p", "text-xs text-slate-500", "还没有登记的工作区。"),
      );
      return;
    }
    for (const workspace of state.workspaces) {
      const card = createElement(
        "div",
        workspace.workspace_id === state.selectedId
          ? "cursor-pointer rounded border border-sky-500 bg-slate-900 p-2"
          : "cursor-pointer rounded border border-slate-800 p-2 hover:border-slate-600",
      );
      card.addEventListener("click", () => {
        state.selectedId = workspace.workspace_id;
        renderWorkspaces();
        renderHeader();
        void refreshPlugins();
      });
      const row = createElement("div", "flex items-center justify-between gap-2");
      row.appendChild(createElement("span", "truncate font-medium", workspace.name));
      row.appendChild(
        createElement(
          "span",
          workspace.open
            ? "rounded bg-emerald-900 px-1.5 py-0.5 text-[10px] text-emerald-200"
            : "rounded bg-slate-800 px-1.5 py-0.5 text-[10px] text-slate-400",
          workspace.open ? "已打开" : "未打开",
        ),
      );
      card.appendChild(row);
      card.appendChild(
        createElement(
          "p",
          "truncate text-[10px] text-slate-400",
          `${workspace.workspace_id} · ${workspace.path}`,
        ),
      );
      const openButton = createElement(
        "button",
        "mt-1 rounded border border-slate-700 px-2 py-0.5 text-[11px] hover:border-sky-500",
        workspace.open ? "关闭工作区" : "打开工作区",
      );
      openButton.addEventListener("click", (event) => {
        event.stopPropagation();
        void runAction(async () => {
          if (workspace.open) {
            await api.closeWorkspace(workspace.workspace_id);
          } else {
            await api.openWorkspace(workspace.workspace_id);
          }
          await refreshWorkspaces(workspace.workspace_id);
        });
      });
      card.appendChild(openButton);
      workspaceList.appendChild(card);
    }
  }

  function pluginAction(
    label: string,
    handler: () => Promise<void>,
    tone: "normal" | "danger" = "normal",
  ): HTMLButtonElement {
    const className =
      tone === "danger"
        ? "rounded border border-rose-700 px-2 py-0.5 text-[11px] text-rose-200 hover:bg-rose-950"
        : "rounded border border-slate-700 px-2 py-0.5 text-[11px] hover:border-sky-500";
    const button = createElement("button", className, label);
    button.addEventListener("click", () => {
      void runAction(async () => {
        await handler();
        await refreshPlugins();
        await refreshWorkspaces(state.selectedId);
      });
    });
    return button;
  }

  function renderPlugins(): void {
    clearElement(pluginList);
    const workspace = selectedWorkspace();
    if (workspace === null) {
      return;
    }
    if (!workspace.open) {
      pluginList.appendChild(
        createElement(
          "p",
          "text-xs text-slate-500",
          "工作区未打开，点击左侧“打开工作区”后再管理插件。",
        ),
      );
      return;
    }
    if (state.plugins.length === 0) {
      pluginList.appendChild(
        createElement("p", "text-xs text-slate-500", "该工作区没有发现插件目录。"),
      );
      return;
    }
    for (const plugin of state.plugins) {
      pluginList.appendChild(renderPluginCard(plugin, workspace));
    }
  }

  function renderPluginCard(plugin: PluginView, workspace: WorkspaceView): HTMLElement {
    const card = createElement(
      "div",
      "flex flex-col gap-1 rounded border border-slate-800 bg-slate-900/40 p-3",
    );
    const top = createElement("div", "flex items-center justify-between gap-2");
    const nameBox = createElement("div", "min-w-0");
    nameBox.appendChild(createElement("p", "truncate font-medium", plugin.title));
    nameBox.appendChild(
      createElement(
        "p",
        "truncate text-[11px] text-slate-400",
        `${plugin.plugin_id} · v${plugin.version} · ${plugin.source}`,
      ),
    );
    top.appendChild(nameBox);
    const badges = createElement("div", "flex shrink-0 items-center gap-1");
    const tags: Array<{ text: string; className: string }> = [];
    if (!plugin.installed) {
      tags.push({ text: "本机没有代码", className: "bg-slate-800 text-slate-400" });
    }
    tags.push(
      plugin.favorited
        ? { text: "已收藏", className: "bg-sky-900 text-sky-200" }
        : { text: "未收藏", className: "bg-slate-800 text-slate-400" },
    );
    tags.push(
      plugin.enabled
        ? { text: "已启用", className: "bg-emerald-900 text-emerald-200" }
        : { text: "已禁用", className: "bg-slate-800 text-slate-400" },
    );
    if (plugin.running) {
      tags.push({ text: "运行中", className: "bg-amber-900 text-amber-200" });
    }
    for (const tag of tags) {
      badges.appendChild(
        createElement("span", `rounded px-1.5 py-0.5 text-[10px] ${tag.className}`, tag.text),
      );
    }
    top.appendChild(badges);
    card.appendChild(top);
    if (plugin.description.length > 0) {
      card.appendChild(createElement("p", "text-xs text-slate-400", plugin.description));
    }
    if (!plugin.installed) {
      return card;
    }

    const actions = createElement("div", "mt-1 flex flex-wrap items-center gap-1.5");
    actions.appendChild(
      pluginAction(plugin.favorited ? "取消收藏" : "收藏", async () => {
        await api.setPluginFavorite(workspace.workspace_id, plugin.plugin_id, !plugin.favorited);
      }),
    );
    if (plugin.favorited) {
      actions.appendChild(
        pluginAction(plugin.enabled ? "禁用" : "启用", async () => {
          await api.setPluginEnabled(workspace.workspace_id, plugin.plugin_id, !plugin.enabled);
        }),
      );
    }
    if (!plugin.favorited || !plugin.enabled) {
      actions.appendChild(
        pluginAction("启用并打开", async () => {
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
        }),
      );
    }
    if (plugin.running) {
      actions.appendChild(
        pluginAction(
          "关闭",
          async () => {
            await api.closePlugin(workspace.workspace_id, plugin.plugin_id);
          },
          "danger",
        ),
      );
    } else if (plugin.enabled) {
      actions.appendChild(
        pluginAction("打开", async () => {
          if (!workspace.open) {
            await api.openWorkspace(workspace.workspace_id);
          }
          await api.openPlugin(workspace.workspace_id, plugin.plugin_id);
        }),
      );
    }
    card.appendChild(actions);
    card.appendChild(createPermissionEditor(api, workspace.workspace_id, plugin.plugin_id));
    return card;
  }

  form.addEventListener("submit", (event) => {
    event.preventDefault();
    const path = pathInput.value.trim();
    if (path.length === 0) {
      setNotice("请填写工作区目录路径");
      return;
    }
    const name = nameInput.value.trim();
    const openOnStartup = startupCheckbox.checked;
    void runAction(async () => {
      const workspace = await api.registerWorkspace(
        path,
        name.length > 0 ? name : undefined,
        openOnStartup,
      );
      await api.openWorkspace(workspace.workspace_id);
      pathInput.value = "";
      nameInput.value = "";
      startupCheckbox.checked = false;
      await refreshWorkspaces(workspace.workspace_id);
    });
  });

  api.onPush((event: string, data: JsonValue) => {
    if (importPanel.handlePush(event, data)) {
      return;
    }
    if (event === "workspaces-changed") {
      void refreshWorkspaces(state.selectedId);
      return;
    }
    if (event === "plugins-changed") {
      let changedWorkspace: string | null = null;
      if (typeof data === "object" && data !== null && !Array.isArray(data)) {
        const value = data["workspace_id"];
        if (typeof value === "string") {
          changedWorkspace = value;
        }
      }
      if (changedWorkspace === null || changedWorkspace === state.selectedId) {
        void refreshWorkspaces(state.selectedId);
      }
    }
  });

  transport.addOnOpen(() => {
    void refreshWorkspaces(state.selectedId);
  });

  renderWorkspaces();
  renderHeader();
}
