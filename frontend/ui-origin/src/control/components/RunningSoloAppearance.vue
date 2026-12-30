<script setup lang="ts">
// 运行中插件页的 Solo/Weblet 外观设置块：置顶、穿透、系统标题栏、透明背景与开发者工具。

import { useI18n } from "vue-i18n";
import type { SoloWindowState } from "@cogx/shared/types/SoloWindowState";
import { Card, CardContent } from "@src/components/ui/card";
import { Checkbox } from "@src/components/ui/checkbox";
import { Label } from "@src/components/ui/label";

const { t } = useI18n();
defineProps<{
  soloWindow: SoloWindowState;
  isWeblet: boolean;
  transparentAllowed: boolean;
  devtoolsOpen: boolean;
  idPrefix: string;
}>();
const emit = defineEmits<{
  (event: "always-on-top", checked: boolean): void;
  (event: "click-through", checked: boolean): void;
  (event: "titlebar", checked: boolean): void;
  (event: "transparent", checked: boolean): void;
  (event: "show-in-taskbar", checked: boolean): void;
  (event: "devtools", checked: boolean): void;
}>();
</script>

<template>
  <Card bem="cogx-running-solo-appearance" class="gap-0 bg-muted/30 py-4">
    <CardContent class="px-4">
      <div
        class="cogx-running-solo-appearance__options flex flex-wrap items-center gap-x-5 gap-y-2"
      >
        <div class="cogx-running-solo-appearance__option flex items-center gap-2">
          <Checkbox
            :id="`${idPrefix}-top`"
            :model-value="soloWindow.always_on_top"
            @update:model-value="emit('always-on-top', $event === true)"
          />
          <Label
            :for="`${idPrefix}-top`"
            class="cursor-pointer text-sm font-normal text-muted-foreground"
          >
            {{ t("workspaceRunning.alwaysOnTop") }}
          </Label>
        </div>
        <div v-if="!isWeblet" class="cogx-running-solo-appearance__option flex items-center gap-2">
          <Checkbox
            :id="`${idPrefix}-click-through`"
            :model-value="soloWindow.click_through"
            @update:model-value="emit('click-through', $event === true)"
          />
          <Label
            :for="`${idPrefix}-click-through`"
            class="cursor-pointer text-sm font-normal text-muted-foreground"
          >
            {{ t("workspaceRunning.clickThrough") }}
          </Label>
        </div>
        <div class="cogx-running-solo-appearance__option flex items-center gap-2">
          <Checkbox
            :id="`${idPrefix}-titlebar`"
            :model-value="isWeblet ? true : soloWindow.titlebar"
            :disabled="isWeblet"
            @update:model-value="emit('titlebar', $event === true)"
          />
          <Label
            :for="`${idPrefix}-titlebar`"
            class="cursor-pointer text-sm font-normal text-muted-foreground"
          >
            {{ t("workspaceRunning.titlebar") }}
          </Label>
        </div>
        <div class="cogx-running-solo-appearance__option flex items-center gap-2">
          <Checkbox
            :id="`${idPrefix}-transparent`"
            :model-value="isWeblet ? false : soloWindow.transparent"
            :disabled="!transparentAllowed || isWeblet"
            @update:model-value="emit('transparent', $event === true)"
          />
          <Label
            :for="`${idPrefix}-transparent`"
            class="cursor-pointer text-sm font-normal text-muted-foreground"
          >
            {{ t("workspaceRunning.transparent") }}
          </Label>
        </div>
        <div class="cogx-running-solo-appearance__option flex items-center gap-2">
          <Checkbox
            :id="`${idPrefix}-taskbar`"
            :model-value="soloWindow.show_in_taskbar"
            @update:model-value="emit('show-in-taskbar', $event === true)"
          />
          <Label
            :for="`${idPrefix}-taskbar`"
            class="cursor-pointer text-sm font-normal text-muted-foreground"
          >
            {{ t("workspaceRunning.showInTaskbar") }}
          </Label>
        </div>
        <div class="cogx-running-solo-appearance__option flex items-center gap-2">
          <Checkbox
            :id="`${idPrefix}-devtools`"
            :model-value="devtoolsOpen"
            @update:model-value="emit('devtools', $event === true)"
          />
          <Label
            :for="`${idPrefix}-devtools`"
            class="cursor-pointer text-sm font-normal text-muted-foreground"
          >
            {{ t("workspaceRunning.devtools") }}
          </Label>
        </div>
      </div>
    </CardContent>
  </Card>
</template>
