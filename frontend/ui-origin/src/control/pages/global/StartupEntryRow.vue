<script setup lang="ts">
// 启动偏好单行：工作区下拉框、可选插件/分屏预设下拉框与启用勾选框。

import { computed } from "vue";
import { useI18n } from "vue-i18n";
import type { StartupEntry } from "@cogx/shared/types/StartupEntry";
import type { StartupTarget } from "@cogx/shared/types/StartupTarget";
import type { StartupTargetKind } from "@cogx/shared/types/StartupTargetKind";
import type { WorkspaceView } from "@cogx/shared/types/WorkspaceView";
import { useStartupTargets } from "@src/control/composables/useStartupTargets";
import { Button } from "@src/components/ui/button";
import { Checkbox } from "@src/components/ui/checkbox";
import {
  Select,
  SelectContent,
  SelectItem,
  SelectTrigger,
  SelectValue,
} from "@src/components/ui/select";
import { Spinner } from "@src/components/ui/spinner";
import { PhX } from "@phosphor-icons/vue";

const NO_TARGET_VALUE = "__none__";

const props = defineProps<{
  entry: StartupEntry;
  workspaces: WorkspaceView[];
  disabled?: boolean;
}>();

const emit = defineEmits<{
  update: [entry: StartupEntry];
  remove: [];
}>();

const { t } = useI18n();
const { plugins, presets, loading, loadError } = useStartupTargets(() => props.entry.workspace_id);

const selectedTargetValue = computed<string>(() => {
  const target = props.entry.target;
  if (target === null) {
    return NO_TARGET_VALUE;
  }
  return `${target.kind}:${target.target_id}`;
});

const targetPlaceholder = computed(() =>
  loading.value ? t("globalStartup.loadingTargets") : t("globalStartup.entryTarget"),
);

function onWorkspaceChange(value: unknown): void {
  const workspaceId = String(value ?? "");
  emit("update", { ...props.entry, workspace_id: workspaceId, target: null });
}

function onTargetChange(value: unknown): void {
  const next = String(value ?? "");
  if (next === NO_TARGET_VALUE) {
    emit("update", { ...props.entry, target: null });
    return;
  }
  const separator = next.indexOf(":");
  if (separator <= 0) {
    return;
  }
  const kind = next.slice(0, separator);
  const targetId = next.slice(separator + 1);
  if ((kind !== "plugin" && kind !== "preset") || targetId.length === 0) {
    return;
  }
  const target: StartupTarget = { kind: kind as StartupTargetKind, target_id: targetId };
  emit("update", { ...props.entry, target });
}

function toggleEnabled(next: boolean): void {
  emit("update", { ...props.entry, enabled: next });
}
</script>

<template>
  <div class="cogx-startup-entry-row flex flex-wrap items-center gap-2">
    <Select
      :model-value="entry.workspace_id"
      :disabled="disabled === true || workspaces.length === 0"
      @update:model-value="onWorkspaceChange"
    >
      <SelectTrigger size="sm" class="cogx-startup-entry-row__workspace w-40">
        <SelectValue :placeholder="t('globalStartup.entryWorkspace')" />
      </SelectTrigger>
      <SelectContent>
        <SelectItem v-if="workspaces.length === 0" value="__empty__" disabled>
          {{ t("common.noOptions") }}
        </SelectItem>
        <SelectItem
          v-for="workspace in workspaces"
          :key="workspace.workspace_id"
          :value="workspace.workspace_id"
        >
          {{ workspace.name }}
        </SelectItem>
      </SelectContent>
    </Select>
    <Select
      :model-value="selectedTargetValue"
      :disabled="disabled === true || loading || entry.workspace_id.length === 0"
      @update:model-value="onTargetChange"
    >
      <SelectTrigger size="sm" class="cogx-startup-entry-row__target w-56">
        <Spinner v-if="loading" class="size-3.5" />
        <SelectValue :placeholder="targetPlaceholder" />
      </SelectTrigger>
      <SelectContent>
        <SelectItem :value="NO_TARGET_VALUE">{{
          t("globalStartup.entryOnlyWorkspace")
        }}</SelectItem>
        <SelectItem
          v-for="plugin in plugins"
          :key="plugin.plugin_id"
          :value="`plugin:${plugin.plugin_id}`"
        >
          {{ plugin.title }}
        </SelectItem>
        <SelectItem
          v-for="preset in presets"
          :key="preset.preset_id"
          :value="`preset:${preset.preset_id}`"
        >
          {{ t("wallpaperMode.kindPreset") }} · {{ preset.name }}
        </SelectItem>
      </SelectContent>
    </Select>
    <label
      class="cogx-startup-entry-row__enabled flex items-center gap-1.5 text-xs text-muted-foreground"
    >
      <Checkbox
        :model-value="entry.enabled"
        :disabled="disabled === true"
        @update:model-value="toggleEnabled($event === true)"
      />
      <span>{{ t("globalStartup.entryEnabled") }}</span>
    </label>
    <Button
      variant="ghost"
      size="icon-sm"
      bem="cogx-startup-entry-row__remove-button"
      :disabled="disabled === true"
      :title="t('globalStartup.entryRemove')"
      :aria-label="t('globalStartup.entryRemove')"
      @click="emit('remove')"
    >
      <PhX class="size-3.5" aria-hidden="true" />
    </Button>
    <p v-if="loadError !== null" class="w-full text-xs text-destructive">{{ loadError }}</p>
  </div>
</template>
