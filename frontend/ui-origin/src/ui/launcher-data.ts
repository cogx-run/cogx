// 程序启动器数据加载：统一列表读取与首次自动扫描规则，控制中心各页面与工作区窗口共用。

import type { LauncherListResult } from "@cogx/shared/types/LauncherListResult";
import type { HostApi } from "@cogx/ui-api";

/// 加载启动器列表；`autoScan` 为真且尚未扫描过系统应用时自动扫描一次并返回最新结果。
export async function fetchLaunchers(
  api: HostApi,
  options: { autoScan?: boolean } = {},
): Promise<LauncherListResult> {
  const result = await api.launcher.list();
  if (options.autoScan === true && !result.scanned) {
    return api.launcher.scan();
  }
  return result;
}
