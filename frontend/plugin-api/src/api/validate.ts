// 插件 API 参数校验小工具：统一抛出 INVALID_ARGUMENT 结构化错误，避免各域重复写类型判断。

import { createApiError } from "@src/api/error";

// 校验值为字符串；类型不符抛 INVALID_ARGUMENT。
export function requireString(value: unknown, message: string): string {
  if (typeof value !== "string") {
    throw createApiError("INVALID_ARGUMENT", message);
  }
  return value;
}

// 校验可选字符串：未提供返回 undefined，提供但类型不符抛 INVALID_ARGUMENT。
export function optionalString(value: unknown, message: string): string | undefined {
  if (value === undefined) {
    return undefined;
  }
  return requireString(value, message);
}

// 校验值为函数并按调用方指定类型返回。
export function requireFunction<T>(value: unknown, message: string): T {
  if (typeof value !== "function") {
    throw createApiError("INVALID_ARGUMENT", message);
  }
  return value as T;
}

// 校验值为不小于 minimum 的安全整数。
export function requireInteger(value: unknown, message: string, minimum: number): number {
  if (typeof value !== "number" || !Number.isSafeInteger(value) || value < minimum) {
    throw createApiError("INVALID_ARGUMENT", message);
  }
  return value;
}
