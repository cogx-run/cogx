// 宿主 ui-api 路由表：域与动作两层结构，每个动作对应一个宿主事件名。
// 事件名与 Rust `HOST_EVENTS` 一致，由生成的事件表校验覆盖。

import type { HostMethodMap } from "./host-method-map";

/// 路由树节点：叶子为宿主事件名，分支为域。
export type RouteTree<Method extends keyof HostMethodMap = keyof HostMethodMap> = {
  readonly [key: string]: Method | RouteTree<Method>;
};

/// 单个事件调用签名：无参事件省略入参，全可选入参允许省略，必填入参必须传入。
export type MethodArgs<Data> = [Data] extends [void]
  ? []
  : {} extends Data
    ? [data?: Data]
    : [data: Data];

/// 由事件映射推导出的强类型调用函数。
export type MethodFn<Method extends keyof HostMethodMap> = (
  ...args: MethodArgs<HostMethodMap[Method]["data"]>
) => Promise<HostMethodMap[Method]["result"]>;

/// 由路由树递归推导的运行时 API 类型。
export type ApiFromRoutes<Tree extends RouteTree> = {
  readonly [Key in keyof Tree]: Tree[Key] extends keyof HostMethodMap
    ? MethodFn<Tree[Key]>
    : Tree[Key] extends RouteTree
      ? ApiFromRoutes<Tree[Key]>
      : never;
};

/// 宿主 ui-api 路由表：键名即前端域与动作名。
export const routes = {
  workspace: {
    list: "workspace.list",
    get: "workspace.get",
    check_path: "workspace.check_path",
    create: "workspace.create",
    update: "workspace.update",
    delete: "workspace.delete",
    open: "workspace.open",
    close: "workspace.close",
    move: "workspace.move",
    relocate: "workspace.relocate",
    reorder: "workspace.reorder",
    open_dir: "workspace.open_dir",
  },
  file: {
    list: "file.list",
    create: "file.create",
    read: "file.read",
    search: "file.search",
    open: "file.open",
    open_with: "file.open_with",
    reveal: "file.reveal",
  },
  plugin: {
    list: "plugin.list",
    get: "plugin.get",
    update: "plugin.update",
    get_config: "plugin.get_config",
    save_config: "plugin.save_config",
    run: "plugin.run",
    close: "plugin.close",
    restart: "plugin.restart",
    delete: "plugin.delete",
    clone: "plugin.clone",
    reveal: "plugin.reveal",
  },
  instance: {
    list: "instance.list",
    get_window: "instance.get_window",
    set_window: "instance.set_window",
    center: "instance.center",
    devtools: "instance.devtools",
  },
  preset: {
    list: "preset.list",
    get: "preset.get",
    save: "preset.save",
    delete: "preset.delete",
    run: "preset.run",
    close: "preset.close",
    reopen: "preset.reopen",
  },
  theme: {
    list: "theme.list",
    get: "theme.get",
    select: "theme.select",
    save_schedule: "theme.save_schedule",
    clone: "theme.clone",
    delete: "theme.delete",
  },
  ui: {
    select: "ui.select",
    list: "ui.list",
    get: "ui.get",
  },
  data: {
    report: "data.report",
    residuals: "data.residuals",
    cleanup: "data.cleanup",
    clear_site_data: "data.clear_site_data",
  },
  permission: {
    list: "permission.list",
    get: "permission.get",
    entries: "permission.entries",
    save: "permission.save",
  },
  trash: {
    list: "trash.list",
    delete: "trash.delete",
    restore: "trash.restore",
    purge: "trash.purge",
    empty: "trash.empty",
  },
  backup: {
    list: "backup.list",
    restore: "backup.restore",
    delete: "backup.delete",
    cleanup: "backup.cleanup",
  },
  import: {
    prepare: "import.prepare",
    commit: "import.commit",
    from_paths: "import.from_paths",
    from_clipboard: "import.from_clipboard",
  },
  source: {
    list: "source.list",
    register: "source.register",
    scan: "source.scan",
    rename: "source.rename",
    reveal: "source.reveal",
    remove: "source.remove",
  },
  launcher: {
    list: "launcher.list",
    scan: "launcher.scan",
    launch: "launcher.launch",
    unhide: "launcher.unhide",
    add: "launcher.add",
    update: "launcher.update",
    delete: "launcher.delete",
  },
  wallpaper: {
    list: "wallpaper.list",
    update: "wallpaper.update",
    start: "wallpaper.start",
    stop: "wallpaper.stop",
  },
  log: {
    list: "log.list",
    filters: "log.filters",
    export: "log.export",
    reveal: "log.reveal",
    cleanup: "log.cleanup",
  },
  cache: {
    list: "cache.list",
    clean: "cache.clean",
  },
  settings: {
    get: "settings.get",
    update: "settings.update",
  },
  system: {
    get_autostart: "system.get_autostart",
    set_autostart: "system.set_autostart",
    get_proxy: "system.get_proxy",
  },
  helper: {
    docs: "helper.docs",
    copy_prompt: "helper.copy_prompt",
    download_types: "helper.download_types",
  },
  shortcut: {
    list: "shortcut.list",
    update: "shortcut.update",
    reset: "shortcut.reset",
  },
  dock: {
    get: "dock.get",
    save: "dock.save",
  },
  window: {
    open_devtools: "window.open_devtools",
    minimize: "window.minimize",
    toggle_maximize: "window.toggle_maximize",
    close: "window.close",
    start_dragging: "window.start_dragging",
    start_resize_dragging: "window.start_resize_dragging",
    set_always_on_top: "window.set_always_on_top",
    get_state: "window.get_state",
  },
  tab: {
    list: "tab.list",
    activate: "tab.activate",
    close: "tab.close",
    close_all: "tab.close_all",
    reorder: "tab.reorder",
  },
  dialog: {
    pick_directory: "dialog.pick_directory",
    pick_files: "dialog.pick_files",
    alert: "dialog.alert",
    resolve: "dialog.resolve",
  },
  view: {
    open_preview: "view.open_preview",
    open_detail: "view.open_detail",
    open_control_settings: "view.open_control_settings",
    open_workshop: "view.open_workshop",
    theme_context: "view.theme_context",
    open_permission: "view.open_permission",
  },
} as const;
