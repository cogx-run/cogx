// 控制中心 CogX 工坊页：当前只提供挂载源登记，其余工坊能力标记实现中。

import type { MountSourceView } from "@shared/types/MountSourceView";
import type { HostClient } from "@src/api/client";
import { errorMessage } from "@src/api/error";
import { clearElement, createElement } from "@src/ui/dom";
import { formatTime } from "@src/ui/format";

export interface WorkshopPanelHooks {
  onDataChanged(): void;
}

export interface WorkshopPanel {
  element: HTMLElement;
  refresh(): Promise<void>;
}

const CARD_CLASS = "flex flex-col gap-3 rounded-lg border border-slate-200 bg-white p-4 shadow-sm";
const INPUT_CLASS =
  "rounded border border-slate-300 bg-white px-2 py-1 text-xs text-slate-900 placeholder:text-slate-400 focus:border-sky-500 focus:outline-none";
const PRIMARY_BUTTON_CLASS =
  "rounded bg-sky-600 px-3 py-1 text-xs font-medium text-white hover:bg-sky-500 disabled:cursor-not-allowed disabled:bg-slate-200 disabled:text-slate-400";
const SECONDARY_BUTTON_CLASS =
  "rounded border border-slate-300 bg-white px-2 py-1 text-xs text-slate-700 hover:border-sky-500 hover:text-sky-700";
const DANGER_BUTTON_CLASS =
  "rounded border border-rose-300 bg-white px-2 py-1 text-xs text-rose-600 hover:bg-rose-50";

// 工坊占位功能描述：仅展示“实现中”，不提供入口。
const PLACEHOLDERS: Array<{ title: string; description: string }> = [
  { title: "在线源", description: "浏览与安装官方源、社区源插件" },
  { title: "CogX 合集", description: "导入与分享 .cogx-collection.html 合集" },
  { title: "工作区模板", description: "套用与导出 .cogw 工作区模板" },
];

/// 创建 CogX 工坊页。
export function createWorkshopPanel(client: HostClient, hooks: WorkshopPanelHooks): WorkshopPanel {
  const { api } = client;
  let mountSources: MountSourceView[] = [];
  let sourceNotice: string | null = null;

  const root = createElement("section", "flex flex-col gap-5");

  // ===== 挂载源 =====
  const sourcesCard = createElement("div", CARD_CLASS);
  sourcesCard.appendChild(createElement("h2", "text-sm font-semibold text-slate-900", "挂载源"));
  sourcesCard.appendChild(
    createElement(
      "p",
      "text-xs text-slate-500",
      "登记本地目录为挂载源：代码留在原地不复制，不合规目录直接忽略，CogX 不会写入挂载目录。",
    ),
  );
  const sourceForm = createElement("div", "flex flex-wrap items-center gap-2");
  const sourcePathInput = createElement("input", `${INPUT_CLASS} min-w-64 flex-1`);
  sourcePathInput.readOnly = true;
  sourcePathInput.placeholder = "点击“选择目录”选择本地文件夹";
  const chooseSourceButton = createElement("button", SECONDARY_BUTTON_CLASS, "选择目录");
  chooseSourceButton.type = "button";
  const registerSourceButton = createElement("button", PRIMARY_BUTTON_CLASS, "登记挂载源");
  registerSourceButton.type = "button";
  sourceForm.appendChild(sourcePathInput);
  sourceForm.appendChild(chooseSourceButton);
  sourceForm.appendChild(registerSourceButton);
  sourcesCard.appendChild(sourceForm);
  const sourceNoticeBox = createElement("p", "text-xs text-amber-600");
  sourcesCard.appendChild(sourceNoticeBox);
  const sourcesList = createElement("div", "flex flex-col gap-2");
  sourcesCard.appendChild(sourcesList);
  root.appendChild(sourcesCard);

  // ===== 其余工坊能力占位 =====
  const placeholderCard = createElement("div", CARD_CLASS);
  placeholderCard.appendChild(
    createElement("h2", "text-sm font-semibold text-slate-900", "其他工坊功能"),
  );
  const placeholderList = createElement("div", "flex flex-col gap-2");
  for (const item of PLACEHOLDERS) {
    const row = createElement(
      "div",
      "flex items-center justify-between gap-3 rounded border border-slate-200 bg-slate-50/70 px-3 py-2",
    );
    const textBox = createElement("div", "flex min-w-0 flex-col gap-0.5");
    textBox.appendChild(createElement("span", "text-xs font-medium text-slate-700", item.title));
    textBox.appendChild(createElement("span", "text-[11px] text-slate-500", item.description));
    row.appendChild(textBox);
    row.appendChild(
      createElement(
        "span",
        "rounded bg-slate-200 px-1.5 py-0.5 text-[10px] text-slate-500",
        "实现中",
      ),
    );
    placeholderList.appendChild(row);
  }
  placeholderCard.appendChild(placeholderList);
  root.appendChild(placeholderCard);

  function setSourceNotice(message: string | null): void {
    sourceNotice = message;
    sourceNoticeBox.textContent = sourceNotice ?? "";
  }

  async function pickSourceDirectory(): Promise<void> {
    chooseSourceButton.disabled = true;
    chooseSourceButton.textContent = "等待选择…";
    try {
      const path = await api.pickDirectory("选择挂载源目录");
      if (path !== null && path.length > 0) {
        sourcePathInput.value = path;
        setSourceNotice(null);
      }
    } catch (error) {
      setSourceNotice(errorMessage(error));
    } finally {
      chooseSourceButton.disabled = false;
      chooseSourceButton.textContent = "选择目录";
    }
  }

  async function loadMountSources(): Promise<void> {
    try {
      mountSources = await api.listMountSources();
    } catch (error) {
      setSourceNotice(errorMessage(error));
    }
    renderMountSources();
  }

  function renderMountSources(): void {
    clearElement(sourcesList);
    if (mountSources.length === 0) {
      sourcesList.appendChild(createElement("p", "text-xs text-slate-400", "还没有登记的挂载源"));
      return;
    }
    for (const source of mountSources) {
      const card = createElement(
        "div",
        "flex flex-col gap-1.5 rounded border border-slate-200 bg-slate-50/70 p-3",
      );
      const top = createElement("div", "flex flex-wrap items-center justify-between gap-2");
      const titleBox = createElement("div", "flex min-w-0 flex-col gap-0.5");
      titleBox.appendChild(
        createElement("span", "truncate text-xs font-medium text-slate-800", source.source_id),
      );
      titleBox.appendChild(
        createElement("span", "break-all text-[10px] text-slate-500", source.path),
      );
      top.appendChild(titleBox);
      top.appendChild(
        createElement(
          "span",
          source.available
            ? "rounded bg-emerald-100 px-1.5 py-0.5 text-[10px] text-emerald-700"
            : "rounded bg-rose-100 px-1.5 py-0.5 text-[10px] text-rose-700",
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
              "text-[11px] text-slate-700",
              `${plugin.plugin_name} · ${plugin.title} · v${plugin.version}`,
            ),
          );
        }
        card.appendChild(pluginBox);
      }
      const actions = createElement("div", "flex flex-wrap items-center gap-1.5");
      const rescanButton = createElement("button", SECONDARY_BUTTON_CLASS, "重新扫描");
      rescanButton.type = "button";
      rescanButton.addEventListener("click", () => {
        void (async () => {
          try {
            const updated = await api.rescanMountSource(source.source_id);
            await loadMountSources();
            setSourceNotice(`已重新扫描 ${source.source_id}：${updated.plugins.length} 个插件`);
            hooks.onDataChanged();
          } catch (error) {
            setSourceNotice(errorMessage(error));
          }
        })();
      });
      const removeButton = createElement("button", DANGER_BUTTON_CLASS, "移除挂载源");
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
            hooks.onDataChanged();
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
      setSourceNotice("请先点击“选择目录”选择本地目录");
      return;
    }
    try {
      const source = await api.registerMountSource(path);
      sourcePathInput.value = "";
      await loadMountSources();
      setSourceNotice(
        `已登记挂载源：${source.source_id}（扫描到 ${source.plugins.length} 个插件）`,
      );
      hooks.onDataChanged();
    } catch (error) {
      setSourceNotice(errorMessage(error));
    }
  }

  chooseSourceButton.addEventListener("click", () => {
    void pickSourceDirectory();
  });
  registerSourceButton.addEventListener("click", () => {
    void registerMountSource();
  });

  async function refresh(): Promise<void> {
    await loadMountSources();
  }

  renderMountSources();
  return { element: root, refresh };
}
