// 控制中心页面：左侧菜单切换工作区 / CogX 工坊 / 全局管理，右侧内容用 display:none 切换并纵向平铺。

import type { WorkspaceView } from "@shared/types/WorkspaceView";
import type { JsonValue } from "@shared/types/serde_json/JsonValue";
import type { HostClient } from "@src/api/client";
import { errorMessage } from "@src/api/error";
import { createGlobalPanel } from "@src/control/global-panel";
import { createWorkspacePanel } from "@src/control/workspace-panel";
import { createWorkshopPanel } from "@src/control/workshop-panel";
import { clearElement, createElement } from "@src/ui/dom";
import { installDevtoolsButton } from "@src/ui/devtools";

type ControlSection = "workspace" | "workshop" | "global";

interface ControlState {
  workspaces: WorkspaceView[];
  selectedId: string | null;
  section: ControlSection;
  notice: string | null;
}

const CARD_CLASS = "flex flex-col gap-3 rounded-lg border border-slate-200 bg-white p-4 shadow-sm";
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
  const workshopNavButton = createElement(
    "button",
    "w-full rounded px-3 py-2 text-left text-xs",
    "CogX 工坊",
  );
  const globalNavButton = createElement(
    "button",
    "w-full rounded px-3 py-2 text-left text-xs",
    "全局管理",
  );
  workspaceNavButton.type = "button";
  workshopNavButton.type = "button";
  globalNavButton.type = "button";
  sidebar.appendChild(workspaceNavButton);
  sidebar.appendChild(workshopNavButton);
  sidebar.appendChild(globalNavButton);
  sidebar.appendChild(
    createElement(
      "p",
      "mt-auto px-2 text-[10px] leading-relaxed text-slate-400",
      "工作区选项来自全局管理里的登记；挂载源在 CogX 工坊登记；其余工坊能力实现中。",
    ),
  );

  // ===== 右侧内容区 =====
  const main = createElement("main", "flex min-w-0 flex-1 flex-col gap-4 overflow-y-auto p-6");
  const pageNotice = createElement("div", "hidden");
  main.appendChild(pageNotice);

  const workspacePage = createElement("div", "flex flex-col gap-5");
  const workshopPage = createElement("div", "hidden flex-col gap-5");
  const globalPage = createElement("div", "hidden flex-col gap-5");

  // 工作区页顶部：仅从已登记工作区中选择，不在此处登记
  const selectorCard = createElement("div", CARD_CLASS);
  selectorCard.appendChild(
    createElement("h2", "text-sm font-semibold text-slate-900", "选择工作区"),
  );
  const selectorHint = createElement(
    "p",
    "text-xs text-slate-500",
    "工作区登记与开关在左侧“全局管理 → 工作区管理”中完成。",
  );
  selectorCard.appendChild(selectorHint);
  const workspaceList = createElement("div", "flex flex-col gap-2");
  selectorCard.appendChild(workspaceList);
  workspacePage.appendChild(selectorCard);

  let panel: ReturnType<typeof createWorkspacePanel> | null = null;
  let workshop: ReturnType<typeof createWorkshopPanel> | null = null;
  let global: ReturnType<typeof createGlobalPanel> | null = null;

  const workshopPanel = createWorkshopPanel(client, {
    onDataChanged: () => {
      void refreshWorkspaces(state.selectedId);
    },
  });
  const globalPanel = createGlobalPanel(client, {
    getWorkspaces: () => state.workspaces,
    onWorkspacesChanged: async () => {
      await refreshWorkspaces(state.selectedId);
    },
    onOpenWorkspace: (workspaceId: string) => {
      state.selectedId = workspaceId;
      state.section = "workspace";
      applySectionStyles();
      renderWorkspaces();
      void panel?.refresh();
    },
  });
  const workspacePanel = createWorkspacePanel(client, {
    getWorkspace: () => selectedWorkspace(),
    onWorkspacesChanged: async () => {
      await refreshWorkspaces(state.selectedId);
    },
  });
  panel = workspacePanel;
  workshop = workshopPanel;
  global = globalPanel;

  workspacePage.appendChild(workspacePanel.element);
  workshopPage.appendChild(workshopPanel.element);
  globalPage.appendChild(globalPanel.element);
  main.appendChild(workspacePage);
  main.appendChild(workshopPage);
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
    workshopNavButton.className = state.section === "workshop" ? activeClass : idleClass;
    globalNavButton.className = state.section === "global" ? activeClass : idleClass;
    // 用 display:none 切换页面内容，未激活页不参与布局。
    workspacePage.className = state.section === "workspace" ? "flex flex-col gap-5" : "hidden";
    workshopPage.className = state.section === "workshop" ? "flex flex-col gap-5" : "hidden";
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
      selectorHint.textContent = "还没有登记工作区，请先到左侧“全局管理 → 工作区管理”登记。";
      workspaceList.appendChild(
        createElement(
          "p",
          "text-xs text-slate-400",
          "尚未登记工作区，工作区插件、数据与残留选项暂不可用。",
        ),
      );
      return;
    }
    selectorHint.textContent = "工作区登记与开关在左侧“全局管理 → 工作区管理”中完成。";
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
        void panel?.refresh();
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
      const toggleOpenButton = createElement(
        "button",
        SECONDARY_BUTTON_CLASS,
        workspace.open ? "关闭工作区" : "打开工作区",
      );
      toggleOpenButton.type = "button";
      toggleOpenButton.addEventListener("click", (event) => {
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
      row.appendChild(toggleOpenButton);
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
      await panel?.refresh();
    } else if (state.section === "workshop") {
      await workshop?.refresh();
    } else {
      await global?.refresh();
    }
  }

  workspaceNavButton.addEventListener("click", () => {
    state.section = "workspace";
    applySectionStyles();
    void panel?.refresh();
  });
  workshopNavButton.addEventListener("click", () => {
    state.section = "workshop";
    applySectionStyles();
    void workshop?.refresh();
  });
  globalNavButton.addEventListener("click", () => {
    state.section = "global";
    applySectionStyles();
    void global?.refresh();
  });

  api.onPush((event: string, data: JsonValue) => {
    if (panel !== null && panel.handlePush(event, data)) {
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
