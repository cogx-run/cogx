<script setup lang="ts">
// 设置项三段式行：使用 shadcn-vue Item 组合展示标题、说明与右侧操作区。
import {
  Item,
  ItemActions,
  ItemContent,
  ItemDescription,
  ItemTitle,
} from "@src/components/ui/item";

defineProps<{
  title: string;
  description?: string;
}>();
</script>

<template>
  <Item variant="outline" class="bg-card">
    <ItemContent class="gap-1">
      <ItemTitle class="text-sm font-medium">{{ title }}</ItemTitle>
      <ItemDescription
        v-if="description !== undefined && description.length > 0"
        class="text-xs leading-5"
      >
        {{ description }}
      </ItemDescription>
    </ItemContent>
    <ItemActions class="shrink-0 gap-2">
      <slot />
    </ItemActions>
  </Item>
</template>
