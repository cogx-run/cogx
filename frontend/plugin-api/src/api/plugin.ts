// 插件启停 API：run 唤醒同工作区另一个插件，exit 结束自身实例。

import { createApiError } from "@src/api/error";
import type { PluginTransport } from "@src/transport/types";

/// 唤醒参数：精确插件标识或同源插件名。
export interface PluginRunOptions {
  target: string;
}

/// 插件启停 API。
export interface PluginApi {
  run(options: PluginRunOptions): Promise<{ ok: true }>;
  exit(): Promise<{ ok: true }>;
}

/// 创建插件启停 API；wire 字段保持 snake_case。
export function createPluginApi(transport: PluginTransport): PluginApi {
  async function run(options: PluginRunOptions): Promise<{ ok: true }> {
    const target = options?.target;
    if (typeof target !== "string") {
      throw createApiError("INVALID_ARGUMENT", "target must be a string", null);
    }
    await transport.request("plugin.run", { target });
    return { ok: true };
  }

  async function exit(): Promise<{ ok: true }> {
    await transport.request("plugin.exit", {});
    return { ok: true };
  }

  return { run, exit };
}
