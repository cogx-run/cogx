<script setup lang="ts">
// 工作区残留数据卡片：展示残留标记与按类别清理入口。

import { useI18n } from "vue-i18n";
import type { ResidualEntryView } from "@cogx/shared/types/ResidualEntryView";
import { formatBytes } from "@src/ui/format";
import { Badge } from "@src/components/ui/badge";
import { Button } from "@src/components/ui/button";
import { Card, CardContent } from "@src/components/ui/card";

defineProps<{
  entry: ResidualEntryView;
  isWeblet: boolean;
  busy?: boolean;
}>();

const emit = defineEmits<{
  "reset-config": [];
  "delete-storage": [];
  "clear-auth": [];
  "clear-site-data": [];
}>();

const { t } = useI18n();
</script>

<template>
  <Card class="gap-0 py-4">
    <CardContent class="flex flex-col gap-3 px-4">
      <div class="flex flex-wrap items-start justify-between gap-2">
        <div class="flex flex-wrap items-center gap-1.5">
          <span class="text-sm font-medium text-foreground">{{ entry.plugin_id }}</span>
          <Badge v-if="!entry.has_code" variant="destructive">
            {{ t("workspaceData.tagPendingInstall") }}
          </Badge>
          <Badge v-if="entry.has_storage" variant="outline">{{ t("workspaceData.tagData") }}</Badge>
          <Badge v-if="entry.has_auth" variant="outline">{{ t("workspaceData.tagAuth") }}</Badge>
          <Badge v-if="entry.has_config" variant="secondary">{{
            t("workspaceData.tagConfig")
          }}</Badge>
          <Badge v-if="entry.has_backups" variant="secondary">{{
            t("workspaceData.tagBackups")
          }}</Badge>
        </div>
        <span class="text-xs text-muted-foreground">
          {{ t("workspaceData.residualTotal", { size: formatBytes(entry.size_bytes) }) }}
        </span>
      </div>
      <div class="flex flex-wrap items-center gap-2">
        <Button
          v-if="entry.has_config"
          variant="outline"
          size="sm"
          :disabled="busy"
          @click="emit('reset-config')"
        >
          {{ t("workspaceData.resetConfig") }}
        </Button>
        <Button
          v-if="entry.has_storage"
          variant="destructive"
          size="sm"
          :disabled="busy"
          @click="emit('delete-storage')"
        >
          {{ t("workspaceData.deleteData") }}
        </Button>
        <Button
          v-if="entry.has_auth"
          variant="destructive"
          size="sm"
          :disabled="busy"
          @click="emit('clear-auth')"
        >
          {{ t("workspaceData.clearAuth") }}
        </Button>
        <Button
          v-if="isWeblet"
          variant="destructive"
          size="sm"
          :disabled="busy"
          @click="emit('clear-site-data')"
        >
          {{ t("workspaceData.clearSiteData") }}
        </Button>
      </div>
    </CardContent>
  </Card>
</template>
