<script setup lang="ts">
// 运行中插件卡片：展示运行形态、时长与状态，提供形态切换、窗口外观与关闭禁用入口。

import { pluginShortName } from "@src/ui/display-name";
import { useI18n } from "vue-i18n";
import type { RunningPluginView } from "@cogx/shared/types/RunningPluginView";
import RunningSoloAppearance from "@src/control/components/RunningSoloAppearance.vue";
import { formatDuration, modeText, stateText } from "@src/control/pages/workspace/running-format";
import { formatBytes } from "@src/ui/format";
import { Badge } from "@src/components/ui/badge";
import { Button } from "@src/components/ui/button";
import { Card, CardContent } from "@src/components/ui/card";

defineProps<{
  plugin: RunningPluginView;
  now: number;
  busy?: boolean;
}>();

const emit = defineEmits<{
  "switch-mode": [];
  center: [];
  locate: [];
  close: [];
  disable: [];
  "always-on-top": [checked: boolean];
  "click-through": [checked: boolean];
  titlebar: [checked: boolean];
  transparent: [checked: boolean];
  "show-in-taskbar": [checked: boolean];
  devtools: [open: boolean];
}>();

const { t } = useI18n();
</script>

<template>
  <Card bem="cogx-running-plugin-card" class="gap-0 py-4">
    <CardContent class="flex flex-col gap-3 px-4">
      <div
        class="cogx-running-plugin-card__header flex flex-wrap items-start justify-between gap-3"
      >
        <div class="cogx-running-plugin-card__main min-w-0">
          <div class="cogx-running-plugin-card__title-row flex flex-wrap items-center gap-1.5">
            <p class="cogx-running-plugin-card__title truncate text-sm font-medium text-foreground">
              {{ plugin.title }}
            </p>
            <Badge :variant="plugin.mode === 'solo' ? 'default' : 'secondary'">
              {{ modeText(plugin, t) }}
            </Badge>
            <Badge v-if="plugin.is_weblet" variant="outline">Weblet</Badge>
            <Badge v-if="plugin.preset_id !== null" variant="outline">
              {{ t("workspaceRunning.presetTag", { id: plugin.preset_id }) }}
            </Badge>
          </div>
          <p class="cogx-running-plugin-card__meta truncate text-xs text-muted-foreground">
            {{ pluginShortName(plugin.plugin_id) }} ·
            {{
              t("workspaceRunning.runningFor", {
                duration: formatDuration(plugin.started_at, now, t),
              })
            }}
            · {{ t("workspaceRunning.stateLabel", { state: stateText(plugin.state, t) }) }}
            <template v-if="plugin.memory_bytes !== null">
              ·
              {{ t("workspaceRunning.memoryEstimate", { size: formatBytes(plugin.memory_bytes) }) }}
            </template>
          </p>
          <div class="cogx-running-plugin-card__ready-row mt-1 flex flex-wrap items-center gap-1.5">
            <Badge :variant="plugin.token_ready ? 'outline' : 'secondary'">
              {{ t("workspaceRunning.readyToken") }}：{{
                plugin.token_ready ? t("workspaceRunning.readyYes") : t("workspaceRunning.readyNo")
              }}
            </Badge>
            <Badge :variant="plugin.api_ready ? 'outline' : 'secondary'">
              {{ t("workspaceRunning.readyApi") }}：{{
                plugin.api_ready ? t("workspaceRunning.readyYes") : t("workspaceRunning.readyNo")
              }}
            </Badge>
            <Badge :variant="plugin.page_ready ? 'outline' : 'secondary'">
              {{ t("workspaceRunning.readyPage") }}：{{
                plugin.page_ready ? t("workspaceRunning.readyYes") : t("workspaceRunning.readyNo")
              }}
            </Badge>
          </div>
        </div>
        <div class="cogx-running-plugin-card__actions flex flex-wrap items-center gap-2">
          <Button
            v-if="!plugin.is_weblet"
            variant="outline"
            size="sm"
            bem="cogx-running-plugin-card__switch-mode-button"
            :disabled="busy"
            @click="emit('switch-mode')"
          >
            {{
              plugin.mode === "solo"
                ? t("workspaceRunning.switchToDock")
                : t("workspaceRunning.switchToSolo")
            }}
          </Button>
          <Button
            v-if="plugin.mode === 'solo'"
            variant="outline"
            size="sm"
            bem="cogx-running-plugin-card__center-button"
            :disabled="busy"
            @click="emit('center')"
          >
            {{ t("workspaceRunning.center") }}
          </Button>
          <Button
            variant="outline"
            size="sm"
            bem="cogx-running-plugin-card__locate-button"
            :disabled="busy"
            @click="emit('locate')"
          >
            {{ t("workspaceRunning.locate") }}
          </Button>
          <Button
            variant="outline"
            size="sm"
            bem="cogx-running-plugin-card__close-button"
            :disabled="busy"
            @click="emit('close')"
          >
            {{ t("workspaceRunning.closePlugin") }}
          </Button>
          <Button
            variant="destructive"
            size="sm"
            bem="cogx-running-plugin-card__disable-button"
            :disabled="busy"
            @click="emit('disable')"
          >
            {{ t("workspaceRunning.disablePlugin") }}
          </Button>
        </div>
      </div>
      <RunningSoloAppearance
        v-if="plugin.mode === 'solo' && plugin.solo_window !== null"
        :solo-window="plugin.solo_window"
        :is-weblet="plugin.is_weblet"
        :transparent-allowed="plugin.transparent_allowed"
        :devtools-open="plugin.devtools_open"
        :id-prefix="`cogx-solo-${plugin.plugin_id}`"
        @always-on-top="emit('always-on-top', $event)"
        @click-through="emit('click-through', $event)"
        @titlebar="emit('titlebar', $event)"
        @transparent="emit('transparent', $event)"
        @show-in-taskbar="emit('show-in-taskbar', $event)"
        @devtools="emit('devtools', $event)"
      />
      <p
        v-else-if="plugin.mode === 'dock'"
        class="cogx-running-plugin-card__dock-hint text-xs text-muted-foreground"
      >
        {{ t("workspaceRunning.dockHint") }}
      </p>
    </CardContent>
  </Card>
</template>
