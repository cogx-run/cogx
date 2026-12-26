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
  disabled?: boolean;
}>();

const { t } = useI18n();
</script>

<template>
  <div
    class="relative flex flex-col gap-3 rounded-xl border border-border bg-card p-3"
    :class="[
      selected ? 'border-primary ring-2 ring-ring/30' : '',
      incompatible ? 'bg-muted/50 opacity-70' : '',
    ]"
  >
    <RadioGroupItem
      :id="radioId"
      :value="value"
      :disabled="disabled || incompatible === true"
      class="absolute right-3 top-3 z-10"
    />
    <label :for="radioId" class="flex cursor-pointer flex-col gap-3">
      <ThemePalette :preview="preview" />
      <span class="flex min-w-0 flex-col gap-0.5 pr-6">
        <span class="flex flex-wrap items-center gap-2">
          <span class="truncate text-sm font-medium text-foreground">{{ title }}</span>
          <Badge v-if="incompatible" variant="secondary">
            {{ t("appearance.incompatible") }}
          </Badge>
        </span>
        <span
          v-if="subtitle !== undefined && subtitle.length > 0"
          class="truncate text-xs text-muted-foreground"
        >
          {{ subtitle }}
        </span>
        <span v-if="description.length > 0" class="line-clamp-2 text-xs text-muted-foreground">
          {{ description }}
        </span>
      </span>
    </label>
    <div v-if="$slots.actions" class="mt-auto flex flex-wrap items-center gap-2">
      <slot name="actions" />
    </div>
  </div>
</template>
