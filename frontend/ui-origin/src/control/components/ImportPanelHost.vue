<script setup lang="ts">
// 导入面板桥接：复用现有 import-panel 原生 TS 模块并转发导入进度推送。

import { onBeforeUnmount, onMounted, ref, watch } from "vue";
import type { JsonValue } from "@cogx/shared/types/serde_json/JsonValue";
import { createImportPanel } from "@src/control/import-panel/index";
import { useControlStore } from "@src/control/context";

const store = useControlStore();
const container = ref<HTMLElement | null>(null);
let panel: ReturnType<typeof createImportPanel> | null = null;
let disposePush: (() => void) | null = null;

onMounted(() => {
  if (container.value === null) {
    return;
  }
  panel = createImportPanel(store.client, {
    getWorkspaceId: () => {
      const workspace = store.selectedWorkspace.value;
      if (workspace === null || !workspace.open) {
        return null;
      }
      return workspace.workspace_id;
    },
    onImported: async () => {
      await store.refreshWorkspaces(store.selectedWorkspaceId.value);
    },
  });
  container.value.appendChild(panel.element);
  const listener = (event: string, data: JsonValue): void => {
    if (panel !== null) {
      panel.handlePush(event, data);
    }
  };
  store.pushListeners.add(listener);
  disposePush = () => {
    store.pushListeners.delete(listener);
  };
});

watch(
  () => store.selectedWorkspaceId.value,
  () => {
    panel?.refresh();
  },
);

onBeforeUnmount(() => {
  disposePush?.();
  panel?.dispose();
  panel = null;
  if (container.value !== null) {
    container.value.textContent = "";
  }
});
</script>

<template>
  <div ref="container"></div>
</template>
