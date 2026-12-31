// 插件启停 API：run 唤醒同工作区另一个插件，exit 结束自身实例。

import type { PluginApi, PluginRunOptions } from "@src/public-types";
import type { PluginTransport } from "@src/transport/types";

export type { PluginApi, PluginRunOptions };

/// 创建插件启停 API；wire 字段保持 snake_case。
export function createPluginApi(transport: PluginTransport): PluginApi {
  async function run(options: PluginRunOptions): Promise<{ ok: true }> {
    await transport.request("plugin.run", { target: options?.target as string });
    return { ok: true };
  }

  async function exit(): Promise<{ ok: true }> {
    await transport.request("plugin.exit", {});
    return { ok: true };
  }

  return { run, exit };
}
