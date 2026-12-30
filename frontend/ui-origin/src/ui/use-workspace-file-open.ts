// 工作区文件打开配置组合式：加载启动器与文件规则，并提供按后缀打开、系统默认打开与独立窗口打开。

import { ref } from "vue";
import type { Ref } from "vue";
import type { HostClient } from "@cogx/ui-api";
import type { FileOpenPreferences } from "@cogx/shared/types/FileOpenPreferences";
import type { LauncherView } from "@cogx/shared/types/LauncherView";
import { fileExtensionOf, findFileOpenRule } from "@src/ui/file-open";

/// 工作区文件打开动作集合。
export interface WorkspaceFileOpenActions {
  /// 全部启动器。
  launchers: Ref<LauncherView[]>;
  /// 工作区文件打开规则。
  fileOpen: Ref<FileOpenPreferences>;
  /// 加载启动器与工作区规则。
  load(): Promise<void>;
  /// 取指定文件生效的启动器列表：通用打开方式在前，后缀规则在后。
  openersFor(path: string): LauncherView[];
  /// 用指定启动器打开文件。
  openWith(path: string, launcherId: string): Promise<void>;
  /// 用系统默认程序打开文件。
  openWithSystem(path: string): Promise<void>;
  /// 在系统文件管理器中显示并选中文件。
  reveal(path: string): Promise<void>;
  /// 在独立窗口打开文件。
  openWindow(path: string): Promise<void>;
}

/// 创建指定工作区的文件打开动作集合。
export function useWorkspaceFileOpen(
  client: HostClient,
  workspaceId: string,
): WorkspaceFileOpenActions {
  const launchers = ref<LauncherView[]>([]);
  const fileOpen = ref<FileOpenPreferences>({ default_launchers: [], rules: [] });

  async function load(): Promise<void> {
    const [launcherResult, detail] = await Promise.all([
      client.api.launcher.list(),
      client.api.workspace.detail({ workspace_id: workspaceId }),
    ]);
    launchers.value = launcherResult.launchers;
    fileOpen.value = detail.workspace.preferences.file_open;
  }

  function openersFor(path: string): LauncherView[] {
    const rule = findFileOpenRule(fileOpen.value, fileExtensionOf(path));
    const ids: string[] = [...fileOpen.value.default_launchers];
    if (rule !== null) {
      for (const id of rule.launchers) {
        if (!ids.includes(id)) {
          ids.push(id);
        }
      }
    }
    const result: LauncherView[] = [];
    for (const id of ids) {
      const launcher = launchers.value.find((item) => item.launcher_id === id);
      if (launcher !== undefined) {
        result.push(launcher);
      }
    }
    return result;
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

  return { launchers, fileOpen, load, openersFor, openWith, openWithSystem, reveal, openWindow };
}
