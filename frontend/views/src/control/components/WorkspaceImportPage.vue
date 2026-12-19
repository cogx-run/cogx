<script setup lang="ts">
// 工作区 → 插件导入：复用原生导入面板（批量上传、解压、进度与剪贴板导入）。

import ImportPanelHost from "@src/control/components/ImportPanelHost.vue";
import { useControlStore } from "@src/control/context";

const store = useControlStore();
const { selectedWorkspace } = store;
</script>

<template>
  <section class="flex flex-col gap-3 rounded-lg border border-slate-200 bg-white p-4 shadow-sm">
    <h2 class="text-sm font-semibold text-slate-900">插件导入</h2>
    <p class="text-xs text-slate-500">
      导入到当前工作区：{{ selectedWorkspace?.name ?? "未选择工作区" }}；支持 zip、文件夹、单 HTML
      与剪贴板。
    </p>
    <ImportPanelHost />
  </section>
</template>
