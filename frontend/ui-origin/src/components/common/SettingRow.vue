<script setup lang="ts">
// 设置项行：标题与右侧控件紧贴排列，说明文字放在下一行，不做左右两端拉开。

import { Item, ItemDescription, ItemTitle } from "@src/components/ui/item";

defineProps<{
  title: string;
  description?: string;
}>();
</script>

<template>
  <Item
    variant="outline"
    bem="cogx-setting-row"
    class="flex-col items-stretch gap-1.5 bg-card px-3 py-2.5"
  >
    <div class="cogx-setting-row__header flex flex-wrap items-center gap-2">
      <ItemTitle bem="cogx-setting-row__title" class="text-sm font-medium">{{ title }}</ItemTitle>
      <div class="cogx-setting-row__control flex items-center gap-2">
        <slot />
      </div>
    </div>
    <ItemDescription
      v-if="description !== undefined && description.length > 0"
      bem="cogx-setting-row__description"
      class="line-clamp-none text-xs leading-5"
    >
      {{ description }}
    </ItemDescription>
  </Item>
</template>
