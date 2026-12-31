<script setup lang="ts">
// 移除挂载源确认弹窗：列出该源运行中的插件，必须全部终止后才允许确认取消登记。

import { pluginShortName } from "@src/ui/display-name";
import { useI18n } from "vue-i18n";
import type { MountSourceView } from "@cogx/shared/types/MountSourceView";
import type { RunningPluginView } from "@cogx/shared/types/RunningPluginView";
import { Button } from "@src/components/ui/button";
import {
  Dialog,
  DialogContent,
  DialogDescription,
  DialogFooter,
  DialogHeader,
  DialogTitle,
} from "@src/components/ui/dialog";

const props = defineProps<{
  source: MountSourceView | null;
  running: Array<{ workspace_id: string; plugin: RunningPluginView }>;
  loadingRunning: boolean;
  terminatingAll: boolean;
  removing: boolean;
}>();

const emit = defineEmits<{
  close: [];
  terminate: [];
  confirm: [];
}>();
const { t } = useI18n();
</script>

<template>
  <Dialog
    :open="props.source !== null"
    @update:open="
      (open: boolean) => {
        if (!open) {
          emit('close');
        }
      }
    "
  >
    <DialogContent bem="cogx-mount-source-remove-dialog" class="sm:max-w-md">
      <DialogHeader>
        <DialogTitle>{{ t("workshopMount.removeAction") }}</DialogTitle>
        <DialogDescription class="cogx-selectable break-all">
          {{
            props.source !== null
              ? t("workshopMount.confirmRemove", { path: props.source.path })
              : ""
          }}
        </DialogDescription>
      </DialogHeader>
      <div class="cogx-mount-source-remove-dialog__body flex flex-col gap-2">
        <p
          class="cogx-mount-source-remove-dialog__running-title text-xs font-medium text-foreground"
        >
          {{ t("workshopMount.runningTitle") }}
        </p>
        <div class="cogx-mount-source-remove-dialog__running-area min-h-10">
          <p
            v-if="props.loadingRunning"
            class="cogx-mount-source-remove-dialog__running-loading text-xs text-muted-foreground"
          >
            {{ t("workshopMount.runningLoading") }}
          </p>
          <p
            v-else-if="props.running.length === 0"
            class="cogx-mount-source-remove-dialog__running-empty text-xs text-muted-foreground"
          >
            {{ t("workshopMount.noRunning") }}
          </p>
          <div
            v-else
            class="cogx-mount-source-remove-dialog__running-list flex max-h-40 flex-col gap-1 overflow-y-auto"
          >
            <span
              v-for="item in props.running"
              :key="`${item.workspace_id}-${item.plugin.plugin_id}`"
              class="cogx-mount-source-remove-dialog__running-item text-xs text-foreground"
            >
              {{ item.plugin.title }}（{{ pluginShortName(item.plugin.plugin_id) }}）
            </span>
          </div>
        </div>
        <Button
          v-if="props.running.length > 0"
          variant="destructive"
          size="sm"
          bem="cogx-mount-source-remove-dialog__terminate-button"
          :loading="props.terminatingAll"
          :disabled="props.loadingRunning"
          @click="emit('terminate')"
        >
          {{ t("workshopMount.terminateAll") }}
        </Button>
      </div>
      <DialogFooter class="gap-2">
        <Button
          variant="outline"
          bem="cogx-mount-source-remove-dialog__cancel-button"
          :disabled="props.removing"
          @click="emit('close')"
        >
          {{ t("common.cancel") }}
        </Button>
        <Button
          variant="destructive"
          bem="cogx-mount-source-remove-dialog__confirm-button"
          :loading="props.removing"
          :disabled="props.running.length > 0 || props.loadingRunning"
          @click="emit('confirm')"
        >
          {{ t("workshopMount.confirmRemoveAction") }}
        </Button>
      </DialogFooter>
    </DialogContent>
  </Dialog>
</template>
