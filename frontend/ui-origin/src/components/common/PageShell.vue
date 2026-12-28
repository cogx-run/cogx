<script setup lang="ts">
// 控制中心功能页统一页头：标题、说明与右侧页级动作；block 为页面根 BEM 类名，固定排在 class 最前。
defineProps<{
  title: string;
  description?: string;
  block?: string;
}>();
</script>

<template>
  <section :class="`${block ?? 'cogx-page'} flex flex-col gap-5`">
    <header class="cogx-page-shell__header flex flex-wrap items-start justify-between gap-3">
      <div class="cogx-page-shell__heading flex min-w-0 flex-col gap-1">
        <h1 class="cogx-page-shell__title text-lg font-medium text-foreground">{{ title }}</h1>
        <p
          v-if="description !== undefined && description.length > 0"
          class="cogx-page-shell__description text-sm text-muted-foreground"
        >
          {{ description }}
        </p>
      </div>
      <div v-if="$slots.actions" class="cogx-page-shell__actions flex shrink-0 items-center gap-2">
        <slot name="actions" />
      </div>
    </header>
    <slot />
  </section>
</template>
