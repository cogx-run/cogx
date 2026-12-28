<script setup lang="ts">
// 空状态占位：使用 shadcn-vue Empty 组合，统一虚线容器与居中排版。

import { Empty, EmptyDescription, EmptyHeader, EmptyTitle } from "@src/components/ui/empty";

defineProps<{
  title: string;
  description?: string;
}>();
</script>

<template>
  <Empty bem="cogx-empty-state" class="border border-dashed border-border py-10 md:py-10">
    <EmptyHeader>
      <EmptyTitle class="text-sm font-medium">{{ title }}</EmptyTitle>
      <EmptyDescription v-if="description !== undefined && description.length > 0" class="text-xs">
        {{ description }}
      </EmptyDescription>
    </EmptyHeader>
    <slot />
  </Empty>
</template>
