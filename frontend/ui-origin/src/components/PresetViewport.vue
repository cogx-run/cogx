<script setup lang="ts">
// 分屏预设视口：主窗内嵌与独立 presets 窗口共用；2/3/4 槽固定均分，iframe 原地保留。

import { computed } from "vue";
import type { PluginViewModel } from "@src/ui/plugin-model";
import type { PresetView } from "@cogx/shared/types/PresetView";
import { t } from "@src/i18n";
import { Button } from "@src/components/ui/button";

const props = defineProps<{
  preset: PresetView;
  plugins: PluginViewModel[];
  wallpaper?: boolean;
}>();

const emit = defineEmits<{
  "open-plugin": [pluginId: string];
  "reopen-slot": [pluginId: string];
}>();

const pluginById = computed(() => {
  const map = new Map<string, PluginViewModel>();
  for (const plugin of props.plugins) {
    map.set(plugin.plugin_id, plugin);
  }
  return map;
});

// 返回插件无法启动的当前语言原因；可启动时返回 null。
function describeInvalid(plugin: PluginViewModel | undefined): string | null {
  if (plugin === undefined || !plugin.installed) {
    return t("presetView.reasonNotInstalled");
  }
  if (!plugin.added) {
    return t("presetView.reasonNotAdded");
  }
  if (!plugin.enabled) {
    return t("presetView.reasonDisabled");
  }
  return null;
}

function pluginFrameSrc(plugin: PluginViewModel): string {
  return `http://${plugin.domain}:${window.location.port}/`;
}

function panelPluginId(index: number): string | null {
  return props.preset.panel_slots[index] ?? null;
}

function panelPlugin(index: number): PluginViewModel | undefined {
  const id = panelPluginId(index);
  if (id === null) {
    return undefined;
  }
  return pluginById.value.get(id);
}

function isRunningHere(plugin: PluginViewModel | undefined): boolean {
  if (plugin === undefined) {
    return false;
  }
  return (
    plugin.running &&
    plugin.running_mode === "dock" &&
    plugin.running_preset_id === props.preset.preset_id
  );
}

function placeholderMessage(index: number): string {
  const id = panelPluginId(index);
  if (id === null) {
    return t("presetView.emptySlot");
  }
  const plugin = pluginById.value.get(id);
  const invalidReason = describeInvalid(plugin);
  if (invalidReason !== null) {
    return t("presetView.cannotStart", { reason: invalidReason });
  }
  if (plugin === undefined) {
    return "";
  }
  if (isRunningHere(plugin)) {
    return "";
  }
  if (plugin.running) {
    return t("presetView.runningElsewhere");
  }
  return t("presetView.waiting");
}

function placeholderAction(index: number): "view" | "reopen" | null {
  const id = panelPluginId(index);
  if (id === null) {
    return null;
  }
  const plugin = pluginById.value.get(id);
  if (describeInvalid(plugin) !== null) {
    return "view";
  }
  if (plugin !== undefined && !isRunningHere(plugin) && plugin.running) {
    return "reopen";
  }
  return null;
}

function onPlaceholderAction(index: number): void {
  const id = panelPluginId(index);
  if (id === null) {
    return;
  }
  if (placeholderAction(index) === "view") {
    emit("open-plugin", id);
    return;
  }
  emit("reopen-slot", id);
}

function soloPlugin(pluginId: string): PluginViewModel | undefined {
  return pluginById.value.get(pluginId);
}

function soloStatus(pluginId: string): "invalid" | "running" | "elsewhere" | "waiting" {
  const plugin = soloPlugin(pluginId);
  if (describeInvalid(plugin) !== null) {
    return "invalid";
  }
  if (
    plugin !== undefined &&
    plugin.running &&
    plugin.running_preset_id === props.preset.preset_id &&
    plugin.running_mode === "solo"
  ) {
    return "running";
  }
  if (plugin !== undefined && plugin.running) {
    return "elsewhere";
  }
  return "waiting";
}
</script>

<template>
  <div
    class="cogx-preset-viewport flex h-full w-full flex-col"
    :class="props.wallpaper === true ? 'cogx-preset-viewport--wallpaper bg-black' : 'bg-muted'"
  >
    <div
      class="cogx-preset-viewport__grid cogx-preset-grid min-h-0 flex-1"
      :class="[
        `cogx-preset-grid--${props.preset.layout}`,
        props.wallpaper === true ? 'gap-0 p-0' : 'gap-2 p-2',
      ]"
    >
      <div
        v-for="(_, index) in props.preset.panel_slots"
        :key="index"
        class="cogx-preset-viewport__cell relative min-h-0 min-w-0 overflow-hidden"
        :class="props.wallpaper === true ? 'bg-black' : 'rounded-lg border border-border bg-card'"
      >
        <iframe
          v-if="
            panelPluginId(index) !== null &&
            panelPlugin(index) !== undefined &&
            isRunningHere(panelPlugin(index))
          "
          :key="`frame-${panelPluginId(index)}-${panelPlugin(index)?.launch_id ?? 0}`"
          :src="pluginFrameSrc(panelPlugin(index) as PluginViewModel)"
          :title="panelPlugin(index)?.title ?? ''"
          class="cogx-preset-viewport__frame h-full w-full border-0 bg-card"
          :data-plugin-id="panelPluginId(index)"
        />
        <div
          v-else
          class="cogx-preset-viewport__placeholder flex h-full w-full flex-col items-center justify-center gap-3 p-4 text-center"
        >
          <p class="cogx-preset-viewport__placeholder-message text-sm text-muted-foreground">
            {{ placeholderMessage(index) }}
          </p>
          <Button
            v-if="placeholderAction(index) !== null"
            size="sm"
            bem="cogx-preset-viewport__placeholder-button"
            @click="onPlaceholderAction(index)"
          >
            {{
              placeholderAction(index) === "reopen"
                ? t("presetView.reopenHere")
                : t("presetView.viewReason")
            }}
          </Button>
        </div>
      </div>
    </div>
    <div
      v-if="props.wallpaper !== true && props.preset.solo_slots.length > 0"
      class="cogx-preset-viewport__solo-bar flex shrink-0 flex-wrap items-center gap-2 border-t border-border bg-card px-3 py-2"
    >
      <span class="cogx-preset-viewport__solo-title text-xs font-medium text-muted-foreground">{{
        t("presetView.soloSlots")
      }}</span>
      <div
        v-for="pluginId in props.preset.solo_slots"
        :key="pluginId"
        class="cogx-preset-viewport__solo-slot flex items-center gap-2 rounded-md border border-border bg-muted/40 px-2 py-1 text-xs"
      >
        <span class="cogx-preset-viewport__solo-name text-foreground">{{
          soloPlugin(pluginId)?.title ?? pluginId
        }}</span>
        <template v-if="soloStatus(pluginId) === 'invalid'">
          <span class="cogx-preset-viewport__solo-status text-destructive">{{
            t("presetView.cannotStartShort")
          }}</span>
          <Button
            variant="outline"
            size="xs"
            bem="cogx-preset-viewport__view-reason-button"
            @click="emit('open-plugin', pluginId)"
          >
            {{ t("presetView.viewReason") }}
          </Button>
        </template>
        <span
          v-else-if="soloStatus(pluginId) === 'running'"
          class="cogx-preset-viewport__solo-status text-muted-foreground"
        >
          {{ t("presetView.runningInWindow") }}
        </span>
        <template v-else-if="soloStatus(pluginId) === 'elsewhere'">
          <span class="cogx-preset-viewport__solo-status text-destructive">{{
            t("presetView.runningElsewhereShort")
          }}</span>
          <Button
            variant="outline"
            size="xs"
            bem="cogx-preset-viewport__reopen-button"
            @click="emit('reopen-slot', pluginId)"
          >
            {{ t("presetView.reopenHere") }}
          </Button>
        </template>
        <span v-else class="cogx-preset-viewport__solo-status text-muted-foreground">{{
          t("presetView.waiting")
        }}</span>
      </div>
    </div>
  </div>
</template>
