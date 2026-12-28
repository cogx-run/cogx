<script setup lang="ts">
// 主题方形卡片：展示色阶预览、选中态与可选操作按钮；默认基调卡片复用同一外观。

import { useI18n } from "vue-i18n";
import type { ThemePreviewView } from "@cogx/shared/types/ThemePreviewView";
import { Badge } from "@src/components/ui/badge";
import { RadioGroupItem } from "@src/components/ui/radio-group";
import ThemePalette from "@src/control/components/ThemePalette.vue";

defineProps<{
  radioId: string;
  value: string;
  preview: ThemePreviewView;
  title: string;
  description: string;
  subtitle?: string;
  selected: boolean;
  incompatible?: boolean;
}>();

const { t } = useI18n();
</script>

<template>
  <div
    class="cogx-theme-card cogx-hover cogx-hover--subtle relative flex flex-col gap-2 rounded-lg border border-border bg-card p-2"
    :class="[
      selected ? 'border-primary ring-2 ring-ring/30' : '',
      incompatible ? 'bg-muted/50 opacity-70' : '',
    ]"
  >
    <RadioGroupItem
      :id="radioId"
      :value="value"
      :disabled="incompatible === true"
      class="sr-only"
    />
    <label :for="radioId" class="cogx-theme-card__body flex cursor-pointer flex-col gap-2">
      <ThemePalette :preview="preview" />
      <span class="cogx-theme-card__info flex min-w-0 flex-col gap-0.5">
        <span class="cogx-theme-card__heading flex flex-wrap items-center gap-1.5">
          <span class="cogx-theme-card__title truncate text-xs font-medium text-foreground">{{
            title
          }}</span>
          <Badge v-if="incompatible" variant="secondary">
            {{ t("appearance.incompatible") }}
          </Badge>
        </span>
        <span
          v-if="subtitle !== undefined && subtitle.length > 0"
          class="cogx-theme-card__subtitle truncate text-[11px] text-muted-foreground"
        >
          {{ subtitle }}
        </span>
        <span
          v-if="description.length > 0"
          class="cogx-theme-card__description line-clamp-1 text-[11px] text-muted-foreground"
        >
          {{ description }}
        </span>
      </span>
    </label>
    <div
      v-if="$slots.actions"
      class="cogx-theme-card__actions mt-auto flex flex-wrap items-center gap-1.5"
    >
      <slot name="actions" />
    </div>
  </div>
</template>
