// 新窗口拦截：把 target="_blank" 链接与 window.open 统一收口到宿主 openUrl，不产生无主窗口。

/// 新窗口拦截选项：外部打开回调、Weblet 应用外跳转判断与当前窗口跳转。
export interface NewWindowGuardOptions {
  /// 通过宿主打开地址（一般是 cogx.openUrl）。
  openUrl: (url: string) => Promise<unknown>;
  /// 可选的应用外跳转判断；命中时交系统浏览器，未命中留在当前窗口。
  /// 未提供时（一般插件）所有新窗口链接都交系统浏览器。
  openExternal?: (url: string) => boolean;
  /// 未命中应用外跳转名单时的当前窗口跳转实现。
  navigate?: (url: string) => void;
  /// 可注入文档对象，便于单元测试；默认使用全局 document。
  document?: Document;
  /// 可注入窗口对象，便于单元测试；默认使用全局 window。
  window?: Window;
}

/// 把原始地址按当前页面基准解析成绝对 URL；只接受 http/https。
export function resolveOpenableUrl(raw: string, baseHref: string): string | null {
  const trimmed = raw.trim();
  if (trimmed.length === 0) {
    return null;
  }
  let parsed: URL;
  try {
    parsed = new URL(trimmed, baseHref);
  } catch {
    return null;
  }
  if (parsed.protocol !== "http:" && parsed.protocol !== "https:") {
    return null;
  }
  return parsed.toString();
}

/// 判断主机是否命中 Weblet 应用外跳转名单；规则与宿主 Rust 侧一致。
export function hostMatchesOpenExternal(host: string, patterns: readonly string[]): boolean {
  const normalized = host.trim().toLowerCase();
  if (normalized.length === 0) {
    return false;
  }
  for (const raw of patterns) {
    const pattern = raw.trim().toLowerCase();
    if (pattern.length === 0) {
      continue;
    }
    if (pattern.startsWith("*.")) {
      const suffix = pattern.slice(2);
      if (suffix.length === 0 || suffix.includes("*")) {
        continue;
      }
      if (normalized.endsWith(`.${suffix}`)) {
        return true;
      }
      continue;
    }
    if (pattern.includes("*")) {
      continue;
    }
    if (normalized === pattern) {
      return true;
    }
  }
  return false;
}

/// 判断 URL 主机是否命中应用外跳转名单；解析失败返回 false。
export function urlMatchesOpenExternal(url: string, patterns: readonly string[]): boolean {
  let parsed: URL;
  try {
    parsed = new URL(url);
  } catch {
    return false;
  }
  return hostMatchesOpenExternal(parsed.hostname, patterns);
}

// 从点击事件目标向上找 target="_blank" 的链接，返回绝对地址。
function findBlankAnchor(target: unknown, baseHref: string): { url: string } | null {
  if (typeof target !== "object" || target === null) {
    return null;
  }
  const candidate = target as { closest?: (selector: string) => unknown };
  if (typeof candidate.closest !== "function") {
    return null;
  }
  const anchor = candidate.closest("a[href]") as
    | { href?: unknown; target?: unknown; getAttribute?: (name: string) => string | null }
    | null
    | undefined;
  if (anchor === null || anchor === undefined) {
    return null;
  }
  let targetAttr = "";
  if (typeof anchor.getAttribute === "function") {
    targetAttr = anchor.getAttribute("target") ?? "";
  } else if (typeof anchor.target === "string") {
    targetAttr = anchor.target;
  }
  if (targetAttr.toLowerCase() !== "_blank") {
    return null;
  }
  if (typeof anchor.href !== "string") {
    return null;
  }
  return { url: resolveOpenableUrl(anchor.href, baseHref) ?? "" };
}

/// 安装新窗口拦截；返回清理函数。
export function installNewWindowGuard(options: NewWindowGuardOptions): () => void {
  const doc = options.document ?? globalThis.document;
  const win = options.window ?? globalThis.window;
  const baseHref = (() => {
    const base = doc.baseURI;
    if (typeof base === "string" && base.length > 0) {
      return base;
    }
    const location = win.location;
    if (location !== undefined && typeof location.href === "string") {
      return location.href;
    }
    return "http://localhost/";
  })();

  function handleTarget(url: string): void {
    if (url.length === 0) {
      return;
    }
    // 一般插件未提供 openExternal 判断，默认全部交系统浏览器。
    const shouldOpenExternal = options.openExternal === undefined || options.openExternal(url);
    if (shouldOpenExternal) {
      options.openUrl(url).catch(() => {
        // 打开失败由宿主反馈，页面侧静默忽略。
      });
      return;
    }
    if (options.navigate !== undefined) {
      options.navigate(url);
    }
  }

  function onClick(event: Event): void {
    if (event.defaultPrevented) {
      return;
    }
    const mouse = event as MouseEvent;
    if (typeof mouse.button === "number" && mouse.button !== 0) {
      return;
    }
    const anchor = findBlankAnchor(event.target, baseHref);
    if (anchor === null) {
      return;
    }
    event.preventDefault();
    handleTarget(anchor.url);
  }

  doc.addEventListener("click", onClick, true);
  const originalOpen = win.open;
  const openOverride = function open(url?: string | URL): Window | null {
    if (url !== undefined && url !== null) {
      const raw = typeof url === "string" ? url : url.toString();
      const resolved = resolveOpenableUrl(raw, baseHref);
      if (resolved !== null) {
        handleTarget(resolved);
      }
    }
    return null;
  };
  let replaced = false;
  try {
    win.open = openOverride as Window["open"];
    replaced = true;
  } catch {
    // 某些环境 window.open 不可写时静默退化为仅拦截链接点击。
  }

  return () => {
    doc.removeEventListener("click", onClick, true);
    if (replaced) {
      try {
        win.open = originalOpen;
      } catch {
        // 还原失败不影响页面继续运行。
      }
    }
  };
}
