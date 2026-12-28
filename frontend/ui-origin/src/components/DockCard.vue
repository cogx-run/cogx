<script setup lang="ts">
// 独立插件坞长方形卡片：大图标、名称与运行/形态/Weblet/预设等状态标签。

import { computed } from "vue";
import { t } from "@src/i18n";
import { dockEntryIconUrl, dockEntryTags } from "@src/ui/dock-model";
import type { DockEntry, DockEntryTag } from "@src/ui/dock-model";
import PluginAvatar from "@src/components/PluginAvatar.vue";
import { Badge } from "@src/components/ui/badge";

const props = defineProps<{
  entry: DockEntry;
  active: boolean;
  running: boolean;
  presetName?: string | null;
}>();

const emit = defineEmits<{
  select: [];
  "drag-start": [event: DragEvent];
  drop: [event: DragEvent];
}>();

const tags = computed(() => dockEntryTags(props.entry, props.presetName));

// 状态标签映射为当前界面语言文案。
function tagLabel(tag: DockEntryTag): string {
  if (tag.kind === "running") {
    return t("dockUi.tagRunning");
  }
  if (tag.kind === "starting") {
    return t("dockUi.tagStarting");
  }
  if (tag.kind === "idle") {
    return t("dockUi.tagIdle");
  }
  if (tag.kind === "mode") {
    return tag.mode === "solo" ? t("dockUi.tagModeSolo") : t("dockUi.tagModeDock");
  }
  if (tag.kind === "weblet") {
    return t("dockUi.tagWeblet");
  }
  if (tag.kind === "preset") {
    return tag.presetName === undefined
      ? t("dockUi.tagPreset")
      : t("dockUi.tagInPreset", { name: tag.presetName });
  }
  return t("dockUi.tagAutoReload");
}

// 状态标签配色：运行中高亮，其余保持低干扰边框与次要底色。
function tagVariant(tag: DockEntryTag): "default" | "secondary" | "outline" {
  if (tag.kind === "running") {
    return "default";
  }
  if (tag.kind === "starting" || tag.kind === "idle") {
    return "secondary";
  }
  return "outline";
}

// 标签键：同一卡片内不同形态与预设名组合唯一。
function tagKey(tag: DockEntryTag): string {
  return `${tag.kind}:${tag.mode ?? ""}:${tag.presetName ?? ""}`;
}
</script>

<template>
  <button
    type="button"
    draggable="true"
    class="cogx-hover cogx-hover--subtle flex w-full min-w-0 items-center gap-3 rounded-xl border px-3 py-2.5 text-left shadow-sm backdrop-blur-md transition-colors"
    :class="[
      active ? 'border-primary/50 bg-primary/10' : 'border-border/60 bg-card/60',
      running ? 'border-primary/70' : '',
    ]"
    :title="entry.title"
    :data-dock-key="entry.key"
    @click="emit('select')"
    @dragstart="emit('drag-start', $event)"
    @dragover.prevent
    @drop="emit('drop', $event)"
  >
    <PluginAvatar
      :icon-url="dockEntryIconUrl(entry)"
      :title="entry.title"
      :seed="entry.id"
      size="xl"
    />
    <span class="flex min-w-0 flex-1 flex-col gap-1.5">
      <span class="whitespace-normal break-words text-sm font-medium leading-snug text-foreground">
        {{ entry.title }}
      </span>
      <span class="flex flex-wrap items-center gap-1">
        <Badge
          v-for="tag in tags"
          :key="tagKey(tag)"
          :variant="tagVariant(tag)"
          class="px-1.5 py-0 text-[10px] font-normal leading-4"
        >
          {{ tagLabel(tag) }}
        </Badge>
      </span>
    </span>
  </button>
</template>
