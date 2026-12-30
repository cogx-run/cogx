// 程序启动器图标地址解析：宿主缓存图标路由补全宿主源，外部地址直接使用，本地路径不可渲染返回 null。

// 取当前宿主源：无窗口环境（单元测试）回退到默认宿主域名。
function hostOrigin(): string {
  if (typeof window === "undefined" || window.location === undefined) {
    return "http://cogx.localhost";
  }
  return `${window.location.protocol}//${window.location.host}`;
}

/// 把启动器记录的 icon 字段转成可渲染的图片地址；无法渲染返回 null。
export function launcherIconUrl(icon: string | null | undefined): string | null {
  if (icon === null || icon === undefined) {
    return null;
  }
  const trimmed = icon.trim();
  if (trimmed.length === 0) {
    return null;
  }
  if (
    trimmed.startsWith("http://") ||
    trimmed.startsWith("https://") ||
    trimmed.startsWith("data:")
  ) {
    return trimmed;
  }
  if (trimmed.startsWith("/")) {
    return `${hostOrigin()}${trimmed}`;
  }
  return null;
}
