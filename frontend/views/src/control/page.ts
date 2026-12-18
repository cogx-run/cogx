// 控制中心页面：左侧菜单切换工作区 / 全局管理，右侧内容通过 display:none 切换并从上到下平铺功能。

import type { WorkspaceView } from "@shared/types/WorkspaceView";
import type { JsonValue } from "@shared/types/serde_json/JsonValue";
import type { HostClient } from "@src/api/client";
import { errorMessage } from "@src/api/error";
import { createGlobalPanel } from "@src/control/global-panel";
import { createWorkspacePanel } from "@src/control/workspace-panel";
import { clearElement, createElement } from "@src/ui/dom";
import { installDevtoolsButton } from "@src/ui/devtools";

type ControlSection = "workspace" | "global";

interface ControlState {
  workspaces: WorkspaceView[];
  selectedId: string | null;
  section: ControlSection;
  notice: string | null;
}

const CARD_CLASS = "flex flex-col gap-3 rounded-lg border border-slate-200 bg-white p-4 shadow-sm";
const INPUT_CLASS =
  "rounded border border-slate-300 bg-white px-2 py-1 text-xs text-slate-900 placeholder:text-slate-400 focus:border-sky-500 focus:outline-none";
const PRIMARY_BUTTON_CLASS =
  "rounded bg-sky-600 px-3 py-1 text-xs font-medium text-white hover:bg-sky-500";
const SECONDARY_BUTTON_CLASS =
  "rounded border border-slate-300 bg-white px-2 py-1 text-xs text-slate-700 hover:border-sky-500 hover:text-sky-700";

// 挂载控制中心界面并接入宿主推送刷新。
export function mountControlPage(client: HostClient, root: HTMLElement): void {
  const { api, transport } = client;
  const state: ControlState = {
    workspaces: [],
    selectedId: null,
    section: "workspace",
    notice: null,
  };

  root.className = "flex h-screen w-screen bg-slate-50 text-sm text-slate-900";
  clearElement(root);

  // ===== 左侧菜单 =====
  const sidebar = createElement(
    "aside",
    "flex w-48 shrink-0 flex-col gap-1 border-r border-slate-200 bg-white p-3",
  );
  sidebar.appendChild(
    createElement("h1", "mb-2 px-2 py-1 text-base font-semibold text-slate-900", "CogX 控制中心"),
  );
  const workspaceNavButton = createElement(
    "button",
    "w-full rounded px-3 py-2 text-left text-xs",
    "工作区",
  );
  const globalNavButton = createElement(
    "button",
    "w-full rounded px-3 py-2 text-left text-xs",
    "全局管理",
  );
  workspaceNavButton.type = "button";
  globalNavButton.type = "button";
  sidebar.appendChild(workspaceNavButton);
  sidebar.appendChild(globalNavButton);
  sidebar.appendChild(
    createElement(
      "p",
      "mt-auto px-2 text-[10px] leading-relaxed text-slate-400",
      "工作区：工作区列表、插件、数据、残留。全局管理：启动偏好、挂载源、日志、缓存。",
    ),
  );

  // ===== 右侧内容区 =====
  const main = createElement("main", "flex min-w-0 flex-1 flex-col gap-4 overflow-y-auto p-6");
  const pageNotice = createElement("div", "hidden");
  main.appendChild(pageNotice);

  const workspacePage = createElement("div", "flex flex-col gap-5");
  const globalPage = createElement("div", "hidden flex-col gap-5");

  // 工作区列表与登记表单（工作区页顶部）
  const workspaceCard = createElement("div", CARD_CLASS);
  workspaceCard.appendChild(createElement("h2", "text-sm font-semibold text-slate-900", "工作区"));
  const workspaceList = createElement("div", "flex flex-col gap-2");
  workspaceCard.appendChild(workspaceList);

  const form = createElement(
    "form",
    "mt-1 flex flex-wrap items-center gap-2 border-t border-slate-200 pt-3",
  );
  const pathInput = createElement("input", `${INPUT_CLASS} min-w-64 flex-1`);
  pathInput.placeholder = "工作区目录绝对路径";
  const nameInput = createElement("input", `${INPUT_CLASS} w-40`);
  nameInput.placeholder = "名称（可选）";
  const startupLabel = createElement("label", "flex items-center gap-1.5 text-xs text-slate-600");
  const startupCheckbox = createElement("input");
  startupCheckbox.type = "checkbox";
  startupLabel.appendChild(startupCheckbox);
  startupLabel.appendChild(document.createTextNode("随 CogX 启动打开"));
  const registerButton = createElement("button", PRIMARY_BUTTON_CLASS, "登记并打开");
  registerButton.type = "submit";
  form.appendChild(pathInput);
  form.appendChild(nameInput);
  form.appendChild(startupLabel);
  form.appendChild(registerButton);
  workspaceCard.appendChild(form);
  workspacePage.appendChild(workspaceCard);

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
      void panel.refresh();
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
  workspacePage.appendChild(panel.element);
  globalPage.appendChild(global.element);
  main.appendChild(workspacePage);
  main.appendChild(globalPage);
  root.appendChild(sidebar);
  root.appendChild(main);

  installDevtoolsButton(api, "control");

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

  function setNotice(message: string | null): void {
    state.notice = message;
    if (message === null || message.length === 0) {
      pageNotice.className = "hidden";
      pageNotice.textContent = "";
      return;
    }
    pageNotice.className =
      "rounded border border-amber-300 bg-amber-50 px-3 py-2 text-xs text-amber-700";
    pageNotice.textContent = message;
  }

  function applySectionStyles(): void {
    const activeClass =
      "w-full rounded bg-sky-100 px-3 py-2 text-left text-xs font-medium text-sky-700";
    const idleClass =
      "w-full rounded px-3 py-2 text-left text-xs text-slate-600 hover:bg-slate-100";
    workspaceNavButton.className = state.section === "workspace" ? activeClass : idleClass;
    globalNavButton.className = state.section === "global" ? activeClass : idleClass;
    // 用 display:none 切换页面内容，未激活页不参与布局。
    workspacePage.className = state.section === "workspace" ? "flex flex-col gap-5" : "hidden";
    globalPage.className = state.section === "global" ? "flex flex-col gap-5" : "hidden";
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
        createElement("p", "text-xs text-slate-400", "还没有登记的工作区，可在下方登记本地目录。"),
      );
      return;
    }
    for (const workspace of state.workspaces) {
      const card = createElement(
        "div",
        workspace.workspace_id === state.selectedId
          ? "cursor-pointer rounded border border-sky-400 bg-sky-50 p-3"
          : "cursor-pointer rounded border border-slate-200 bg-slate-50/70 p-3 hover:border-sky-300",
      );
      card.addEventListener("click", () => {
        state.selectedId = workspace.workspace_id;
        renderWorkspaces();
        void panel.refresh();
      });
      const row = createElement("div", "flex flex-wrap items-center justify-between gap-2");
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
      row.appendChild(info);
      const controls = createElement("div", "flex flex-wrap items-center gap-2");
      const openButton = createElement(
        "button",
        SECONDARY_BUTTON_CLASS,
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
        "flex items-center gap-1 text-[11px] text-slate-600",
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
      row.appendChild(controls);
      card.appendChild(row);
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
    if (state.section === "workspace") {
      await panel.refresh();
    } else {
      await global.refresh();
    }
  }

  workspaceNavButton.addEventListener("click", () => {
    state.section = "workspace";
    applySectionStyles();
    void panel.refresh();
  });
  globalNavButton.addEventListener("click", () => {
    state.section = "global";
    applySectionStyles();
    void global.refresh();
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
  void refreshWorkspaces(null);
}
