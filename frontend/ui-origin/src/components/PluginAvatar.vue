<script setup lang="ts">
// 插件/预设统一图标：优先展示图片，缺图或加载失败时按标识哈希上色显示文字图标。

import { computed, ref, watch } from "vue";
import { hashPluginIconColor, textIconInitial } from "@src/ui/icon";

const props = withDefaults(
  defineProps<{
    iconUrl?: string | null;
    title: string;
    seed: string;
    size?: "xs" | "sm" | "md" | "lg" | "xl";
  }>(),
  { iconUrl: null, size: "md" },
);

const failed = ref(false);

watch(
  () => props.iconUrl,
  () => {
    failed.value = false;
  },
);

const showImage = computed(
  () => props.iconUrl !== null && props.iconUrl.length > 0 && !failed.value,
);

const initial = computed(() => textIconInitial(props.title));

const colorStyle = computed((): Record<string, string> => {
  if (showImage.value) {
    return {};
  }
  return { backgroundColor: hashPluginIconColor(props.seed), color: "#ffffff" };
});

const sizeClass = computed((): string => {
  if (props.size === "xs") {
    return "size-6 rounded text-xs";
  }
  if (props.size === "sm") {
    return "size-8 rounded-lg text-xs";
  }
  if (props.size === "lg") {
    return "size-10 rounded-lg text-sm";
  }
  if (props.size === "xl") {
    return "size-12 rounded-xl text-base";
  }
  return "size-9 rounded-md text-sm";
});
</script>

<template>
  <span
    class="cogx-plugin-avatar flex shrink-0 items-center justify-center overflow-hidden font-medium"
    :class="[sizeClass, showImage ? 'bg-muted' : '']"
    :style="colorStyle"
  >
    <img
      v-if="showImage"
      :src="iconUrl ?? undefined"
      :alt="title"
      class="cogx-plugin-avatar__image h-full w-full object-cover"
      @error="failed = true"
    />
    <span v-else class="cogx-plugin-avatar__initial" aria-hidden="true">{{ initial }}</span>
  </span>
</template>
