// 宿主页面的只读查找辅助：按标识在插件与预设列表里线性查找。

import type { PluginViewModel } from "@src/ui/plugin-model";
import type { PresetView } from "@cogx/shared/types/PresetView";

/// 按插件标识查当前插件列表；不存在返回 null。
export function findPluginById(
  plugins: PluginViewModel[],
  pluginId: string,
): PluginViewModel | null {
  for (const plugin of plugins) {
    if (plugin.plugin_id === pluginId) {
      return plugin;
    }
  }
  return null;
}

/// 按预设短 ID 查当前预设列表；不存在返回 null。
export function findPresetById(presets: PresetView[], presetId: string): PresetView | null {
  for (const preset of presets) {
    if (preset.preset_id === presetId) {
      return preset;
    }
  }
  return null;
}
