// 控制中心页面：左侧板块切换与工作区列表，右侧全局管理 / 工作区管理两个面板。

import type { WorkspaceView } from "@shared/types/WorkspaceView";
import type { JsonValue } from "@shared/types/serde_json/JsonValue";
import type { HostClient } from "@src/api/client";
import { errorMessage } from "@src/api/error";
import { createGlobalPanel } from "@src/control/global-panel";
import { createWorkspacePanel } from "@src/control/workspace-panel";
import { clearElement, createElement } from "@src/ui/dom";

type ControlSection = "global" | "workspace";

interface ControlState {
  workspaces: WorkspaceView[];
  selectedId: string | null;
  section: ControlSection;
  notice: string | null;
}

// 挂载控制中心界面并接入宿主推送刷新。
export function mountControlPage(client: HostClient, root: HTMLElement): void {
  const { api, transport } = client;
  const state: ControlState = {
    workspaces: [],
    selectedId: null,
    section: "workspace",
    notice: null,
  };

  root.className = "flex h-screen w-screen bg-slate-950 text-sm text-slate-100";
  clearElement(root);

  const sidebar = createElement(
    "aside",
    "flex w-80 shrink-0 flex-col gap-4 overflow-y-auto border-r border-slate-800 p-4",
  );
  sidebar.appendChild(createElement("h1", "text-lg font-semibold", "CogX 控制中心"));

  const nav = createElement("nav", "flex flex-col gap-1.5");
  const globalNavButton = createElement(
    "button",
    "rounded border px-3 py-1.5 text-left text-xs",
    "全局管理",
  );
  const workspaceNavButton = createElement(
    "button",
    "rounded border px-3 py-1.5 text-left text-xs",
    "工作区",
  );
  globalNavButton.type = "button";
  workspaceNavButton.type = "button";
  nav.appendChild(globalNavButton);
  nav.appendChild(workspaceNavButton);
  sidebar.appendChild(nav);

  function setNotice(message: string | null): void {
    state.notice = message;
    renderSidebarNotice();
  }

  const sidebarNotice = createElement("div", "hidden");
  sidebar.appendChild(sidebarNotice);

  function renderSidebarNotice(): void {
    if (state.notice === null || state.notice.length === 0) {
      sidebarNotice.className = "hidden";
      sidebarNotice.textContent = "";
      return;
    }
    sidebarNotice.className =
      "rounded border border-amber-700 bg-amber-950/60 px-2 py-1 text-[11px] text-amber-200";
    sidebarNotice.textContent = state.notice;
  }

  // ===== 工作区侧栏（工作区板块时显示） =====
  const workspaceSidebar = createElement("div", "flex flex-col gap-3");
  workspaceSidebar.appendChild(
    createElement("p", "text-xs text-slate-400", "选择工作区并管理插件、数据与残留"),
  );
  workspaceSidebar.appendChild(
    createElement("h2", "text-xs font-medium text-slate-400", "工作区列表"),
  );
  const workspaceList = createElement("div", "flex flex-col gap-2");
  workspaceSidebar.appendChild(workspaceList);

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
  workspaceSidebar.appendChild(form);

  // ===== 全局板块提示 =====
  const globalSidebar = createElement("div", "flex flex-col gap-2");
  globalSidebar.appendChild(
    createElement(
      "p",
      "text-xs text-slate-400",
      "管理启动偏好、全局日志与缓存；工作区数据在“工作区”板块中查看。",
    ),
  );
  globalSidebar.appendChild(
    createElement(
      "p",
      "text-[11px] text-slate-500",
      "日志导出文件落在全局 logs/exports/ 目录，可直接发给插件作者。",
    ),
  );

  sidebar.appendChild(workspaceSidebar);
  sidebar.appendChild(globalSidebar);

  // ===== 右侧主内容 =====
  const main = createElement("main", "flex min-h-0 min-w-0 flex-1 flex-col gap-3 p-6");
  const mainHeader = createElement("header", "flex shrink-0 flex-col gap-1");
  const mainTitle = createElement("h2", "text-base font-semibold", "工作区");
  const mainSubtitle = createElement(
    "p",
    "text-xs text-slate-400",
    "选择左侧工作区后管理插件、数据与残留",
  );
  mainHeader.appendChild(mainTitle);
  mainHeader.appendChild(mainSubtitle);
  main.appendChild(mainHeader);

  let workspacePanel: ReturnType<typeof createWorkspacePanel> | null = null;
  let globalPanel: ReturnType<typeof createGlobalPanel> | null = null;

  globalPanel = createGlobalPanel(client, {
    getWorkspaces: () => state.workspaces,
    onImported: () => {
      void refreshWorkspaces(state.selectedId);
    },
    onOpenWorkspace: (workspaceId: string) => {
      state.selectedId = workspaceId;
      state.section = "workspace";
      applySectionStyles();
      renderWorkspaces();
    },
  });
  workspacePanel = createWorkspacePanel(client, {
    getWorkspace: () => selectedWorkspace(),
    onWorkspacesChanged: async () => {
      await refreshWorkspaces(state.selectedId);
    },
  });
  const panel = workspacePanel;
  const global = globalPanel;
  main.appendChild(global.element);
  main.appendChild(panel.element);

  root.appendChild(sidebar);
  root.appendChild(main);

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

  function applySectionStyles(): void {
    const base = "rounded border px-3 py-1.5 text-left text-xs";
    globalNavButton.className =
      state.section === "global"
        ? `${base} border-sky-500 bg-sky-950/60 text-sky-200`
        : `${base} border-slate-700 text-slate-300 hover:border-slate-500`;
    workspaceNavButton.className =
      state.section === "workspace"
        ? `${base} border-sky-500 bg-sky-950/60 text-sky-200`
        : `${base} border-slate-700 text-slate-300 hover:border-slate-500`;
    if (state.section === "workspace") {
      workspaceSidebar.className = "flex flex-col gap-3";
      globalSidebar.className = "hidden";
      global.element.className = "hidden";
      panel.element.className = "flex min-h-0 flex-1 flex-col gap-3";
      mainTitle.textContent = "工作区";
      mainSubtitle.textContent = "选择左侧工作区后管理插件、数据与残留";
      void panel.refresh();
    } else {
      workspaceSidebar.className = "hidden";
      globalSidebar.className = "flex flex-col gap-2";
      global.element.className = "flex min-h-0 flex-1 flex-col gap-3";
      panel.element.className = "hidden";
      mainTitle.textContent = "全局管理";
      mainSubtitle.textContent = "启动偏好、全局日志与缓存管理";
      void global.refresh();
    }
  }

  async function runAction(operation: () => Promise<void>): Promise<void> {
    setNotice(null);
    try {
      await operation();
    } catch (error) {
      setNotice(errorMessage(error));
    }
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
        renderSidebarNotice();
        void panel.refresh();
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
      const controls = createElement("div", "mt-1 flex flex-wrap items-center gap-1.5");
      const openButton = createElement(
        "button",
        "rounded border border-slate-700 px-2 py-0.5 text-[11px] hover:border-sky-500",
        workspace.open ? "关闭工作区" : "打开工作区",
      );
      openButton.type = "button";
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
      controls.appendChild(openButton);
      const startupToggleLabel = createElement(
        "label",
        "flex items-center gap-1 text-[10px] text-slate-400",
      );
      const startupToggle = createElement("input");
      startupToggle.type = "checkbox";
      startupToggle.checked = workspace.open_on_startup;
      startupToggle.addEventListener("click", (event) => {
        event.stopPropagation();
      });
      startupToggle.addEventListener("change", () => {
        const next = startupToggle.checked;
        void runAction(async () => {
          await api.setWorkspaceOpenOnStartup(workspace.workspace_id, next);
          await refreshWorkspaces(state.selectedId);
        });
      });
      startupToggleLabel.appendChild(startupToggle);
      startupToggleLabel.appendChild(document.createTextNode("随 CogX 启动"));
      controls.appendChild(startupToggleLabel);
      card.appendChild(controls);
      workspaceList.appendChild(card);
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
    renderSidebarNotice();
    if (state.section === "workspace") {
      await panel.refresh();
    } else if (state.section === "global") {
      await global.refresh();
    }
  }

  globalNavButton.addEventListener("click", () => {
    state.section = "global";
    applySectionStyles();
  });
  workspaceNavButton.addEventListener("click", () => {
    state.section = "workspace";
    applySectionStyles();
  });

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
    if (panel.handlePush(event, data)) {
      return;
    }
    if (event === "workspaces-changed") {
      void refreshWorkspaces(state.selectedId);
    }
  });

  transport.addOnOpen(() => {
    void refreshWorkspaces(state.selectedId);
  });

  applySectionStyles();
  renderWorkspaces();
  renderSidebarNotice();
  void refreshWorkspaces(null);
}
