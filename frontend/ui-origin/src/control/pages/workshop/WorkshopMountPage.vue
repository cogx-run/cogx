<script setup lang="ts">
// CogX 工坊 → 挂载源：选择本地目录登记、扫描、重扫与移除。

import { onMounted, ref } from "vue";
import { useI18n } from "vue-i18n";
import type { MountSourceView } from "@cogx/shared/types/MountSourceView";
import { useControlStore } from "@src/control/context";
import { errorMessage } from "@cogx/ui-api";
import { formatTime } from "@src/ui/format";

const { t } = useI18n();
const store = useControlStore();
const { api } = store.client;

const sources = ref<MountSourceView[]>([]);
const pathValue = ref("");
const notice = ref<string | null>(null);
const picking = ref(false);

async function loadSources(): Promise<void> {
  try {
    const result = await api.source.mount.list();
    sources.value = [...result.sources].sort((left, right) =>
      left.source_id.localeCompare(right.source_id),
    );
  } catch (error) {
    notice.value = errorMessage(error);
  }
}

async function pickDirectory(): Promise<void> {
  picking.value = true;
  try {
    const result = await api.dialog.pick_directory({ title: t("workshopMount.pickDirTitle") });
    const selected = result.path;
    if (selected !== null && selected.length > 0) {
      pathValue.value = selected;
      notice.value = null;
    }
  } catch (error) {
    notice.value = errorMessage(error);
  } finally {
    picking.value = false;
  }
}

async function register(): Promise<void> {
  if (pathValue.value.trim().length === 0) {
    notice.value = t("workshopMount.noticeNoPath");
    return;
  }
  try {
    const result = await api.source.mount.register({ path: pathValue.value.trim() });
    pathValue.value = "";
    await loadSources();
    notice.value = t("workshopMount.registered", {
      id: result.source.source_id,
      count: result.source.plugins.length,
    });
    void store.refreshWorkspaces(store.selectedWorkspaceId.value);
  } catch (error) {
    notice.value = errorMessage(error);
  }
}

async function rescan(sourceId: string): Promise<void> {
  try {
    const result = await api.source.mount.rescan({ source_id: sourceId });
    await loadSources();
    notice.value = t("workshopMount.rescanned", {
      id: sourceId,
      count: result.source.plugins.length,
    });
    void store.refreshWorkspaces(store.selectedWorkspaceId.value);
  } catch (error) {
    notice.value = errorMessage(error);
  }
}

async function remove(source: MountSourceView): Promise<void> {
  if (!window.confirm(t("workshopMount.confirmRemove", { path: source.path }))) {
    return;
  }
  try {
    await api.source.mount.remove({ source_id: source.source_id });
    await loadSources();
    notice.value = t("workshopMount.removed", { id: source.source_id });
    void store.refreshWorkspaces(store.selectedWorkspaceId.value);
  } catch (error) {
    notice.value = errorMessage(error);
  }
}

onMounted(() => {
  void loadSources();
});
</script>

<template>
  <section class="flex flex-col gap-3 rounded-lg border border-slate-200 bg-white p-4 shadow-sm">
    <h2 class="text-sm font-semibold text-slate-900">{{ t("workshopMount.title") }}</h2>
    <p class="text-xs text-slate-500">{{ t("workshopMount.desc") }}</p>
    <p v-if="notice !== null" class="text-xs text-amber-600">{{ notice }}</p>
    <div class="flex flex-wrap items-center gap-2">
      <input
        class="min-w-64 flex-1 rounded border border-slate-300 bg-slate-50 px-2 py-1 text-xs text-slate-700"
        readonly
        :placeholder="t('workshopMount.pathPlaceholder')"
        :value="pathValue"
      />
      <button
        type="button"
        class="rounded border border-slate-300 bg-white px-2 py-1 text-xs text-slate-700 hover:border-sky-500 disabled:opacity-50"
        :disabled="picking"
        @click="pickDirectory"
      >
        {{ picking ? t("workshopMount.choosing") : t("workshopMount.chooseDir") }}
      </button>
      <button
        type="button"
        class="rounded bg-sky-600 px-3 py-1 text-xs font-medium text-white hover:bg-sky-500"
        @click="register"
      >
        {{ t("workshopMount.registerAction") }}
      </button>
    </div>
    <p v-if="sources.length === 0" class="text-xs text-slate-400">
      {{ t("workshopMount.empty") }}
    </p>
    <div class="flex flex-col gap-2">
      <div
        v-for="source in sources"
        :key="source.source_id"
        class="flex flex-col gap-1.5 rounded border border-slate-200 bg-slate-50/70 p-3"
      >
        <div class="flex flex-wrap items-center justify-between gap-2">
          <div class="flex min-w-0 flex-col gap-0.5">
            <span class="truncate text-xs font-medium text-slate-800">{{ source.source_id }}</span>
            <span class="break-all text-[10px] text-slate-500">{{ source.path }}</span>
          </div>
          <span
            class="rounded px-1.5 py-0.5 text-[10px]"
            :class="
              source.available ? 'bg-emerald-100 text-emerald-700' : 'bg-rose-100 text-rose-700'
            "
          >
            {{ source.available ? t("workshopMount.available") : t("workshopMount.unavailable") }}
          </span>
        </div>
        <p class="text-[10px] text-slate-500">
          {{
            t("workshopMount.summary", {
              count: source.plugins.length,
              time: formatTime(source.updated_at),
            })
          }}
        </p>
        <div v-if="source.plugins.length > 0" class="flex flex-col gap-0.5">
          <span
            v-for="plugin in source.plugins"
            :key="plugin.plugin_name"
            class="text-[11px] text-slate-700"
          >
            {{ plugin.plugin_name }} · {{ plugin.title }} · v{{ plugin.version }}
          </span>
        </div>
        <div class="flex flex-wrap items-center gap-1.5">
          <button
            type="button"
            class="rounded border border-slate-300 bg-white px-2 py-1 text-xs text-slate-700 hover:border-sky-500"
            @click="rescan(source.source_id)"
          >
            {{ t("workshopMount.rescan") }}
          </button>
          <button
            type="button"
            class="rounded border border-rose-300 bg-white px-2 py-1 text-xs text-rose-600 hover:bg-rose-50"
            @click="remove(source)"
          >
            {{ t("workshopMount.removeAction") }}
          </button>
        </div>
      </div>
    </div>
  </section>
</template>
