// 插件启停 API：run 唤醒同工作区另一个插件，exit 结束自身实例。

import { requireString } from "@src/api/validate";
import type { PluginApi, PluginRunOptions } from "@src/public-types";
import type { PluginTransport } from "@src/transport/types";

export type { PluginApi, PluginRunOptions };

/// 创建插件启停 API；wire 字段保持 snake_case。
export function createPluginApi(transport: PluginTransport): PluginApi {
  async function run(options: PluginRunOptions): Promise<{ ok: true }> {
    const target = requireString(options?.target, "target must be a string");
    await transport.request("plugin.run", { target });
    return { ok: true };
  }

  async function exit(): Promise<{ ok: true }> {
    await transport.request("plugin.exit", {});
    return { ok: true };
  }

  return { run, exit };
}
