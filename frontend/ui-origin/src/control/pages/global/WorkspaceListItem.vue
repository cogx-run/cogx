<script setup lang="ts">
// 全局管理 → 工作区列表项：左侧展示信息，右侧排序菜单；失效工作区仅保留重新定位与注销。

import { useI18n } from "vue-i18n";
import type { WorkspaceView } from "@cogx/shared/types/WorkspaceView";
import { PhArrowsDownUp } from "@phosphor-icons/vue";
import { formatTime } from "@src/ui/format";
import { Badge } from "@src/components/ui/badge";
import { Button } from "@src/components/ui/button";
import { Card } from "@src/components/ui/card";
import { Checkbox } from "@src/components/ui/checkbox";
import {
  DropdownMenu,
  DropdownMenuContent,
  DropdownMenuItem,
  DropdownMenuTrigger,
} from "@src/components/ui/dropdown-menu";
import { Label } from "@src/components/ui/label";

defineProps<{
  workspace: WorkspaceView;
  isFirst: boolean;
  isLast: boolean;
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
  "sort-up": [];
  "sort-down": [];
  "sort-top": [];
}>();

const { t } = useI18n();
</script>

<template>
  <Card
    class="flex items-start gap-3 py-4"
    :class="workspace.missing ? 'border-destructive/40 bg-destructive/10' : 'bg-card'"
  >
    <button
      type="button"
      class="cogx-hover cogx-hover--subtle min-w-0 flex-1 rounded-md p-2 text-left disabled:cursor-not-allowed disabled:opacity-60"
      :disabled="workspace.missing"
      @click="emit('enter')"
    >
      <span class="flex flex-wrap items-center gap-2">
        <span class="truncate text-sm font-medium text-foreground">{{ workspace.name }}</span>
        <Badge :variant="workspace.open ? 'default' : 'secondary'">
          {{ workspace.open ? t("globalWorkspaces.open") : t("globalWorkspaces.closed") }}
        </Badge>
        <Badge v-if="workspace.missing" variant="destructive">
          {{ t("globalWorkspaces.missingTag") }}
        </Badge>
      </span>
      <span class="block truncate text-xs text-muted-foreground">
        {{ workspace.workspace_id }} · {{ workspace.path }}
      </span>
      <span class="block truncate text-xs text-muted-foreground">
        {{ formatTime(workspace.last_opened_at) }}
      </span>
    </button>
    <div class="flex shrink-0 flex-col items-end gap-2">
      <DropdownMenu>
        <DropdownMenuTrigger as-child>
          <Button
            variant="ghost"
            size="icon-sm"
            class="cogx-hover cogx-hover--subtle"
            :aria-label="t('globalWorkspaces.sortAction')"
            :title="t('globalWorkspaces.sortAction')"
          >
            <PhArrowsDownUp class="size-4" aria-hidden="true" />
          </Button>
        </DropdownMenuTrigger>
        <DropdownMenuContent align="end" class="min-w-32">
          <DropdownMenuItem :disabled="isFirst" @select="emit('sort-up')">
            {{ t("globalWorkspaces.moveUpAction") }}
          </DropdownMenuItem>
          <DropdownMenuItem :disabled="isLast" @select="emit('sort-down')">
            {{ t("globalWorkspaces.moveDownAction") }}
          </DropdownMenuItem>
          <DropdownMenuItem :disabled="isFirst" @select="emit('sort-top')">
            {{ t("globalWorkspaces.pinTopAction") }}
          </DropdownMenuItem>
        </DropdownMenuContent>
      </DropdownMenu>
      <div class="flex flex-wrap items-center justify-end gap-2">
        <Button
          variant="outline"
          size="sm"
          :disabled="workspace.missing"
          @click="emit('toggle-open')"
        >
          {{
            workspace.open ? t("globalWorkspaces.closeAction") : t("globalWorkspaces.openAction")
          }}
        </Button>
        <Button variant="outline" size="sm" :disabled="workspace.missing" @click="emit('open-dir')">
          {{ t("globalWorkspaces.openDirAction") }}
        </Button>
        <Button variant="outline" size="sm" :disabled="workspace.missing" @click="emit('rename')">
          {{ t("globalWorkspaces.renameAction") }}
        </Button>
        <Button variant="outline" size="sm" :disabled="workspace.missing" @click="emit('move')">
          {{ t("globalWorkspaces.moveAction") }}
        </Button>
        <Button v-if="workspace.missing" variant="outline" size="sm" @click="emit('relocate')">
          {{ t("globalWorkspaces.relocateAction") }}
        </Button>
        <Button variant="destructive" size="sm" @click="emit('unregister')">
          {{ t("globalWorkspaces.unregisterAction") }}
        </Button>
        <div class="flex items-center gap-1.5">
          <Checkbox
            :id="`cogx-startup-${workspace.workspace_id}`"
            :model-value="workspace.open_on_startup"
            :disabled="workspace.missing"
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
    </div>
  </Card>
</template>
