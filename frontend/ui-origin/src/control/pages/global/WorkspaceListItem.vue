<script setup lang="ts">
// 全局管理 → 工作区列表项：上方展示信息与展开的上移/下移/置顶按钮，下方操作区提供开关、目录、重命名、移动、重定位与注销。

import { useI18n } from "vue-i18n";
import type { WorkspaceView } from "@cogx/shared/types/WorkspaceView";
import { PhArrowDown, PhArrowLineUp, PhArrowUp } from "@phosphor-icons/vue";
import { formatTime } from "@src/ui/format";
import { Badge } from "@src/components/ui/badge";
import { Button } from "@src/components/ui/button";
import { Card } from "@src/components/ui/card";
import { Checkbox } from "@src/components/ui/checkbox";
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
    bem="cogx-workspace-list-item"
    class="gap-0 px-4 py-4"
    :class="workspace.missing ? 'border-destructive/40 bg-destructive/10' : 'bg-card'"
  >
    <div class="cogx-workspace-list-item__header flex flex-wrap items-start justify-between gap-3">
      <button
        type="button"
        class="cogx-workspace-list-item__main cogx-hover cogx-hover--subtle min-w-0 flex-1 rounded-md px-1 py-0.5 text-left disabled:cursor-not-allowed disabled:opacity-60"
        :disabled="workspace.missing"
        @click="emit('enter')"
      >
        <span class="cogx-workspace-list-item__title-row flex flex-wrap items-center gap-2">
          <span
            class="cogx-workspace-list-item__name truncate text-sm font-medium text-foreground"
            >{{ workspace.name }}</span
          >
          <Badge :variant="workspace.open ? 'default' : 'secondary'">
            {{ workspace.open ? t("globalWorkspaces.open") : t("globalWorkspaces.closed") }}
          </Badge>
          <Badge v-if="workspace.missing" variant="destructive">
            {{ t("globalWorkspaces.missingTag") }}
          </Badge>
        </span>
        <span
          class="cogx-workspace-list-item__meta mt-1 block truncate text-xs text-muted-foreground"
        >
          {{ workspace.workspace_id }} · {{ workspace.path }}
        </span>
        <span
          class="cogx-workspace-list-item__time mt-0.5 block truncate text-xs text-muted-foreground"
        >
          {{ formatTime(workspace.last_opened_at) }}
        </span>
      </button>
      <div class="cogx-workspace-list-item__sort-actions flex shrink-0 items-center gap-1.5">
        <Button
          bem="cogx-workspace-list-item__sort-up-button"
          variant="outline"
          size="icon-sm"
          :disabled="isFirst"
          :title="t('globalWorkspaces.moveUpAction')"
          :aria-label="t('globalWorkspaces.moveUpAction')"
          @click="emit('sort-up')"
        >
          <PhArrowUp class="size-4" aria-hidden="true" />
        </Button>
        <Button
          bem="cogx-workspace-list-item__sort-down-button"
          variant="outline"
          size="icon-sm"
          :disabled="isLast"
          :title="t('globalWorkspaces.moveDownAction')"
          :aria-label="t('globalWorkspaces.moveDownAction')"
          @click="emit('sort-down')"
        >
          <PhArrowDown class="size-4" aria-hidden="true" />
        </Button>
        <Button
          bem="cogx-workspace-list-item__sort-top-button"
          variant="outline"
          size="icon-sm"
          :disabled="isFirst"
          :title="t('globalWorkspaces.pinTopAction')"
          :aria-label="t('globalWorkspaces.pinTopAction')"
          @click="emit('sort-top')"
        >
          <PhArrowLineUp class="size-4" aria-hidden="true" />
        </Button>
      </div>
    </div>
    <div
      class="cogx-workspace-list-item__actions mt-3 flex flex-wrap items-center gap-2 border-t border-border/60 pt-3"
    >
      <Button
        bem="cogx-workspace-list-item__toggle-open-button"
        :variant="workspace.open ? 'outline' : 'default'"
        size="sm"
        :disabled="workspace.missing"
        @click="emit('toggle-open')"
      >
        {{ workspace.open ? t("globalWorkspaces.closeAction") : t("globalWorkspaces.openAction") }}
      </Button>
      <Button
        bem="cogx-workspace-list-item__open-dir-button"
        variant="outline"
        size="sm"
        :disabled="workspace.missing"
        @click="emit('open-dir')"
      >
        {{ t("globalWorkspaces.openDirAction") }}
      </Button>
      <Button
        bem="cogx-workspace-list-item__rename-button"
        variant="outline"
        size="sm"
        :disabled="workspace.missing"
        @click="emit('rename')"
      >
        {{ t("globalWorkspaces.renameAction") }}
      </Button>
      <Button
        bem="cogx-workspace-list-item__move-button"
        variant="outline"
        size="sm"
        :disabled="workspace.missing"
        @click="emit('move')"
      >
        {{ t("globalWorkspaces.moveAction") }}
      </Button>
      <Button
        v-if="workspace.missing"
        bem="cogx-workspace-list-item__relocate-button"
        variant="outline"
        size="sm"
        @click="emit('relocate')"
      >
        {{ t("globalWorkspaces.relocateAction") }}
      </Button>
      <Button
        bem="cogx-workspace-list-item__unregister-button"
        variant="destructive"
        size="sm"
        @click="emit('unregister')"
      >
        {{ t("globalWorkspaces.unregisterAction") }}
      </Button>
      <div class="cogx-workspace-list-item__startup ml-auto flex items-center gap-1.5">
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
  </Card>
</template>
