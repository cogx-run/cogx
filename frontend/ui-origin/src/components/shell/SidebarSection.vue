<script setup lang="ts">
// 侧栏分区：横向标题栏 + 右侧折叠按钮，折叠状态只保存在当前窗口内，不落盘。

import { useI18n } from "vue-i18n";
import { PhCaretDown } from "@phosphor-icons/vue";

const props = withDefaults(
  defineProps<{
    title: string;
    collapsed: boolean;
    grow?: boolean;
  }>(),
  { grow: false },
);
const emit = defineEmits<{ toggle: [] }>();
const { t } = useI18n();

// 折叠/展开当前分区。
function toggle(): void {
  emit("toggle");
}
</script>

<template>
  <section class="flex min-h-0 flex-col" :class="props.grow ? 'flex-1' : 'shrink-0'">
    <div
      class="flex h-7 shrink-0 items-center justify-between gap-1 border-b border-sidebar-border px-2"
    >
      <span class="truncate text-xs font-medium text-muted-foreground">{{ title }}</span>
      <div class="flex shrink-0 items-center gap-0.5">
        <slot name="actions" />
        <button
          type="button"
          class="cogx-hover cogx-hover--subtle flex size-5 items-center justify-center rounded text-muted-foreground"
          :aria-expanded="!collapsed"
          :aria-label="collapsed ? t('shell.expandSection') : t('shell.collapseSection')"
          :title="collapsed ? t('shell.expandSection') : t('shell.collapseSection')"
          @click="toggle"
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
      v-show="!collapsed"
      class="min-h-0 flex-1 overflow-x-hidden overflow-y-auto"
      :class="props.grow ? '' : 'max-h-[42vh]'"
    >
      <slot />
    </div>
  </section>
</template>
