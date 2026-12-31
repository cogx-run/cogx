// 工作区打开方式组合式：加载程序启动器与打开规则，并按程序能力计算文件与目录的生效打开方式。

import { ref } from "vue";
import type { Ref } from "vue";
import type { HostClient } from "@cogx/ui-api";
import type { FileOpenPreferences } from "@cogx/shared/types/FileOpenPreferences";
import type { LauncherView } from "@cogx/shared/types/LauncherView";
import { fileExtensionOf, findFileOpenRule, launcherOpensExtension } from "@src/ui/file-open";
import { syncFileManagerName } from "@src/ui/file-manager";

/// 工作区文件打开动作集合。
export interface WorkspaceFileOpenActions {
  /// 全部程序启动器。
  launchers: Ref<LauncherView[]>;
  /// 工作区打开方式规则。
  fileOpen: Ref<FileOpenPreferences>;
  /// 加载程序启动器与工作区规则。
  load(): Promise<void>;
  /// 取指定文件生效的打开方式启动器列表：通用打开方式（支持该后缀）在前，后缀规则在后，去重保序。
  openersFor(path: string): LauncherView[];
  /// 取目录生效的打开方式启动器列表：通用打开方式（同时支持文件与目录）在前，目录打开方式在后，去重保序。
  directoryOpeners(): LauncherView[];
  /// 用指定启动器打开文件或目录。
  openWith(path: string, launcherId: string): Promise<void>;
  /// 用系统默认程序打开文件或目录。
  openWithSystem(path: string): Promise<void>;
  /// 在系统文件管理器中显示并选中文件或目录。
  reveal(path: string): Promise<void>;
  /// 在独立窗口打开文件。
  openWindow(path: string): Promise<void>;
}

// 判断启动器是否支持打开指定后缀的文件：无后缀只接受通配程序。
function launcherSupportsFile(launcher: LauncherView, extension: string | null): boolean {
  if (launcher.open_files.length === 0) {
    return false;
  }
  if (launcher.open_files.includes("*")) {
    return true;
  }
  if (extension === null) {
    return false;
  }
  return launcherOpensExtension(launcher, extension);
}

/// 创建指定工作区的文件打开动作集合。
export function useWorkspaceFileOpen(
  client: HostClient,
  workspaceId: string,
): WorkspaceFileOpenActions {
  const launchers = ref<LauncherView[]>([]);
  const fileOpen = ref<FileOpenPreferences>({
    default_launchers: [],
    directory_launchers: [],
    rules: [],
  });

  async function load(): Promise<void> {
    const [launcherResult, detail] = await Promise.all([
      client.api.launcher.list(),
      client.api.workspace.detail({ workspace_id: workspaceId }),
    ]);
    launchers.value = launcherResult.launchers;
    syncFileManagerName(launcherResult.launchers);
    fileOpen.value = detail.workspace.preferences.file_open;
  }

  // 按标识顺序映射为启动器，缺失或去重后跳过。
  function resolveLaunchers(
    ids: string[],
    accept: (launcher: LauncherView) => boolean,
  ): LauncherView[] {
    const result: LauncherView[] = [];
    const used = new Set<string>();
    for (const id of ids) {
      if (used.has(id)) {
        continue;
      }
      const launcher = launchers.value.find((item) => item.launcher_id === id);
      if (launcher === undefined || !accept(launcher)) {
        continue;
      }
      used.add(id);
      result.push(launcher);
    }
    return result;
  }

  function openersFor(path: string): LauncherView[] {
    const extension = fileExtensionOf(path);
    const rule = findFileOpenRule(fileOpen.value, extension);
    const ids: string[] = [...fileOpen.value.default_launchers];
    if (rule !== null) {
      for (const id of rule.launchers) {
        if (!ids.includes(id)) {
          ids.push(id);
        }
      }
    }
    return resolveLaunchers(ids, (launcher) => launcherSupportsFile(launcher, extension));
  }

  function directoryOpeners(): LauncherView[] {
    const ids: string[] = [];
    for (const id of fileOpen.value.default_launchers) {
      if (!ids.includes(id)) {
        ids.push(id);
      }
    }
    for (const id of fileOpen.value.directory_launchers) {
      if (!ids.includes(id)) {
        ids.push(id);
      }
    }
    return resolveLaunchers(ids, (launcher) => {
      if (!launcher.open_directory) {
        return false;
      }
      // 通用打开方式只纳入可同时打开文件与目录的程序；目录打开方式只要求可打开目录。
      if (fileOpen.value.default_launchers.includes(launcher.launcher_id)) {
        return launcher.open_files.length > 0;
      }
      return true;
    });
  }

  async function openWith(path: string, launcherId: string): Promise<void> {
    await client.api.workspace.files.open_with({
      workspace_id: workspaceId,
      path,
      launcher_id: launcherId,
    });
  }

  async function openWithSystem(path: string): Promise<void> {
    await client.api.workspace.files.open_with({ workspace_id: workspaceId, path });
  }

  async function reveal(path: string): Promise<void> {
    await client.api.workspace.files.reveal({ workspace_id: workspaceId, path });
  }

  async function openWindow(path: string): Promise<void> {
    await client.api.workspace.files.open_window({ workspace_id: workspaceId, path });
  }

  return {
    launchers,
    fileOpen,
    load,
    openersFor,
    directoryOpeners,
    openWith,
    openWithSystem,
    reveal,
    openWindow,
  };
}
