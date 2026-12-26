<script setup lang="ts">
// 全局管理 → 工作区列表项：展示状态与元信息，操作通过 emit 交给页面执行。

import { useI18n } from "vue-i18n";
import type { WorkspaceView } from "@cogx/shared/types/WorkspaceView";
import { formatTime } from "@src/ui/format";
import { Badge } from "@src/components/ui/badge";
import { Button } from "@src/components/ui/button";
import { Card } from "@src/components/ui/card";
import { Checkbox } from "@src/components/ui/checkbox";
import { Label } from "@src/components/ui/label";

defineProps<{
  workspace: WorkspaceView;
  busy?: boolean;
}>();

const emit = defineEmits<{
  enter: [];
  "toggle-open": [];
  "open-dir": [];
  rename: [];
  move: [];
  relocate: [];
  unregister: [];
  "toggle-startup": [enabled: boolean];
  "drag-start": [];
  drop: [];
}>();

const { t } = useI18n();
</script>

<template>
  <Card
    class="flex flex-wrap items-center justify-between gap-3 py-4"
    :class="workspace.missing ? 'border-destructive/40 bg-destructive/10' : 'bg-card'"
    draggable="true"
    @dragstart="emit('drag-start')"
    @dragover.prevent
    @drop="emit('drop')"
  >
    <button type="button" class="min-w-0 flex-1 text-left" @click="emit('enter')">
      <div class="flex flex-wrap items-center gap-2">
        <span class="truncate text-sm font-medium text-foreground">{{ workspace.name }}</span>
        <Badge :variant="workspace.open ? 'default' : 'secondary'">
          {{ workspace.open ? t("globalWorkspaces.open") : t("globalWorkspaces.closed") }}
        </Badge>
        <Badge v-if="workspace.missing" variant="destructive">
          {{ t("globalWorkspaces.missingTag") }}
        </Badge>
      </div>
      <p class="truncate text-xs text-muted-foreground">
        {{ workspace.workspace_id }} · {{ workspace.path }}
      </p>
      <p class="truncate text-xs text-muted-foreground">
        {{ formatTime(workspace.last_opened_at) }}
      </p>
    </button>
    <div class="flex flex-wrap items-center gap-2">
      <Button variant="outline" size="sm" :disabled="busy" @click="emit('toggle-open')">
        {{ workspace.open ? t("globalWorkspaces.closeAction") : t("globalWorkspaces.openAction") }}
      </Button>
      <Button
        variant="outline"
        size="sm"
        :disabled="busy || workspace.missing"
        @click="emit('open-dir')"
      >
        {{ t("globalWorkspaces.openDirAction") }}
      </Button>
      <Button variant="outline" size="sm" :disabled="busy" @click="emit('rename')">
        {{ t("globalWorkspaces.renameAction") }}
      </Button>
      <Button variant="outline" size="sm" :disabled="busy" @click="emit('move')">
        {{ t("globalWorkspaces.moveAction") }}
      </Button>
      <Button
        v-if="workspace.missing"
        variant="outline"
        size="sm"
        :disabled="busy"
        @click="emit('relocate')"
      >
        {{ t("globalWorkspaces.relocateAction") }}
      </Button>
      <Button variant="destructive" size="sm" :disabled="busy" @click="emit('unregister')">
        {{ t("globalWorkspaces.unregisterAction") }}
      </Button>
      <div class="flex items-center gap-1.5">
        <Checkbox
          :id="`cogx-startup-${workspace.workspace_id}`"
          :model-value="workspace.open_on_startup"
          :disabled="busy"
          @update:model-value="emit('toggle-startup', $event === true)"
        />
        <Label
          :for="`cogx-startup-${workspace.workspace_id}`"
          class="cursor-pointer text-xs font-normal text-muted-foreground"
        >
          {{ t("globalWorkspaces.startupLabel") }}
        </Label>
      </div>
    </div>
  </Card>
</template>
