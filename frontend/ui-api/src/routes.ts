// 宿主 API 声明式路由树：把命名空间结构映射到 wire 方法名，客户端据此自动生成强类型方法。

import type { HostMethodMap } from "./host-method-map";

/// 路由树节点：叶子为宿主 wire 方法名，分支为子命名空间。
export type RouteTree<Method extends keyof HostMethodMap = keyof HostMethodMap> = {
  readonly [key: string]: Method | RouteTree<Method>;
};

/// 单个方法调用签名：无参方法省略参数，全可选入参允许省略，必填入参必须传入。
export type MethodArgs<Params> = [Params] extends [void]
  ? []
  : {} extends Params
    ? [params?: Params]
    : [params: Params];

/// 由方法映射推导出的强类型调用函数。
export type MethodFn<Method extends keyof HostMethodMap> = (
  ...args: MethodArgs<HostMethodMap[Method]["params"]>
) => Promise<HostMethodMap[Method]["result"]>;

/// 由路由树递归推导的运行时 API 类型。
export type ApiFromRoutes<Tree extends RouteTree> = {
  readonly [Key in keyof Tree]: Tree[Key] extends keyof HostMethodMap
    ? MethodFn<Tree[Key]>
    : Tree[Key] extends RouteTree
      ? ApiFromRoutes<Tree[Key]>
      : never;
};

/// 宿主 ui-api 路由表：键名即前端命名空间与方法名。
export const routes = {
  workspace: {
    list: "workspace.list",
    detail: "workspace.detail",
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
    files: {
      list: "workspace.files.list",
      read: "workspace.files.read",
      search: "workspace.files.search",
      open: "workspace.files.open",
      open_with: "workspace.files.open_with",
      open_window: "workspace.files.open_window",
      reveal: "workspace.files.reveal",
    },
    tabs: {
      list: "workspace.tabs.list",
      activate: "workspace.tabs.activate",
      close: "workspace.tabs.close",
      reorder: "workspace.tabs.reorder",
      close_all: "workspace.tabs.close_all",
    },
  },
  data: {
    report: "data.report",
    residuals: "data.residuals",
    cleanup: "data.cleanup",
    clear_site_data: "data.clear_site_data",
  },
  plugin: {
    list: "plugin.list",
    detail: "plugin.detail",
    update: "plugin.update",
    run: "plugin.run",
    close: "plugin.close",
    restart: "plugin.restart",
    delete: "plugin.delete",
    clone: "plugin.clone",
    open_source_dir: "plugin.open_source_dir",
    config: {
      get: "plugin.config.get",
      save: "plugin.config.save",
    },
    instances: {
      list: "plugin.instances.list",
    },
    window: {
      get: "plugin.window.get",
      update: "plugin.window.update",
      center: "plugin.window.center",
      devtools: "plugin.window.devtools",
    },
  },
  import: {
    prepare: "import.prepare",
    commit: "import.commit",
    from_paths: "import.from_paths",
    clipboard: "import.clipboard",
  },
  backup: {
    list: "backup.list",
    restore: "backup.restore",
    delete: "backup.delete",
    cleanup: "backup.cleanup",
  },
  preset: {
    list: "preset.list",
    detail: "preset.detail",
    save: "preset.save",
    delete: "preset.delete",
    run: "preset.run",
    close: "preset.close",
    reopen_slot: "preset.reopen_slot",
  },
  dock: {
    get: "dock.get",
    save: "dock.save",
  },
  wallpaper: {
    list: "wallpaper.list",
    update: "wallpaper.update",
    start: "wallpaper.start",
    stop: "wallpaper.stop",
  },
  permission: {
    list: "permission.list",
    detail: "permission.detail",
    list_entries: "permission.list_entries",
    open_dialog: "permission.open_dialog",
    save: "permission.save",
  },
  trash: {
    list: "trash.list",
    soft_delete: "trash.soft_delete",
    restore: "trash.restore",
    purge: "trash.purge",
    empty: "trash.empty",
  },
  log: {
    list: "log.list",
    filters: "log.filters",
    export: "log.export",
    open_dir: "log.open_dir",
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
    autostart: {
      get: "system.autostart.get",
      set: "system.autostart.set",
    },
    system_proxy: {
      get: "system.system_proxy.get",
    },
  },
  detail: {
    open: "detail.open",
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
  source: {
    list: "source.list",
    register: "source.register",
    rescan: "source.rescan",
    rename: "source.rename",
    open_dir: "source.open_dir",
    remove: "source.remove",
  },
  helper: {
    docs: "helper.docs",
    copy: "helper.copy",
  },
  theme: {
    list: "theme.list",
    detail: "theme.detail",
    select: "theme.select",
    clone: "theme.clone",
    delete: "theme.delete",
    schedule: {
      save: "theme.schedule.save",
    },
    context: {
      update: "theme.context.update",
    },
  },
  ui: {
    list: "ui.list",
    detail: "ui.detail",
    select: "ui.select",
    open_control_settings: "ui.open_control_settings",
    open_workshop: "ui.open_workshop",
  },
  window: {
    minimize: "window.minimize",
    toggle_maximize: "window.toggle_maximize",
    close: "window.close",
    start_dragging: "window.start_dragging",
    start_resize_dragging: "window.start_resize_dragging",
    set_always_on_top: "window.set_always_on_top",
    get_state: "window.get_state",
    devtools: {
      open: "window.devtools.open",
    },
  },
  dialog: {
    pick_directory: "dialog.pick_directory",
    pick_files: "dialog.pick_files",
    native_alert: "dialog.native_alert",
    resolve: "dialog.resolve",
  },
} as const satisfies RouteTree;

/// 由路由表推导出的基础 API 类型。
export type HostApiFromRoutes = ApiFromRoutes<typeof routes>;
