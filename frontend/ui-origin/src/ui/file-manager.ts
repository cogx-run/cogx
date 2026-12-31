// 内置文件管理器名称：从启动器列表中的内置 explorer 项取当前平台显示名（Windows 资源管理器、macOS 访达、其它平台文件管理器）。
// 只在 use-workspace-file-open 拉取启动器后写入一次，文件右键菜单与预览窗口直接读取，避免各调用点层层传参。

import { ref } from "vue";
import type { LauncherView } from "@cogx/shared/types/LauncherView";

/// 当前平台内置文件管理器的显示名；尚未加载启动器时为空，由调用方回退到本地化通用名称。
export const fileManagerName = ref<string | null>(null);

/// 用最新启动器列表刷新内置文件管理器显示名。
export function syncFileManagerName(launchers: LauncherView[]): void {
  const builtin = launchers.find(
    (launcher) => launcher.launcher_id === "explorer" && launcher.sources.includes("builtin"),
  );
  fileManagerName.value = builtin !== undefined ? builtin.name : null;
}
