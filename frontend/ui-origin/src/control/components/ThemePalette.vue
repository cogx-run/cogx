<script setup lang="ts">
// 主题色阶预览：用主色块、语义色块与图表色条快速展示一套主题的配色。

import { useI18n } from "vue-i18n";
import type { ThemePreviewView } from "@cogx/shared/types/ThemePreviewView";

defineProps<{ preview: ThemePreviewView }>();
const { t } = useI18n();

const swatchFields: Array<{ key: keyof ThemePreviewView; labelKey: string }> = [
  { key: "background", labelKey: "appearance.swatchBackground" },
  { key: "card", labelKey: "appearance.swatchCard" },
  { key: "secondary", labelKey: "appearance.swatchSecondary" },
  { key: "accent", labelKey: "appearance.swatchAccent" },
  { key: "muted", labelKey: "appearance.swatchMuted" },
  { key: "sidebar", labelKey: "appearance.swatchSidebar" },
  { key: "border", labelKey: "appearance.swatchBorder" },
];
</script>

<template>
  <div class="cogx-theme-palette flex flex-col gap-1.5">
    <div
      class="cogx-theme-palette__preview flex h-12 gap-1 overflow-hidden rounded-md border border-border"
    >
      <div
        class="cogx-theme-palette__primary w-1/3"
        :style="{ backgroundColor: preview.primary }"
      />
      <div class="cogx-theme-palette__grid flex flex-1 flex-col">
        <div class="cogx-theme-palette__row flex flex-1">
          <div
            class="cogx-theme-palette__background flex-1"
            :style="{ backgroundColor: preview.background }"
          />
          <div
            class="cogx-theme-palette__foreground flex-1"
            :style="{ backgroundColor: preview.foreground }"
          />
        </div>
        <div class="cogx-theme-palette__row flex flex-1">
          <div
            class="cogx-theme-palette__secondary flex-1"
            :style="{ backgroundColor: preview.secondary }"
          />
          <div
            class="cogx-theme-palette__accent flex-1"
            :style="{ backgroundColor: preview.accent }"
          />
        </div>
      </div>
    </div>
    <div class="cogx-theme-palette__chart flex gap-1">
      <span
        v-for="(color, index) in preview.chart"
        :key="index"
        class="cogx-theme-palette__chart-color h-1.5 flex-1 rounded-sm"
        :style="{ backgroundColor: color }"
      />
    </div>
    <div class="cogx-theme-palette__swatches flex flex-wrap gap-1">
      <span
        v-for="field in swatchFields"
        :key="field.key"
        class="cogx-theme-palette__swatch size-2.5 rounded-full border border-border"
        :title="t(field.labelKey)"
        :style="{ backgroundColor: String(preview[field.key]) }"
      />
    </div>
  </div>
</template>
