<script setup lang="ts">
// 设置项三段式行：左侧标题与说明，右侧开关、选择器或按钮。
defineProps<{
  title: string;
  description?: string;
}>();
</script>

<template>
  <div class="flex items-center justify-between gap-4 rounded-lg border border-border bg-card p-4">
    <div class="flex min-w-0 flex-col gap-1">
      <p class="text-sm font-medium text-foreground">{{ title }}</p>
      <p
        v-if="description !== undefined && description.length > 0"
        class="text-xs leading-5 text-muted-foreground"
      >
        {{ description }}
      </p>
    </div>
    <div class="flex shrink-0 items-center gap-2">
      <slot />
    </div>
  </div>
</template>
