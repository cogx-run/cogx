<script setup lang="ts">
// 控制中心功能页统一页头：标题、说明与右侧页级动作。
defineProps<{
  title: string;
  description?: string;
}>();
</script>

<template>
  <section class="flex flex-col gap-5">
    <header class="flex flex-wrap items-start justify-between gap-3">
      <div class="flex min-w-0 flex-col gap-1">
        <h1 class="text-lg font-medium text-foreground">{{ title }}</h1>
        <p
          v-if="description !== undefined && description.length > 0"
          class="text-sm text-muted-foreground"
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
