// 插件授权状态：把引导数据/推送里的 AuthRecord 映射为公开 camelCase 快照。

import type { AuthRecord } from "@cogx/shared/types/AuthRecord";
import type { JsonValue } from "@cogx/shared/types/serde_json/JsonValue";

/// 公开授权快照：仅包含宿主实际授予的权限与配额。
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

// 只保留字符串数组，拒绝非数组输入。
function toStringArray(value: unknown): string[] {
  if (!Array.isArray(value)) {
    return [];
  }
  const result: string[] = [];
  for (const item of value) {
    if (typeof item === "string") {
      result.push(item);
    }
  }
  return result;
}

// 把 wire 授权记录映射为只读公开快照；结构异常按默认未授权 + 1024 MB 处理。
export function toCogxAuth(value: unknown): CogxAuth {
  const record =
    typeof value === "object" && value !== null && !Array.isArray(value)
      ? (value as Record<string, unknown>)
      : {};
  const workspaceValue =
    typeof record["workspace"] === "object" &&
    record["workspace"] !== null &&
    !Array.isArray(record["workspace"])
      ? (record["workspace"] as Record<string, unknown>)
      : {};
  const cspValue =
    typeof record["csp"] === "object" && record["csp"] !== null && !Array.isArray(record["csp"])
      ? (record["csp"] as Record<string, unknown>)
      : {};
  const quota = record["quota_mb"];
  const quotaMb = typeof quota === "number" && Number.isFinite(quota) ? quota : 1024;
  return Object.freeze({
    network: Object.freeze(toStringArray(record["network"])),
    workspace: Object.freeze({
      read: Object.freeze(toStringArray(workspaceValue["read"])),
      write: Object.freeze(toStringArray(workspaceValue["write"])),
    }),
    csp: Object.freeze({
      static: cspValue["static"] === true,
    }),
    quotaMb,
  });
}

/// 授权状态容器：随 `instance-change` 推送替换最新快照。
export interface AuthState {
  get(): CogxAuth;
  applyPush(value: unknown): void;
}

// 创建授权状态；初值来自引导数据里的授权快照。
export function createAuthState(initial: AuthRecord | null | undefined): AuthState {
  let current = toCogxAuth(initial ?? {});
  return {
    get(): CogxAuth {
      return current;
    },
    applyPush(value: unknown): void {
      if (typeof value === "object" && value !== null && !Array.isArray(value)) {
        current = toCogxAuth(value);
      }
    },
  };
}

// 解析推送载荷里的 changes 数组，返回变更字段名列表。
export function parseInstanceChanges(data: JsonValue): string[] {
  if (typeof data !== "object" || data === null || Array.isArray(data)) {
    return [];
  }
  const raw = (data as Record<string, unknown>)["changes"];
  if (!Array.isArray(raw)) {
    return [];
  }
  const changes: string[] = [];
  for (const item of raw) {
    if (typeof item === "string") {
      changes.push(item);
    }
  }
  return changes;
}
