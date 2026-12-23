<script setup lang="ts">
// 全局管理 → 工作区列表项：展示状态与元信息，操作通过 emit 交给页面执行。

import { useI18n } from "vue-i18n";
import type { WorkspaceView } from "@cogx/shared/types/WorkspaceView";
import { formatTime } from "@src/ui/format";

defineProps<{
  workspace: WorkspaceView;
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
  <div
    class="flex flex-wrap items-center justify-between gap-2 rounded border bg-slate-50/70 p-3"
    :class="workspace.missing ? 'border-rose-300 bg-rose-50/40' : 'border-slate-200'"
    draggable="true"
    :style="{ borderLeftWidth: '4px', borderLeftColor: workspace.theme_color }"
    @dragstart="emit('drag-start')"
    @dragover.prevent
    @drop="emit('drop')"
  >
    <button type="button" class="min-w-0 text-left" @click="emit('enter')">
      <div class="flex flex-wrap items-center gap-2">
        <span
          class="inline-block h-2.5 w-2.5 shrink-0 rounded-full"
          :style="{ backgroundColor: workspace.theme_color }"
        ></span>
        <span class="truncate text-xs font-medium text-slate-900">{{ workspace.name }}</span>
        <span
          class="rounded px-1.5 py-0.5 text-[10px]"
          :class="
            workspace.open ? 'bg-emerald-100 text-emerald-700' : 'bg-slate-200 text-slate-600'
          "
        >
          {{ workspace.open ? t("globalWorkspaces.open") : t("globalWorkspaces.closed") }}
        </span>
        <span
          v-if="workspace.missing"
          class="rounded bg-rose-100 px-1.5 py-0.5 text-[10px] text-rose-700"
        >
          {{ t("globalWorkspaces.missingTag") }}
        </span>
      </div>
      <p class="truncate text-[11px] text-slate-500">
        {{ workspace.workspace_id }} · {{ workspace.path }}
      </p>
      <p class="truncate text-[11px] text-slate-500">
        {{
          t("globalWorkspaces.metaLine", {
            time: formatTime(workspace.last_opened_at),
            count: workspace.plugin_count,
          })
        }}
      </p>
      <p
        class="truncate text-[11px] text-slate-500"
        :title="workspace.plugin_titles.join(t('common.listSeparator'))"
      >
        {{
          workspace.plugin_titles.length > 0
            ? t("globalWorkspaces.pluginsList", {
                names: workspace.plugin_titles.join(t("common.listSeparator")),
              })
            : t("globalWorkspaces.emptyPlugins")
        }}
      </p>
    </button>
    <div class="flex flex-wrap items-center gap-2">
      <button
        type="button"
        class="rounded border border-slate-300 bg-white px-2 py-1 text-xs text-slate-700 hover:border-sky-500 hover:text-sky-700"
        @click="emit('toggle-open')"
      >
        {{ workspace.open ? t("globalWorkspaces.closeAction") : t("globalWorkspaces.openAction") }}
      </button>
      <button
        type="button"
        class="rounded border border-slate-300 bg-white px-2 py-1 text-xs text-slate-700 hover:border-sky-500 hover:text-sky-700"
        :disabled="workspace.missing"
        @click="emit('open-dir')"
      >
        {{ t("globalWorkspaces.openDirAction") }}
      </button>
      <button
        type="button"
        class="rounded border border-slate-300 bg-white px-2 py-1 text-xs text-slate-700 hover:border-sky-500 hover:text-sky-700"
        @click="emit('rename')"
      >
        {{ t("globalWorkspaces.renameAction") }}
      </button>
      <button
        type="button"
        class="rounded border border-slate-300 bg-white px-2 py-1 text-xs text-slate-700 hover:border-sky-500 hover:text-sky-700"
        @click="emit('move')"
      >
        {{ t("globalWorkspaces.moveAction") }}
      </button>
      <button
        v-if="workspace.missing"
        type="button"
        class="rounded border border-amber-300 bg-white px-2 py-1 text-xs text-amber-700 hover:border-amber-500"
        @click="emit('relocate')"
      >
        {{ t("globalWorkspaces.relocateAction") }}
      </button>
      <button
        type="button"
        class="rounded border border-rose-300 bg-white px-2 py-1 text-xs text-rose-600 hover:bg-rose-50"
        @click="emit('unregister')"
      >
        {{ t("globalWorkspaces.unregisterAction") }}
      </button>
      <label class="flex items-center gap-1 text-[11px] text-slate-600">
        <input
          type="checkbox"
          :checked="workspace.open_on_startup"
          @change="emit('toggle-startup', ($event.target as HTMLInputElement).checked)"
        />
        {{ t("globalWorkspaces.startupLabel") }}
      </label>
    </div>
  </div>
</template>
