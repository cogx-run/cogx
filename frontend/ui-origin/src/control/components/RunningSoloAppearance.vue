<script setup lang="ts">
// 运行中作品页的 Solo/Weblet 外观设置块：置顶、穿透、边框、开发者工具、透明度与背景色。

import { useI18n } from "vue-i18n";
import type { SoloWindowState } from "@cogx/shared/types/SoloWindowState";
import { backgroundText, opacityPercent } from "@src/control/pages/workspace/running-format";
import { Button } from "@src/components/ui/button";
import { Checkbox } from "@src/components/ui/checkbox";
import { Label } from "@src/components/ui/label";
import { Slider } from "@src/components/ui/slider";

const { t } = useI18n();
defineProps<{
  soloWindow: SoloWindowState;
  isWeblet: boolean;
  devtoolsOpen: boolean;
}>();
const emit = defineEmits<{
  (event: "always-on-top", checked: boolean): void;
  (event: "click-through", checked: boolean): void;
  (event: "frame", checked: boolean): void;
  (event: "devtools", checked: boolean): void;
  (event: "opacity", percent: number): void;
  (event: "background-color", color: string): void;
  (event: "clear-background"): void;
}>();

function onOpacityChange(value: number[] | undefined): void {
  const percent = value?.[0] ?? 100;
  emit("opacity", percent);
}
</script>

<template>
  <div class="flex flex-col gap-3 rounded-lg border border-border bg-muted/30 p-4">
    <div class="flex flex-wrap items-center gap-x-5 gap-y-2">
      <div class="flex items-center gap-2">
        <Checkbox
          id="cogx-solo-top"
          :model-value="soloWindow.always_on_top"
          @update:model-value="emit('always-on-top', $event === true)"
        />
        <Label for="cogx-solo-top" class="cursor-pointer text-sm font-normal text-muted-foreground">
          {{ t("workspaceRunning.alwaysOnTop") }}
        </Label>
      </div>
      <div class="flex items-center gap-2">
        <Checkbox
          id="cogx-solo-click-through"
          :model-value="soloWindow.click_through"
          @update:model-value="emit('click-through', $event === true)"
        />
        <Label
          for="cogx-solo-click-through"
          class="cursor-pointer text-sm font-normal text-muted-foreground"
        >
          {{ t("workspaceRunning.clickThrough") }}
        </Label>
      </div>
      <div v-if="!isWeblet" class="flex items-center gap-2">
        <Checkbox
          id="cogx-solo-frame"
          :model-value="soloWindow.frame"
          @update:model-value="emit('frame', $event === true)"
        />
        <Label
          for="cogx-solo-frame"
          class="cursor-pointer text-sm font-normal text-muted-foreground"
        >
          {{ t("workspaceRunning.systemFrame") }}
        </Label>
      </div>
      <span v-else class="text-xs text-muted-foreground">{{
        t("workspaceRunning.webletFrame")
      }}</span>
      <div class="flex items-center gap-2">
        <Checkbox
          id="cogx-solo-devtools"
          :model-value="devtoolsOpen"
          @update:model-value="emit('devtools', $event === true)"
        />
        <Label
          for="cogx-solo-devtools"
          class="cursor-pointer text-sm font-normal text-muted-foreground"
        >
          {{ t("workspaceRunning.devtools") }}
        </Label>
      </div>
    </div>
    <div class="flex flex-wrap items-center gap-x-5 gap-y-2">
      <div class="flex min-w-64 flex-1 items-center gap-3">
        <span class="shrink-0 text-sm text-muted-foreground">{{
          t("workspaceRunning.opacity")
        }}</span>
        <Slider
          class="flex-1"
          :model-value="[opacityPercent(soloWindow)]"
          :min="10"
          :max="100"
          :step="1"
          @update:model-value="onOpacityChange"
        />
        <span class="w-10 shrink-0 text-right text-sm tabular-nums text-muted-foreground">
          {{ opacityPercent(soloWindow) }}%
        </span>
      </div>
      <div class="flex items-center gap-2 text-sm text-muted-foreground">
        <span>{{ t("workspaceRunning.backgroundColor") }}</span>
        <input
          type="color"
          class="h-7 w-10 cursor-pointer rounded-md border border-border bg-card p-0.5"
          :value="soloWindow.background_color ?? '#ffffff'"
          @input="emit('background-color', ($event.target as HTMLInputElement).value.toUpperCase())"
        />
        <span class="font-mono text-xs">{{ backgroundText(soloWindow, t) }}</span>
        <Button
          variant="outline"
          size="sm"
          :disabled="soloWindow.background_color === null"
          @click="emit('clear-background')"
        >
          {{ t("workspaceRunning.defaultBackground") }}
        </Button>
      </div>
    </div>
  </div>
</template>
