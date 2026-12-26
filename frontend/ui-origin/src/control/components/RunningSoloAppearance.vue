<script setup lang="ts">
// 运行中作品页的 Solo/Weblet 外观设置块：置顶、穿透、系统标题栏、透明背景与开发者工具。

import { useI18n } from "vue-i18n";
import type { SoloWindowState } from "@cogx/shared/types/SoloWindowState";
import { Card, CardContent } from "@src/components/ui/card";
import { Checkbox } from "@src/components/ui/checkbox";
import { Label } from "@src/components/ui/label";

const { t } = useI18n();
defineProps<{
  soloWindow: SoloWindowState;
  isWeblet: boolean;
  devtoolsOpen: boolean;
}>();
const emit = defineEmits<{
  (event: "always-on-top", checked: boolean): void;
  (event: "click-through", checked: boolean): void;
  (event: "titlebar", checked: boolean): void;
  (event: "transparent", checked: boolean): void;
  (event: "devtools", checked: boolean): void;
}>();
</script>

<template>
  <Card class="gap-0 bg-muted/30 py-4">
    <CardContent class="px-4">
      <div class="flex flex-wrap items-center gap-x-5 gap-y-2">
        <div class="flex items-center gap-2">
          <Checkbox
            id="cogx-solo-top"
            :model-value="soloWindow.always_on_top"
            @update:model-value="emit('always-on-top', $event === true)"
          />
          <Label
            for="cogx-solo-top"
            class="cursor-pointer text-sm font-normal text-muted-foreground"
          >
            {{ t("workspaceRunning.alwaysOnTop") }}
          </Label>
        </div>
        <div v-if="!isWeblet" class="flex items-center gap-2">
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
        <div class="flex items-center gap-2">
          <Checkbox
            id="cogx-solo-titlebar"
            :model-value="soloWindow.titlebar"
            @update:model-value="emit('titlebar', $event === true)"
          />
          <Label
            for="cogx-solo-titlebar"
            class="cursor-pointer text-sm font-normal text-muted-foreground"
          >
            {{ t("workspaceRunning.titlebar") }}
          </Label>
        </div>
        <div class="flex items-center gap-2">
          <Checkbox
            id="cogx-solo-transparent"
            :model-value="soloWindow.transparent"
            @update:model-value="emit('transparent', $event === true)"
          />
          <Label
            for="cogx-solo-transparent"
            class="cursor-pointer text-sm font-normal text-muted-foreground"
          >
            {{ t("workspaceRunning.transparent") }}
          </Label>
        </div>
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
    </CardContent>
  </Card>
</template>
