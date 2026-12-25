<script setup lang="ts">
// 内容分区卡片：统一描边、圆角与内边距，可按需带标题和说明。
defineProps<{
  title?: string;
  description?: string;
}>();
</script>

<template>
  <section class="flex flex-col gap-4 rounded-lg border border-border bg-card p-5">
    <header
      v-if="title !== undefined || $slots.actions"
      class="flex flex-wrap items-start justify-between gap-2"
    >
      <div class="flex min-w-0 flex-col gap-1">
        <h2 v-if="title !== undefined" class="text-sm font-medium text-foreground">{{ title }}</h2>
        <p
          v-if="description !== undefined && description.length > 0"
          class="text-xs text-muted-foreground"
        >
          {{ description }}
        </p>
      </div>
      <div v-if="$slots.actions" class="flex shrink-0 items-center gap-2">
        <slot name="actions" />
      </div>
    </header>
    <slot />
  </section>
</template>
