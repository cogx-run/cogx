// 工作区主窗 DOM 外壳：内容区、标题栏、提示条、视口、程序坞与空首页。

import type { NoticeBar } from "@src/ui/notice";
import { t } from "@src/i18n";
import { clearElement, createElement } from "@src/ui/dom";
import { hashTextIconColor } from "@src/ui/icon";
import { createNoticeBar } from "@src/ui/notice";
import { WorkspaceFrames } from "@src/pages/workspace/frames";

// 侧边程序坞宽度 72px，内容区额外留 16px 间距。
const DOCK_PADDING_LEFT = 88;

/// 工作区主窗外壳节点与视图切换方法。
export interface WorkspaceShell {
  closeButton: HTMLButtonElement;
  noticeBar: NoticeBar;
  viewport: HTMLDivElement;
  frames: WorkspaceFrames;
  dockHost: HTMLElement;
  applyTranslations(): void;
  setHeader(title: string, showClose: boolean): void;
  setEmptyVisible(visible: boolean): void;
  setDockDetached(detached: boolean): void;
}

// 构建主窗 DOM 外壳；root 会被清空并接管。
export function createWorkspaceShell(root: HTMLElement, workspaceId: string): WorkspaceShell {
  // 工作区主题色按短 ID 哈希映射到固定色板，与插件文字图标规则一致。
  const themeColor = hashTextIconColor(workspaceId);
  root.className = "relative h-screen w-screen overflow-hidden bg-slate-50 text-sm text-slate-900";
  clearElement(root);

  const content = createElement("div", "flex h-full min-w-0 flex-col");
  content.dataset["content"] = "true";
  content.style.paddingLeft = `${DOCK_PADDING_LEFT}px`;
  const header = createElement(
    "header",
    "flex h-11 shrink-0 items-center justify-between border-b border-slate-200 bg-white px-3",
  );
  header.style.borderBottomColor = themeColor;
  header.style.borderBottomWidth = "2px";
  const headerTitle = createElement("span", "truncate text-xs font-medium text-slate-700", "CogX");
  const closeButton = createElement(
    "button",
    "hidden rounded border border-slate-300 bg-white px-2 py-0.5 text-[11px] text-slate-700 hover:border-rose-400 hover:text-rose-600",
    t("workspacePage.closePlugin"),
  );
  header.appendChild(headerTitle);
  header.appendChild(closeButton);
  const noticeBar = createNoticeBar(
    "shrink-0 border-b border-amber-300 bg-amber-50 px-3 py-1 text-[11px] text-amber-700",
  );
  const viewport = createElement("div", "relative min-h-0 flex-1 overflow-hidden bg-white");
  const frames = new WorkspaceFrames(viewport);
  content.appendChild(header);
  content.appendChild(noticeBar.element);
  content.appendChild(viewport);
  root.appendChild(content);

  // 浮动程序坞：position fixed 覆盖在内容与 iframe 之上，不占据页面布局。
  const dockHost = createElement(
    "aside",
    "fixed bottom-0 left-0 top-0 z-50 flex w-[72px] flex-col items-center gap-2 overflow-y-auto border-r border-slate-200 bg-white/95 px-2 py-2 shadow-sm backdrop-blur",
  );
  dockHost.dataset["dockHost"] = "true";
  dockHost.style.borderRightColor = themeColor;
  root.appendChild(dockHost);

  const emptyHome = createElement(
    "div",
    "absolute inset-0 z-10 flex flex-col items-center justify-center gap-3 bg-white p-6 text-center",
  );
  emptyHome.dataset["emptyHome"] = "true";
  const emptyTitle = createElement(
    "h2",
    "text-base font-semibold text-slate-800",
    t("workspacePage.emptyTitle"),
  );
  const emptyDesc = createElement(
    "p",
    "max-w-md text-xs text-slate-500",
    t("workspacePage.emptyDesc"),
  );
  emptyHome.appendChild(emptyTitle);
  emptyHome.appendChild(emptyDesc);
  viewport.appendChild(emptyHome);

  // 语言切换后刷新静态文案。
  function applyTranslations(): void {
    closeButton.textContent = t("workspacePage.closePlugin");
    emptyTitle.textContent = t("workspacePage.emptyTitle");
    emptyDesc.textContent = t("workspacePage.emptyDesc");
  }

  function setHeader(title: string, showClose: boolean): void {
    headerTitle.textContent = title;
    if (showClose) {
      closeButton.className =
        "rounded border border-slate-300 bg-white px-2 py-0.5 text-[11px] text-slate-700 hover:border-rose-400 hover:text-rose-600";
      return;
    }
    closeButton.className = "hidden";
  }

  function setEmptyVisible(visible: boolean): void {
    emptyHome.style.display = visible ? "flex" : "none";
  }

  function setDockDetached(detached: boolean): void {
    dockHost.style.display = detached ? "none" : "flex";
    content.style.paddingLeft = detached ? "0px" : `${DOCK_PADDING_LEFT}px`;
  }

  return {
    closeButton,
    noticeBar,
    viewport,
    frames,
    dockHost,
    applyTranslations,
    setHeader,
    setEmptyVisible,
    setDockDetached,
  };
}
