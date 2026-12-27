// 外壳标签条的数据结构：控制中心全域切换器与工作区插件/预设/文件标签共用。

import type { Component } from "vue";

/// 单个标签：稳定标识、展示标题、可选图标与是否显示关闭按钮。
export interface ShellTab {
  id: string;
  title: string;
  closable?: boolean;
  /// 标题前的可选图标组件。
  icon?: Component;
  /// 仅显示图标（图标标签宽度更紧凑，标题仍用于提示与无障碍）。
  iconOnly?: boolean;
}
