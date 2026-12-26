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
  busy?: boolean;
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
  <Card class="gap-0 py-4">
    <CardContent class="flex flex-col gap-2 px-4">
      <div class="flex flex-wrap items-start justify-between gap-2">
        <div class="min-w-0">
          <p class="truncate text-sm font-medium text-foreground">{{ preset.name }}</p>
          <p class="truncate text-xs text-muted-foreground">
            {{ preset.preset_id }} ·
            {{
              preset.mode === "dock"
                ? t("workspacePresets.modeEmbedded")
                : t("workspacePresets.modeWindow")
            }}
            · {{ layoutLabel(preset.layout, layoutOptions) }}
          </p>
        </div>
        <div class="flex shrink-0 items-center gap-1.5">
          <Badge :variant="preset.running ? 'default' : 'secondary'">
            {{
              preset.running
                ? preset.running_place === "window"
                  ? t("workspacePresets.runningWindow")
                  : t("workspacePresets.runningMain")
                : t("workspacePresets.notOpen")
            }}
          </Badge>
          <Button variant="outline" size="sm" :disabled="busy" @click="emit('edit')">
            {{ t("workspacePresets.edit") }}
          </Button>
          <Button size="sm" :disabled="busy" @click="emit('open')">
            {{ t("workspacePresets.open") }}
          </Button>
          <Button variant="destructive" size="sm" :disabled="busy" @click="emit('delete')">
            {{ t("workspacePresets.delete") }}
          </Button>
        </div>
      </div>
      <p class="text-xs text-muted-foreground">{{ slotSummary(preset, plugins, t) }}</p>
    </CardContent>
  </Card>
</template>
