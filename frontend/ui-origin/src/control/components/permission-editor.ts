// 控制中心插件授权面板：逐条批准网络主机、按目录勾选工作区读写范围并调整存储配额。

import type { AuthRecord } from "@cogx/shared/types/AuthRecord";
import type { PluginPermissions } from "@cogx/shared/types/PluginPermissions";
import { errorMessage } from "@cogx/ui-api";
import type { HostApi } from "@cogx/ui-api";
import { t } from "@src/i18n";
import { clearElement, createElement } from "@src/ui/dom";

interface EditorState {
  loaded: boolean;
  loading: boolean;
  record: AuthRecord;
  declared: PluginPermissions | null;
  browsePath: string;
  dirs: string[];
  message: string | null;
}

// 默认授权记录：未授权 + 1024 MB，加载前占位使用。
function defaultRecord(): AuthRecord {
  return {
    network: [],
    workspace: { read: [], write: [] },
    csp: { static: false },
    quota_mb: 1024,
  };
}

// 取相对目录路径的最后一段用于展示。
function displayName(path: string): string {
  if (path.length === 0) {
    return t("permissionEditor.workspaceRoot");
  }
  const segments = path.split("/");
  return segments[segments.length - 1] ?? path;
}

// 推平父目录路径；根目录返回空串。
function parentPath(path: string): string {
  const index = path.lastIndexOf("/");
  if (index === -1) {
    return "";
  }
  return path.slice(0, index);
}

/// 创建可折叠的插件授权编辑器：首次展开才读取授权记录与目录列表。
export function createPermissionEditor(
  api: HostApi,
  workspaceId: string,
  pluginId: string,
): HTMLElement {
  const details = createElement(
    "details",
    "mt-1 rounded border border-slate-200 bg-slate-50 px-2 py-1",
  );
  const summary = createElement(
    "summary",
    "cursor-pointer select-none text-[11px] text-slate-700",
    t("permissionEditor.summary"),
  );
  details.appendChild(summary);
  const body = createElement("div", "mt-2 flex flex-col gap-2 text-[11px]");
  details.appendChild(body);

  const state: EditorState = {
    loaded: false,
    loading: false,
    record: defaultRecord(),
    declared: null,
    browsePath: "",
    dirs: [],
    message: null,
  };

  async function loadDirs(path: string): Promise<void> {
    state.browsePath = path;
    const result = await api.permission.list_dirs({ workspace_id: workspaceId, path });
    state.dirs = result.dirs;
  }

  async function load(): Promise<void> {
    state.loading = true;
    state.message = null;
    render();
    try {
      const [recordResult, detail] = await Promise.all([
        api.permission.detail({ workspace_id: workspaceId, plugin_id: pluginId }),
        api.plugin.detail({ workspace_id: workspaceId, plugin_id: pluginId }),
      ]);
      state.record = recordResult.record;
      state.declared = detail.plugin.meta?.permissions ?? null;
      await loadDirs(state.browsePath);
      state.loaded = true;
    } catch (error) {
      state.message = errorMessage(error);
    } finally {
      state.loading = false;
      render();
    }
  }

  async function run(operation: () => Promise<void>): Promise<void> {
    try {
      await operation();
    } catch (error) {
      state.message = errorMessage(error);
    }
    render();
  }

  function hasGrant(access: "read" | "write", path: string): boolean {
    const grants = access === "read" ? state.record.workspace.read : state.record.workspace.write;
    return grants.includes(path);
  }

  function renderNetworkSection(): HTMLElement {
    const section = createElement("div", "flex flex-col gap-1");
    section.appendChild(
      createElement("p", "font-medium text-slate-700", t("permissionEditor.network")),
    );
    const declared = state.declared?.network ?? [];
    if (declared.length === 0) {
      section.appendChild(createElement("p", "text-slate-500", t("permissionEditor.noNetwork")));
      return section;
    }
    for (const item of declared) {
      const host = item.host.trim().toLowerCase();
      const row = createElement("label", "flex items-start gap-1.5");
      const checkbox = createElement("input");
      checkbox.type = "checkbox";
      checkbox.checked = state.record.network.includes(host);
      checkbox.addEventListener("change", () => {
        const allowed = checkbox.checked;
        void run(async () => {
          const result = await api.permission.set({
            workspace_id: workspaceId,
            plugin_id: pluginId,
            network: { host, allowed },
          });
          state.record = result.record;
          state.message = t("permissionEditor.networkUpdated", { host });
        });
      });
      const textBox = createElement("span", "flex flex-col");
      textBox.appendChild(createElement("span", "text-slate-800", item.host));
      const reasonText =
        item.reason !== null && item.reason !== undefined && item.reason.length > 0
          ? item.reason
          : t("permissionEditor.noReason");
      textBox.appendChild(createElement("span", "text-[10px] text-slate-500", reasonText));
      row.appendChild(checkbox);
      row.appendChild(textBox);
      section.appendChild(row);
    }
    return section;
  }

  function renderGrantRow(access: "read" | "write", directory: string): HTMLElement {
    const row = createElement("div", "flex items-center justify-between gap-1");
    row.appendChild(
      createElement(
        "span",
        "truncate text-slate-700",
        t("permissionEditor.accessGrant", { access, dir: displayName(directory) }),
      ),
    );
    const remove = createElement(
      "button",
      "shrink-0 rounded border border-rose-300 px-1.5 py-0.5 text-[10px] text-rose-600 hover:bg-rose-50",
      t("permissionEditor.remove"),
    );
    remove.addEventListener("click", () => {
      void run(async () => {
        const result = await api.permission.set({
          workspace_id: workspaceId,
          plugin_id: pluginId,
          workspace: { access, path: directory, allowed: false },
        });
        state.record = result.record;
        state.message = t("permissionEditor.revokedNotice", {
          access,
          dir: displayName(directory),
        });
      });
    });
    row.appendChild(remove);
    return row;
  }

  function renderWorkspaceSection(): HTMLElement {
    const section = createElement("div", "flex flex-col gap-1");
    section.appendChild(
      createElement("p", "font-medium text-slate-700", t("permissionEditor.workspaceFiles")),
    );
    const declared = state.declared?.workspace ?? [];
    if (declared.length === 0) {
      section.appendChild(
        createElement("p", "text-slate-500", t("permissionEditor.noWorkspacePerm")),
      );
      return section;
    }
    const hasRead = declared.some((item) => item.access === "read");
    const hasWrite = declared.some((item) => item.access === "write");
    for (const item of declared) {
      const reasonText =
        item.reason !== null && item.reason !== undefined && item.reason.length > 0
          ? item.reason
          : t("permissionEditor.noReason");
      const reason = t("permissionEditor.reasonSuffix", { reason: reasonText });
      section.appendChild(
        createElement(
          "p",
          "text-[10px] text-slate-500",
          t("permissionEditor.declared", { access: item.access, reason }),
        ),
      );
    }

    const readGrants = state.record.workspace.read;
    const writeGrants = state.record.workspace.write;
    if (readGrants.length > 0) {
      section.appendChild(createElement("p", "text-slate-500", t("permissionEditor.readGrants")));
      for (const directory of readGrants) {
        section.appendChild(renderGrantRow("read", directory));
      }
    }
    if (writeGrants.length > 0) {
      section.appendChild(createElement("p", "text-slate-500", t("permissionEditor.writeGrants")));
      for (const directory of writeGrants) {
        section.appendChild(renderGrantRow("write", directory));
      }
    }

    // 目录浏览器：逐级进入，再把当前目录加入 read/write 授权。
    const browser = createElement(
      "div",
      "mt-1 flex flex-col gap-1 rounded border border-slate-200 bg-white p-1.5",
    );
    const browserTop = createElement("div", "flex items-center justify-between gap-1");
    browserTop.appendChild(
      createElement(
        "span",
        "truncate text-slate-700",
        t("permissionEditor.browsing", { dir: displayName(state.browsePath) }),
      ),
    );
    const navBox = createElement("div", "flex shrink-0 gap-1");
    if (state.browsePath.length > 0) {
      const up = createElement(
        "button",
        "rounded border border-slate-300 bg-white px-1.5 py-0.5 text-[10px] text-slate-700 hover:border-sky-500",
        t("permissionEditor.up"),
      );
      up.addEventListener("click", () => {
        void run(async () => {
          await loadDirs(parentPath(state.browsePath));
          state.message = null;
        });
      });
      navBox.appendChild(up);
    }
    if (hasRead && !hasGrant("read", state.browsePath)) {
      const grantRead = createElement(
        "button",
        "rounded border border-sky-300 px-1.5 py-0.5 text-[10px] text-sky-700 hover:bg-sky-50",
        t("permissionEditor.grantRead"),
      );
      grantRead.addEventListener("click", () => {
        const path = state.browsePath;
        void run(async () => {
          const result = await api.permission.set({
            workspace_id: workspaceId,
            plugin_id: pluginId,
            workspace: { access: "read", path, allowed: true },
          });
          state.record = result.record;
          state.message = t("permissionEditor.readGranted", { dir: displayName(path) });
        });
      });
      navBox.appendChild(grantRead);
    }
    if (hasWrite && !hasGrant("write", state.browsePath)) {
      const grantWrite = createElement(
        "button",
        "rounded border border-sky-300 px-1.5 py-0.5 text-[10px] text-sky-700 hover:bg-sky-50",
        t("permissionEditor.grantWrite"),
      );
      grantWrite.addEventListener("click", () => {
        const path = state.browsePath;
        void run(async () => {
          const result = await api.permission.set({
            workspace_id: workspaceId,
            plugin_id: pluginId,
            workspace: { access: "write", path, allowed: true },
          });
          state.record = result.record;
          state.message = t("permissionEditor.writeGranted", { dir: displayName(path) });
        });
      });
      navBox.appendChild(grantWrite);
    }
    browserTop.appendChild(navBox);
    browser.appendChild(browserTop);

    if (state.dirs.length === 0) {
      browser.appendChild(
        createElement("p", "text-[10px] text-slate-500", t("permissionEditor.noSubdirs")),
      );
    }
    for (const directory of state.dirs) {
      const entry = createElement(
        "button",
        "truncate text-left text-[11px] text-slate-700 hover:text-sky-700",
        `${displayName(directory)}/`,
      );
      entry.addEventListener("click", () => {
        void run(async () => {
          await loadDirs(directory);
          state.message = null;
        });
      });
      browser.appendChild(entry);
    }
    section.appendChild(browser);
    return section;
  }

  function renderQuotaSection(): HTMLElement {
    const section = createElement("div", "flex items-center gap-1.5");
    section.appendChild(createElement("span", "text-slate-700", t("permissionEditor.quotaLabel")));
    const input = createElement(
      "input",
      "w-20 rounded border border-slate-300 bg-white px-1 py-0.5 text-[11px] text-slate-900",
    );
    input.type = "number";
    input.min = "1";
    input.value = String(state.record.quota_mb);
    const save = createElement(
      "button",
      "rounded border border-slate-300 bg-white px-1.5 py-0.5 text-[10px] text-slate-700 hover:border-sky-500",
      t("permissionEditor.save"),
    );
    save.addEventListener("click", () => {
      const quota = Number.parseInt(input.value, 10);
      if (!Number.isFinite(quota) || quota < 1) {
        state.message = t("permissionEditor.quotaInvalid");
        render();
        return;
      }
      void run(async () => {
        const result = await api.permission.set({
          workspace_id: workspaceId,
          plugin_id: pluginId,
          quota_mb: quota,
        });
        state.record = result.record;
        state.message = t("permissionEditor.quotaUpdated", { quota });
      });
    });
    section.appendChild(input);
    section.appendChild(save);
    return section;
  }

  function render(): void {
    clearElement(body);
    if (!state.loaded) {
      body.appendChild(
        createElement(
          "p",
          "text-slate-500",
          state.loading ? t("permissionEditor.loadingPerm") : t("permissionEditor.expandToLoad"),
        ),
      );
      if (state.message !== null) {
        body.appendChild(createElement("p", "text-rose-300", state.message));
      }
      return;
    }
    body.appendChild(renderNetworkSection());
    body.appendChild(renderWorkspaceSection());
    body.appendChild(renderQuotaSection());
    if (state.message !== null) {
      body.appendChild(createElement("p", "text-[10px] text-sky-300", state.message));
    }
  }

  // 首次展开触发加载；再次展开直接显示已加载内容。
  details.addEventListener("toggle", () => {
    if (details.open && !state.loaded && !state.loading) {
      void load();
    }
  });

  window.addEventListener("cogx-language-changed", () => {
    summary.textContent = t("permissionEditor.summary");
    render();
  });

  render();
  return details;
}
