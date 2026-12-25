<script setup lang="ts">
// 场景预设视口：主窗内嵌与独立 presets 窗口共用；2/3/4 槽固定均分，iframe 原地保留。

import { computed } from "vue";
import type { PluginViewModel } from "@src/ui/plugin-model";
import type { PresetView } from "@cogx/shared/types/PresetView";
import { t } from "@src/i18n";
import { Button } from "@src/components/ui/button";

const props = defineProps<{
  preset: PresetView;
  plugins: PluginViewModel[];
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

// 返回作品无法启动的当前语言原因；可启动时返回 null。
function describeInvalid(plugin: PluginViewModel | undefined): string | null {
  if (plugin === undefined || !plugin.installed) {
    return t("presetView.reasonNotInstalled");
  }
  if (!plugin.favorited) {
    return t("presetView.reasonNotFavorited");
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

function gridStyle(): { [key: string]: string } {
  return {
    gridTemplateColumns: "1fr 1fr",
    gridTemplateRows: props.preset.layout === "two" ? "1fr" : "1fr 1fr",
  };
}

function cellStyle(index: number): { [key: string]: string } {
  if (props.preset.layout === "three" && index === 0) {
    return { gridRow: "span 2" };
  }
  return {};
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
  <div class="flex h-full w-full flex-col bg-muted">
    <div class="grid min-h-0 flex-1 gap-2 p-2" :style="gridStyle()">
      <div
        v-for="(_, index) in props.preset.panel_slots"
        :key="index"
        class="relative min-h-0 min-w-0 overflow-hidden rounded-lg border border-border bg-card"
        :style="cellStyle(index)"
      >
        <iframe
          v-if="
            panelPluginId(index) !== null &&
            panelPlugin(index) !== undefined &&
            isRunningHere(panelPlugin(index))
          "
          :key="`frame-${panelPluginId(index)}`"
          :src="pluginFrameSrc(panelPlugin(index) as PluginViewModel)"
          :title="panelPlugin(index)?.title ?? ''"
          class="h-full w-full border-0 bg-card"
          :data-plugin-id="panelPluginId(index)"
        />
        <div
          v-else
          class="flex h-full w-full flex-col items-center justify-center gap-3 p-4 text-center"
        >
          <p class="text-sm text-muted-foreground">{{ placeholderMessage(index) }}</p>
          <Button
            v-if="placeholderAction(index) !== null"
            size="sm"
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
      v-if="props.preset.solo_slots.length > 0"
      class="flex shrink-0 flex-wrap items-center gap-2 border-t border-border bg-card px-3 py-2"
    >
      <span class="text-xs font-medium text-muted-foreground">{{ t("presetView.soloSlots") }}</span>
      <div
        v-for="pluginId in props.preset.solo_slots"
        :key="pluginId"
        class="flex items-center gap-2 rounded-md border border-border bg-muted/40 px-2 py-1 text-xs"
      >
        <span class="text-foreground">{{ soloPlugin(pluginId)?.title ?? pluginId }}</span>
        <template v-if="soloStatus(pluginId) === 'invalid'">
          <span class="text-destructive">{{ t("presetView.cannotStartShort") }}</span>
          <Button variant="outline" size="xs" @click="emit('open-plugin', pluginId)">
            {{ t("presetView.viewReason") }}
          </Button>
        </template>
        <span v-else-if="soloStatus(pluginId) === 'running'" class="text-muted-foreground">
          {{ t("presetView.runningInWindow") }}
        </span>
        <template v-else-if="soloStatus(pluginId) === 'elsewhere'">
          <span class="text-destructive">{{ t("presetView.runningElsewhereShort") }}</span>
          <Button variant="outline" size="xs" @click="emit('reopen-slot', pluginId)">
            {{ t("presetView.reopenHere") }}
          </Button>
        </template>
        <span v-else class="text-muted-foreground">{{ t("presetView.waiting") }}</span>
      </div>
    </div>
  </div>
</template>
