<script setup lang="ts">
// 工作区 → 插件导入：复用原生导入面板（批量上传、解压、进度与剪贴板导入）。

import { useI18n } from "vue-i18n";
import ImportPanelHost from "@src/control/components/ImportPanelHost.vue";
import { useControlStore } from "@src/control/context";

const { t } = useI18n();
const store = useControlStore();
const { selectedWorkspace } = store;
</script>

<template>
  <section class="flex flex-col gap-3 rounded-lg border border-slate-200 bg-white p-4 shadow-sm">
    <h2 class="text-sm font-semibold text-slate-900">{{ t("workspaceImport.title") }}</h2>
    <p class="text-xs text-slate-500">
      {{
        t("workspaceImport.desc", {
          name: selectedWorkspace?.name ?? t("common.notSelectedWorkspace"),
        })
      }}
    </p>
    <ImportPanelHost />
  </section>
</template>
