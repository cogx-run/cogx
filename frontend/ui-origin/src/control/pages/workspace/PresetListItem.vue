<script setup lang="ts">
// 场景预设列表项：展示运行状态与槽位摘要，编辑/打开/删除通过 emit 交给页面执行。

import { computed } from "vue";
import { useI18n } from "vue-i18n";
import type { PluginViewModel } from "@src/ui/plugin-model";
import type { PresetView } from "@cogx/shared/types/PresetView";
import {
  layoutLabel,
  presetLayoutOptions,
  slotSummary,
} from "@src/control/pages/workspace/presets-helpers";
import { Badge } from "@src/components/ui/badge";
import { Button } from "@src/components/ui/button";
import { Card, CardContent } from "@src/components/ui/card";

defineProps<{
  preset: PresetView;
  plugins: PluginViewModel[];
}>();

const emit = defineEmits<{
  edit: [];
  open: [];
  delete: [];
}>();

const { t } = useI18n();
const layoutOptions = computed(() => presetLayoutOptions(t));
</script>

<template>
  <Card bem="cogx-preset-list-item" class="gap-0 py-4">
    <CardContent class="flex flex-col gap-2 px-4">
      <div class="cogx-preset-list-item__header flex flex-wrap items-start justify-between gap-2">
        <div class="cogx-preset-list-item__main min-w-0">
          <p class="cogx-preset-list-item__title truncate text-sm font-medium text-foreground">
            {{ preset.name }}
          </p>
          <p class="cogx-preset-list-item__meta truncate text-xs text-muted-foreground">
            {{ preset.preset_id }} ·
            {{
              preset.mode === "dock"
                ? t("workspacePresets.modeEmbedded")
                : t("workspacePresets.modeWindow")
            }}
            · {{ layoutLabel(preset.layout, layoutOptions) }}
          </p>
        </div>
        <div class="cogx-preset-list-item__actions flex shrink-0 items-center gap-1.5">
          <Badge :variant="preset.running ? 'default' : 'secondary'">
            {{
              preset.running
                ? preset.running_place === "window"
                  ? t("workspacePresets.runningWindow")
                  : t("workspacePresets.runningMain")
                : t("workspacePresets.notOpen")
            }}
          </Badge>
          <Button
            variant="outline"
            size="sm"
            bem="cogx-preset-list-item__edit-button"
            @click="emit('edit')"
          >
            {{ t("workspacePresets.edit") }}
          </Button>
          <Button size="sm" bem="cogx-preset-list-item__open-button" @click="emit('open')">
            {{ t("workspacePresets.open") }}
          </Button>
          <Button
            variant="destructive"
            size="sm"
            bem="cogx-preset-list-item__delete-button"
            @click="emit('delete')"
          >
            {{ t("workspacePresets.delete") }}
          </Button>
        </div>
      </div>
      <p class="cogx-preset-list-item__summary text-xs text-muted-foreground">
        {{ slotSummary(preset, plugins, t) }}
      </p>
    </CardContent>
  </Card>
</template>
