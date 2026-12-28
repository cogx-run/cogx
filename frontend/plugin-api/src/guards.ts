// 引导数据与推送载荷的公共类型守卫：auth、bootstrap 与事件解析共用，避免重复实现。

// 判断值是否为普通对象（排除 null 与数组）。
export function isRecord(value: unknown): value is Record<string, unknown> {
  return typeof value === "object" && value !== null && !Array.isArray(value);
}

// 判断值是否为字符串数组。
export function isStringArray(value: unknown): value is string[] {
  if (!Array.isArray(value)) {
    return false;
  }
  for (const item of value) {
    if (typeof item !== "string") {
      return false;
    }
  }
  return true;
}
