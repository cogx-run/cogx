<script setup lang="ts">
// 程序启动器图标：优先显示缓存或外部图标，缺失或加载失败时回退通用图标。

import { computed, ref, watch } from "vue";
import { PhRocketLaunch } from "@phosphor-icons/vue";
import { launcherIconUrl } from "@src/ui/launcher-icon";

const props = withDefaults(
  defineProps<{
    icon?: string | null;
    name?: string;
    sizeClass?: string;
  }>(),
  { icon: null, name: "", sizeClass: "size-4" },
);

const failed = ref(false);

watch(
  () => props.icon,
  () => {
    failed.value = false;
  },
);

const url = computed(() => (failed.value ? null : launcherIconUrl(props.icon)));
</script>

<template>
  <img
    v-if="url !== null"
    :src="url"
    :alt="name"
    class="cogx-launcher-icon shrink-0 object-contain"
    :class="sizeClass"
    @error="failed = true"
  />
  <PhRocketLaunch
    v-else
    class="cogx-launcher-icon cogx-launcher-icon--fallback shrink-0 text-muted-foreground"
    :class="sizeClass"
    aria-hidden="true"
  />
</template>
