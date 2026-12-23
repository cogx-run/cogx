<script setup lang="ts">
// 权限编辑器桥接：复用现有 permission-editor 原生 TS 模块。

import { onBeforeUnmount, onMounted, ref } from "vue";
import { createPermissionEditor } from "@src/control/components/permission-editor";
import { useControlStore } from "@src/control/context";

const props = defineProps<{ workspaceId: string; pluginId: string }>();
const store = useControlStore();
const container = ref<HTMLElement | null>(null);

onMounted(() => {
  if (container.value === null) {
    return;
  }
  container.value.appendChild(
    createPermissionEditor(store.client.api, props.workspaceId, props.pluginId),
  );
});

onBeforeUnmount(() => {
  if (container.value !== null) {
    container.value.textContent = "";
  }
});
</script>

<template>
  <div ref="container"></div>
</template>
