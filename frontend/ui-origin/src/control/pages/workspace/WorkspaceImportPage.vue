<script setup lang="ts">
// 工作区 → 源码导入：复用导入面板（批量上传、解压、进度与剪贴板导入）。

import { useI18n } from "vue-i18n";
import { useControlStore } from "@src/control/context";
import ImportPanel from "@src/control/components/ImportPanel.vue";
import PageShell from "@src/components/common/PageShell.vue";
import SectionCard from "@src/components/common/SectionCard.vue";

const { t } = useI18n();
const store = useControlStore();
const { selectedWorkspace } = store;
</script>

<template>
  <PageShell
    block="cogx-page-workspace-import"
    :title="t('workspaceImport.title')"
    :description="
      t('workspaceImport.desc', {
        name: selectedWorkspace?.name ?? t('common.notSelectedWorkspace'),
      })
    "
  >
    <SectionCard block="cogx-page-workspace-import__panel-card">
      <ImportPanel />
    </SectionCard>
  </PageShell>
</template>
