// 导入面板 DOM 骨架与事件绑定：创建全部控件，并把用户操作转成回调交给面板逻辑。

import { t } from "@src/i18n";
import { createElement } from "@src/ui/dom";
import type { DirectoryInputElement } from "@src/control/import-panel/types";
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
  zipInput: HTMLInputElement;
  htmlInput: HTMLInputElement;
  folderInput: HTMLInputElement;
  clipboardTitle: HTMLInputElement;
  clipboardName: HTMLInputElement;
  clipboardButton: HTMLButtonElement;
  clipboardInput: HTMLTextAreaElement;
  noticeBox: HTMLDivElement;
  listBox: HTMLDivElement;
}

/// 控件事件回调：文件选择、拖放与两个导入按钮。
export interface ImportPanelEventHandlers {
  onZipFiles(files: File[]): void;
  onHtmlFiles(files: File[]): void;
  onFolderFiles(files: File[]): void;
  onDrop(event: DragEvent): void;
  onImportClick(): void;
  onClipboardClick(): void;
  onClipboardInput(): void;
}

// 创建面板骨架并挂好静态文案与占位符，返回全部控件引用。
export function createImportPanelElements(): ImportPanelElements {
  const section = createElement(
    "section",
    "flex flex-col gap-3 rounded border border-slate-200 bg-slate-50/70 p-3",
  );
  const headerRow = createElement("div", "flex items-center justify-between gap-2");
  const title = createElement("h2", "text-xs font-medium text-slate-600", t("importPanel.title"));
  const hint = createElement("span", "text-[11px] text-slate-500");
  const importButton = createElement(
    "button",
    "rounded bg-sky-600 px-3 py-1 text-[11px] font-medium text-white hover:bg-sky-500 disabled:cursor-not-allowed disabled:bg-slate-200 disabled:text-slate-400",
    t("importPanel.importButton"),
  );
  importButton.type = "button";
  headerRow.appendChild(title);
  headerRow.appendChild(hint);
  headerRow.appendChild(importButton);
  section.appendChild(headerRow);

  const dropZone = createElement("div", DROP_ZONE_BASE);
  const dropLine = createElement("span", "", t("importPanel.dropLine"));
  const dropSub = createElement("span", "text-[10px] text-slate-500", t("importPanel.dropSub"));
  dropZone.appendChild(dropLine);
  dropZone.appendChild(dropSub);
  section.appendChild(dropZone);

  const controlsRow = createElement("div", "flex flex-wrap items-center gap-2");
  const zipButton = createElement(
    "button",
    "rounded border border-slate-300 bg-white px-2 py-1 text-[11px] text-slate-700 hover:border-sky-500 hover:text-sky-700",
    t("importPanel.pickZip"),
  );
  zipButton.type = "button";
  const htmlButton = createElement(
    "button",
    "rounded border border-slate-300 bg-white px-2 py-1 text-[11px] text-slate-700 hover:border-sky-500 hover:text-sky-700",
    t("importPanel.pickHtml"),
  );
  htmlButton.type = "button";
  const folderButton = createElement(
    "button",
    "rounded border border-slate-300 bg-white px-2 py-1 text-[11px] text-slate-700 hover:border-sky-500 hover:text-sky-700",
    t("importPanel.pickFolder"),
  );
  folderButton.type = "button";
  controlsRow.appendChild(zipButton);
  controlsRow.appendChild(htmlButton);
  controlsRow.appendChild(folderButton);
  section.appendChild(controlsRow);

  const zipInput = createElement("input");
  zipInput.type = "file";
  zipInput.accept = ".zip";
  zipInput.multiple = true;
  zipInput.className = "hidden";
  const htmlInput = createElement("input");
  htmlInput.type = "file";
  htmlInput.accept = ".html,.htm";
  htmlInput.multiple = true;
  htmlInput.className = "hidden";
  const folderInput = createElement("input");
  folderInput.type = "file";
  folderInput.multiple = true;
  folderInput.className = "hidden";
  (folderInput as DirectoryInputElement).webkitdirectory = true;
  section.appendChild(zipInput);
  section.appendChild(htmlInput);
  section.appendChild(folderInput);

  const clipboardRow = createElement("div", "flex flex-col gap-2");
  const clipboardTop = createElement("div", "flex flex-wrap items-center gap-2");
  const clipboardTitle = createElement(
    "input",
    "w-56 rounded border border-slate-300 bg-white px-2 py-1 text-[11px] text-slate-900 placeholder:text-slate-400 focus:border-sky-500 focus:outline-none",
  );
  clipboardTitle.placeholder = t("importPanel.titlePlaceholder");
  const clipboardName = createElement(
    "input",
    "w-48 rounded border border-slate-300 bg-white px-2 py-1 text-[11px] text-slate-900 placeholder:text-slate-400 focus:border-sky-500 focus:outline-none",
  );
  clipboardName.placeholder = t("importPanel.namePlaceholder");
  const clipboardButton = createElement(
    "button",
    "rounded border border-slate-300 bg-white px-2 py-1 text-[11px] text-slate-700 hover:border-sky-500 hover:text-sky-700",
    t("importPanel.clipboardButton"),
  );
  clipboardButton.type = "button";
  clipboardTop.appendChild(clipboardTitle);
  clipboardTop.appendChild(clipboardName);
  clipboardTop.appendChild(clipboardButton);
  const clipboardInput = createElement(
    "textarea",
    "h-16 w-full resize-y rounded border border-slate-300 bg-white px-2 py-1 font-mono text-[11px] text-slate-900 placeholder:text-slate-400 focus:border-sky-500 focus:outline-none",
  );
  clipboardInput.placeholder = t("importPanel.clipboardPlaceholder");
  clipboardRow.appendChild(clipboardTop);
  clipboardRow.appendChild(clipboardInput);
  section.appendChild(clipboardRow);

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
    zipInput,
    htmlInput,
    folderInput,
    clipboardTitle,
    clipboardName,
    clipboardButton,
    clipboardInput,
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
    "rounded border border-amber-300 bg-amber-50 px-2 py-1 text-[11px] text-amber-700";
  elements.noticeBox.textContent = message;
}

// 绑定按钮点击、文件选择、拖放与导入触发事件。
export function bindImportPanelEvents(
  elements: ImportPanelElements,
  handlers: ImportPanelEventHandlers,
): void {
  elements.zipButton.addEventListener("click", () => {
    elements.zipInput.click();
  });
  elements.htmlButton.addEventListener("click", () => {
    elements.htmlInput.click();
  });
  elements.folderButton.addEventListener("click", () => {
    elements.folderInput.click();
  });
  elements.zipInput.addEventListener("change", () => {
    const files = Array.from(elements.zipInput.files ?? []);
    elements.zipInput.value = "";
    handlers.onZipFiles(files);
  });
  elements.htmlInput.addEventListener("change", () => {
    const files = Array.from(elements.htmlInput.files ?? []);
    elements.htmlInput.value = "";
    handlers.onHtmlFiles(files);
  });
  elements.folderInput.addEventListener("change", () => {
    const files = Array.from(elements.folderInput.files ?? []);
    elements.folderInput.value = "";
    handlers.onFolderFiles(files);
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
  elements.clipboardInput.addEventListener("input", () => {
    handlers.onClipboardInput();
  });
  elements.clipboardButton.addEventListener("click", () => {
    handlers.onClipboardClick();
  });
}
