// 插件 API 本地结构守卫：只校验无法离开页面的值（回调、本地订阅 id），
// 以及不能序列化的输入；跨端字段规则统一由 Rust 分发层判定，这里不重复实现。

import { createApiError } from "@src/api/error";

// 校验值为函数并按调用方指定类型返回：回调不跨端传输，必须在本地拦截。
export function requireFunction<T>(value: unknown, message: string): T {
  if (typeof value !== "function") {
    throw createApiError("INVALID_ARGUMENT", message);
  }
  return value as T;
}

// 校验值为不小于 minimum 的安全整数：用于本地订阅表等页内编号。
export function requireInteger(value: unknown, message: string, minimum: number): number {
  if (typeof value !== "number" || !Number.isSafeInteger(value) || value < minimum) {
    throw createApiError("INVALID_ARGUMENT", message);
  }
  return value;
}
