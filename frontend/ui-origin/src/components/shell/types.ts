// 外壳标签条的数据结构：控制中心页面与工作区插件/预设/文件标签共用。

/// 单个标签：稳定标识、展示标题与是否显示关闭按钮。
export interface ShellTab {
  id: string;
  title: string;
  closable?: boolean;
}
