<script setup lang="ts">
// 侧栏分区：可点击的标题栏、可选标题图标与展开/收起过渡动画；内容高度自然展开，不单独滚动。

import type { Component } from "vue";
import { useI18n } from "vue-i18n";
import { PhCaretDown } from "@phosphor-icons/vue";

const props = defineProps<{
  title: string;
  collapsed: boolean;
  icon?: Component;
}>();
const emit = defineEmits<{ toggle: [] }>();
const { t } = useI18n();

// 折叠/展开当前分区。
function toggle(): void {
  emit("toggle");
}
</script>

<template>
  <section class="flex flex-col">
    <div
      class="sticky top-0 z-10 flex h-7 shrink-0 items-center justify-between gap-1 border-b border-sidebar-border bg-sidebar"
    >
      <button
        type="button"
        class="flex h-full min-w-0 flex-1 items-center gap-1.5 px-2 text-left"
        :aria-expanded="!props.collapsed"
        @click="toggle"
      >
        <component
          :is="props.icon"
          v-if="props.icon !== undefined"
          class="size-3.5 shrink-0 text-muted-foreground"
          aria-hidden="true"
        />
        <span class="truncate text-xs font-medium text-muted-foreground">{{ title }}</span>
      </button>
      <div class="flex shrink-0 items-center gap-0.5 pr-2" @click.stop>
        <slot name="actions" />
        <button
          type="button"
          class="cogx-hover cogx-hover--subtle flex size-5 items-center justify-center rounded text-muted-foreground"
          :aria-expanded="!collapsed"
          :aria-label="collapsed ? t('shell.expandSection') : t('shell.collapseSection')"
          :title="collapsed ? t('shell.expandSection') : t('shell.collapseSection')"
          @click.stop="toggle"
        >
          <PhCaretDown
            class="size-3 transition-transform"
            :class="{ '-rotate-90': collapsed }"
            aria-hidden="true"
          />
        </button>
      </div>
    </div>
    <div
      class="cogx-sidebar-section__content"
      :class="{ 'cogx-sidebar-section__content--collapsed': props.collapsed }"
    >
      <div class="min-h-0 overflow-hidden">
        <slot />
      </div>
    </div>
  </section>
</template>
