// window.cogx 完整 API 实现占位（后续填充）。
// 涵盖 storage / workspace / bus / timer / solo 等全部运行时方法。
// 类型定义直接导出，宿主 view 可从 cogx-api workspace 包引用。

export type CogxPluginId = string;
export type CogxWorkspaceId = string;
export type CogxPluginMode = "dock" | "solo";

export interface CogxApi {
  readonly version: string;
  readonly pluginId: CogxPluginId;
  readonly workspaceId: CogxWorkspaceId;
}

declare global {
  interface Window {
    cogx?: CogxApi;
  }
}
