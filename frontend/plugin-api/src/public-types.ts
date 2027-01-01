// plugin-api 唯一公共类型入口：window.cogx 对外契约。
// 本文件必须自包含（不导入其它模块），以便构建脚本直接生成 cogx.d.ts 给插件开发者与 IDE 使用。

/** JSON 值：插件 API 中跨端传递的普通数据统一使用该类型。 */
export type JsonValue =
  | number
  | string
  | boolean
  | JsonValue[]
  | { [key: string]: JsonValue }
  | null;

/** 界面语言代码。 */
export type UiLanguage = "zh-cn" | "en";

/** 与宿主统一的十七个标准错误码。 */
export type ErrorCode =
  | "PERMISSION_DENIED"
  | "NOT_FOUND"
  | "INVALID_ARGUMENT"
  | "NOT_SUPPORTED"
  | "TOO_LARGE"
  | "TOO_MANY"
  | "RATE_LIMITED"
  | "DISCONNECTED"
  | "TIMEOUT"
  | "NETWORK_ERROR"
  | "INTERNAL"
  | "SHORTCUT_INVALID"
  | "SHORTCUT_MODIFIER_REQUIRED"
  | "SHORTCUT_RESERVED"
  | "SHORTCUT_DUPLICATE"
  | "SHORTCUT_EVENT_INVALID"
  | "SHORTCUT_LIMIT_EXCEEDED";

/** 所有异步 API 失败时抛出的结构化错误：只包含 code 与 message。 */
export interface CogxApiError extends Error {
  code: ErrorCode;
}

/** 当前插件实际获得的授权快照；只读。 */
export interface CogxAuth {
  readonly network: readonly string[];
  readonly workspace: {
    readonly read: readonly string[];
    readonly write: readonly string[];
  };
  readonly csp: {
    readonly static: boolean;
  };
  readonly quotaMb: number;
}

/** `cogx.instance` 的只读实例上下文：身份字段固定，语言与授权实时更新。 */
export interface CogxInstance {
  readonly workspaceId: string;
  readonly pluginId: string;
  readonly source: string;
  readonly pluginName: string;
  readonly mode: string;
  readonly language: UiLanguage;
  readonly auth: CogxAuth;
}

/** 插件快捷键作用域：`global` 进入控制中心快捷键管理，`plugin` 只在插件页面聚焦时生效。 */
export type PluginShortcutScope = "global" | "plugin";

/** 插件在 `#cogx-meta` 的 `shortcuts` 中声明的一项快捷键事件。 */
export interface PluginShortcutMeta {
  readonly id: string;
  readonly title: string;
  readonly scope: PluginShortcutScope;
  readonly default: string | null;
}

/** 快捷键事件处理器：同步或异步执行，单个处理器异常不影响其它订阅。 */
export type ShortcutHandler = () => void | Promise<void>;

/** `cogx.shortcuts`：按 `meta.shortcuts` 声明的 id 注册处理器，返回取消订阅函数。 */
export interface ShortcutsApi {
  on(id: string, handler: ShortcutHandler): () => void;
}

/** `cogx.meta` 的合并降级元数据快照（只读）。 */
export interface CogxMeta {
  title: string;
  description: string;
  version: string;
  keywords: readonly string[];
  author: string;
  icon: string | null;
  defaultMode: string;
  navbar: boolean;
  solo: {
    width: number;
    height: number;
    minWidth: number;
    minHeight: number;
    titlebar: boolean;
    resizable: boolean;
    transparent: boolean;
  };
  weblet: {
    url: string;
    userAgent: string | null;
    openExternal: readonly string[];
  } | null;
  permissions: {
    network: ReadonlyArray<{ host: string; reason: string | null }>;
    workspace: ReadonlyArray<{ access: string; reason: string | null }>;
    csp: {
      readonly static: { readonly reason: string | null } | null;
    };
  };
  config: Record<string, unknown>;
  shortcuts: readonly PluginShortcutMeta[];
}

/** 文件列表条目：目录项的大小与修改时间为 null。 */
export interface FileEntry {
  path: string;
  isDirectory: boolean;
  size: number | null;
  modified: number | null;
}

/** 文本读取入参：路径与可选的 `responseType: "text"`。 */
export interface FileReadTextOptions {
  path: string;
  responseType?: "text";
}

/** 二进制读取入参：`responseType: "binary"` 时返回原始载荷。 */
export interface FileReadBinaryOptions {
  path: string;
  responseType: "binary";
}

/** 写入入参：字符串原样写入，其它 JSON 值序列化为文本，ArrayBuffer 走原始二进制载荷。 */
export interface FileWriteOptions {
  path: string;
  content: JsonValue | ArrayBuffer;
}

/** 列目录入参：空串表示根目录，只返回单层条目。 */
export interface FileListOptions {
  path: string;
}

/** 删除入参：待删除的相对路径；storage 硬删、workspace 软删。 */
export interface FileDeleteOptions {
  path: string;
}

/** 文件命名空间 API：read / write / list / delete 四个方法。 */
export interface FileApi {
  read(options: FileReadTextOptions): Promise<{ content: string }>;
  read(options: FileReadBinaryOptions): Promise<{ content: ArrayBuffer }>;
  write(options: FileWriteOptions): Promise<{ ok: true }>;
  list(options: FileListOptions): Promise<{ entries: FileEntry[]; truncated: boolean }>;
  delete(options: FileDeleteOptions): Promise<{ ok: true }>;
}

/** `cogx.storage.usage()` 的用量结果：已用字节与当前配额字节。 */
export interface StorageUsage {
  used: number;
  quota: number;
}

/** `cogx.storage`：插件自己的数据目录，免授权；额外提供用量查询。 */
export interface StorageApi extends FileApi {
  usage(): Promise<StorageUsage>;
}

/** `cogx.workspace`：用户工作区文件，需要 workspace 授权，删除走回收站软删。 */
export type WorkspaceApi = FileApi;

/** `cogx.fetch` 入参：本地相对地址或 http(s) 出网地址。 */
export interface FetchOptions {
  url: string;
  method?: string;
  headers?: Record<string, string>;
  body?: string | ArrayBuffer;
  timeout?: number;
}

/** `cogx.fetch` 返回的 Response 风格对象：本地读取与出网代发形状一致。 */
export interface FetchResponse {
  status: number;
  ok: boolean;
  headers: Record<string, string>;
  text(): Promise<string>;
  json(): Promise<unknown>;
  arrayBuffer(): Promise<ArrayBuffer>;
}

/** `cogx.fetch` 入口类型：按 URL 自动分流本地静态读取与出网授权代发。 */
export type CogxFetch = (options: FetchOptions) => Promise<FetchResponse>;

/** 定时回调上下文：本次触发时刻、已过时间与错过次数。 */
export interface TimerHandlerContext {
  now: number;
  elapsed: number;
  missed: number;
}

/** 定时回调：支持同步或异步处理器。 */
export type TimerHandler = (context: TimerHandlerContext) => void | Promise<void>;

/** 周期定时入参：间隔毫秒数与回调。 */
export interface TimerEveryOptions {
  ms: number;
  handler: TimerHandler;
}

/** 延时一次入参：延时毫秒数与回调。 */
export interface TimerAfterOptions {
  ms: number;
  handler: TimerHandler;
}

/** 指定时刻入参：目标时间戳与回调。 */
export interface TimerAtOptions {
  time: number;
  handler: TimerHandler;
}

/** 取消定时入参：定时器编号。 */
export interface TimerClearOptions {
  id: number;
}

/** `cogx.timer`：计时在宿主侧完成，页面只负责注册与接收回调。 */
export interface TimerApi {
  every(options: TimerEveryOptions): Promise<{ id: number }>;
  after(options: TimerAfterOptions): Promise<{ id: number }>;
  at(options: TimerAtOptions): Promise<{ id: number }>;
  clear(options: TimerClearOptions): Promise<{ ok: true }>;
}

/** 唤醒插件入参：精确插件标识或同源插件名。 */
export interface PluginRunOptions {
  target: string;
}

/** `cogx.plugin`：唤醒同工作区插件或结束自身实例。 */
export interface PluginApi {
  run(options: PluginRunOptions): Promise<{ ok: true }>;
  exit(): Promise<{ ok: true }>;
}

/** 通知参数：标题、正文与可选原样保存的数据。 */
export interface NotifyOptions {
  title: string;
  body: string;
  data?: JsonValue;
}

/** 确认参数：标题、正文与两个按钮文案。 */
export interface ConfirmOptions {
  title: string;
  message: string;
  confirmText?: string;
  cancelText?: string;
}

/** 打开外部地址参数。 */
export interface OpenUrlOptions {
  url: string;
}

/** 事件回调上下文：事件名、发送方与 JSON 或二进制数据。 */
export interface EventHandlerContext {
  event: string;
  sender: string;
  data: JsonValue | ArrayBuffer;
}

/** 事件处理器：同步或异步执行，单个处理器异常不影响其他订阅。 */
export type EventHandler = (context: EventHandlerContext) => void | Promise<void>;

/** 订阅入参：一个或多个事件名与处理器。 */
export interface OnOptions {
  event: string | string[];
  handler: EventHandler;
}

/** 解绑入参：本地订阅编号。 */
export interface OffOptions {
  id: number;
}

/** 发送入参：事件名、可选 JSON/二进制数据与定向目标模式。 */
export interface EmitOptions {
  event: string;
  data?: JsonValue | ArrayBuffer;
  targets?: string[];
}

/** 宿主保留事件的回调上下文：事件名、发送方与按事件名确定的载荷。 */
export interface HostEventContext<Data> {
  event: string;
  sender: string;
  data: Data;
}

/** 宿主保留事件订阅入参：事件名取自生成清单，回调载荷随事件名变化。 */
export interface HostEventOnOptions<Event extends PluginHostEventName = PluginHostEventName> {
  event: Event | readonly Event[];
  handler: (context: HostEventContext<PluginHostEventMap[Event]>) => void | Promise<void>;
}

/** 事件订阅函数：已知宿主事件带载荷类型，其它字符串按自定义事件处理。 */
export interface EventsOn {
  <Event extends PluginHostEventName>(options: HostEventOnOptions<Event>): Promise<{ id: number }>;
  (options: OnOptions): Promise<{ id: number }>;
}

/** 事件 API：订阅、解绑与发送插件间事件。 */
export interface EventsApi {
  on: EventsOn;
  off(options: OffOptions): Promise<{ ok: true }>;
  emit(options: EmitOptions): Promise<{ ok: true }>;
}

/** Solo 窗口状态快照。 */
export interface WindowState {
  maximized: boolean;
  fullscreen: boolean;
}

/** `cogx.window`：Solo 窗口控制；Dock iframe 与 Weblet 调用会返回 NOT_SUPPORTED。 */
export interface WindowApi {
  minimize(): Promise<{ ok: true }>;
  toggleMaximize(): Promise<WindowState>;
  toggleFullscreen(): Promise<WindowState>;
  close(): Promise<{ ok: true }>;
  getState(): Promise<WindowState>;
}

/** `window.cogx` 的完整对外对象；页面加载后由注入脚本自动挂载且只读。 */
export interface Cogx {
  readonly instance: CogxInstance;
  readonly meta: CogxMeta;
  /** 当前用户配置值；属性直读，随宿主推送整体替换。 */
  readonly config: Readonly<Record<string, JsonValue>>;
  readonly storage: StorageApi;
  readonly workspace: WorkspaceApi;
  readonly fetch: CogxFetch;
  readonly timer: TimerApi;
  readonly plugin: PluginApi;
  readonly window: WindowApi;
  readonly notify: (options: NotifyOptions) => Promise<{ ok: true }>;
  readonly confirm: (options: ConfirmOptions) => Promise<{ confirmed: boolean }>;
  readonly openUrl: (options: OpenUrlOptions) => Promise<{ ok: true }>;
  readonly requestAuth: () => Promise<{ ok: true }>;
  readonly shortcuts: ShortcutsApi;
  readonly on: EventsApi["on"];
  readonly off: EventsApi["off"];
  readonly emit: EventsApi["emit"];
}
