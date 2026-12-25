// 导入面板 DOM 骨架与事件绑定：创建全部控件，并把用户操作转成回调交给面板逻辑。

import { t } from "@src/i18n";
import { createElement } from "@src/ui/dom";
import { DROP_ZONE_ACTIVE, DROP_ZONE_BASE } from "@src/control/import-panel/types";

/// 导入面板全部 DOM 控件引用。
export interface ImportPanelElements {
  section: HTMLElement;
  title: HTMLHeadingElement;
  hint: HTMLSpanElement;
  importButton: HTMLButtonElement;
  dropZone: HTMLDivElement;
  dropLine: HTMLSpanElement;
  dropSub: HTMLSpanElement;
  zipButton: HTMLButtonElement;
  htmlButton: HTMLButtonElement;
  folderButton: HTMLButtonElement;
  clipboardButton: HTMLButtonElement;
  noticeBox: HTMLDivElement;
  listBox: HTMLDivElement;
}

/// 控件事件回调：原生选择器按钮、剪贴板读取、拖放与导入触发。
export interface ImportPanelEventHandlers {
  onZipClick(): void;
  onHtmlClick(): void;
  onFolderClick(): void;
  onDrop(event: DragEvent): void;
  onImportClick(): void;
  onClipboardClick(): void;
}

// 创建面板骨架并挂好静态文案，返回全部控件引用。
export function createImportPanelElements(): ImportPanelElements {
  const section = createElement(
    "section",
    "flex flex-col gap-3 rounded border border-border bg-muted/50 p-3",
  );
  const headerRow = createElement("div", "flex items-center justify-between gap-2");
  const title = createElement(
    "h2",
    "text-xs font-medium text-muted-foreground",
    t("importPanel.title"),
  );
  const hint = createElement("span", "text-xs text-muted-foreground");
  const importButton = createElement(
    "button",
    "rounded bg-primary px-3 py-1 text-xs font-medium text-primary-foreground hover:bg-primary disabled:cursor-not-allowed disabled:bg-muted disabled:text-muted-foreground",
    t("importPanel.importButton"),
  );
  importButton.type = "button";
  headerRow.appendChild(title);
  headerRow.appendChild(hint);
  headerRow.appendChild(importButton);
  section.appendChild(headerRow);

  const dropZone = createElement("div", DROP_ZONE_BASE);
  const dropLine = createElement("span", "", t("importPanel.dropLine"));
  const dropSub = createElement("span", "text-xs text-muted-foreground", t("importPanel.dropSub"));
  dropZone.appendChild(dropLine);
  dropZone.appendChild(dropSub);
  section.appendChild(dropZone);

  const controlsRow = createElement("div", "flex flex-wrap items-center gap-2");
  const buttonClass =
    "rounded border border-border bg-card px-2 py-1 text-xs text-foreground hover:border-primary hover:text-accent-foreground";
  const zipButton = createElement("button", buttonClass, t("importPanel.pickZip"));
  zipButton.type = "button";
  const htmlButton = createElement("button", buttonClass, t("importPanel.pickHtml"));
  htmlButton.type = "button";
  const folderButton = createElement("button", buttonClass, t("importPanel.pickFolder"));
  folderButton.type = "button";
  const clipboardButton = createElement("button", buttonClass, t("importPanel.clipboardButton"));
  clipboardButton.type = "button";
  controlsRow.appendChild(zipButton);
  controlsRow.appendChild(htmlButton);
  controlsRow.appendChild(folderButton);
  controlsRow.appendChild(clipboardButton);
  section.appendChild(controlsRow);

  const noticeBox = createElement("div", "hidden");
  section.appendChild(noticeBox);
  const listBox = createElement("div", "flex flex-col gap-2");
  section.appendChild(listBox);

  return {
    section,
    title,
    hint,
    importButton,
    dropZone,
    dropLine,
    dropSub,
    zipButton,
    htmlButton,
    folderButton,
    clipboardButton,
    noticeBox,
    listBox,
  };
}

// 显示或清空面板提示条。
export function setImportPanelNotice(elements: ImportPanelElements, message: string | null): void {
  if (message === null || message.length === 0) {
    elements.noticeBox.className = "hidden";
    elements.noticeBox.textContent = "";
    return;
  }
  elements.noticeBox.className =
    "rounded border border-destructive/30 bg-destructive/10 px-2 py-1 text-xs text-destructive";
  elements.noticeBox.textContent = message;
}

// 绑定按钮点击、拖放与导入触发事件。
export function bindImportPanelEvents(
  elements: ImportPanelElements,
  handlers: ImportPanelEventHandlers,
): void {
  elements.zipButton.addEventListener("click", () => {
    handlers.onZipClick();
  });
  elements.htmlButton.addEventListener("click", () => {
    handlers.onHtmlClick();
  });
  elements.folderButton.addEventListener("click", () => {
    handlers.onFolderClick();
  });
  elements.clipboardButton.addEventListener("click", () => {
    handlers.onClipboardClick();
  });
  elements.dropZone.addEventListener("dragover", (event) => {
    event.preventDefault();
    elements.dropZone.className = DROP_ZONE_ACTIVE;
  });
  elements.dropZone.addEventListener("dragleave", () => {
    elements.dropZone.className = DROP_ZONE_BASE;
  });
  elements.dropZone.addEventListener("drop", (event) => {
    elements.dropZone.className = DROP_ZONE_BASE;
    handlers.onDrop(event);
  });
  elements.importButton.addEventListener("click", () => {
    handlers.onImportClick();
  });
}
