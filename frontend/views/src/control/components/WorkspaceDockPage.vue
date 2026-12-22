<script setup lang="ts">
// 工作区 → 程序坞：形态切换与独立排序设置。

import { computed, onBeforeUnmount, onMounted, ref, watch } from "vue";
import { useI18n } from "vue-i18n";
import type { DockConfig } from "@shared/types/DockConfig";
import type { PluginView } from "@shared/types/PluginView";
import type { PresetView } from "@shared/types/PresetView";
import { errorMessage } from "@host-api/error";
import { useControlStore } from "@src/control/context";
import { buildAllDockEntries, buildDockItemsAfterReorder, moveDockEntry } from "@src/ui/dock-model";
import type { DockEntry } from "@src/ui/dock-model";
import { hashTextIconColor } from "@src/ui/icon";

const { t } = useI18n();
const EMPTY_DOCK: DockConfig = { detached: false, edge: "left", items: [], hidden: [] };

const store = useControlStore();
const { api } = store.client;
const { selectedWorkspaceId, selectedWorkspace, domain, activeMenu } = store;

const dock = ref<DockConfig>(EMPTY_DOCK);
const plugins = ref<PluginView[]>([]);
const presets = ref<PresetView[]>([]);
const notice = ref<string | null>(null);
const loading = ref(false);

const entries = computed(() => buildAllDockEntries(plugins.value, presets.value, dock.value.items));
const hiddenKeys = computed(() => {
  const keys = new Set<string>();
  for (const item of dock.value.hidden) {
    keys.add(`${item.kind}:${item.id}`);
  }
  return keys;
});

function isHidden(entry: DockEntry): boolean {
  return hiddenKeys.value.has(entry.key);
}

function toggleHidden(entry: DockEntry): void {
  const item = { kind: entry.kind, id: entry.id };
  const hidden = isHidden(entry)
    ? dock.value.hidden.filter(
        (existing) => existing.kind !== entry.kind || existing.id !== entry.id,
      )
    : [...dock.value.hidden, item];
  void saveDock({ ...dock.value, hidden });
}

async function refresh(): Promise<void> {
  const workspaceId = selectedWorkspaceId.value;
  if (workspaceId === null) {
    dock.value = EMPTY_DOCK;
    plugins.value = [];
    presets.value = [];
    return;
  }
  loading.value = true;
  try {
    const [nextPlugins, nextPresets, nextDock] = await Promise.all([
      api.plugin.list(workspaceId),
      api.preset.list(workspaceId),
      api.dock.get(workspaceId),
    ]);
    plugins.value = nextPlugins;
    presets.value = nextPresets;
    dock.value = nextDock;
  } catch (error) {
    notice.value = errorMessage(error);
  } finally {
    loading.value = false;
  }
}

async function saveDock(next: DockConfig, message?: string): Promise<void> {
  const workspaceId = selectedWorkspaceId.value;
  if (workspaceId === null) {
    return;
  }
  notice.value = null;
  try {
    await api.dock.save(workspaceId, next);
    if (message !== undefined) {
      notice.value = message;
    }
    await refresh();
  } catch (error) {
    notice.value = errorMessage(error);
  }
}

function toggleDetached(): void {
  const next: DockConfig = {
    detached: !dock.value.detached,
    edge: dock.value.edge,
    items: dock.value.items,
    hidden: dock.value.hidden,
  };
  void saveDock(
    next,
    next.detached ? t("workspaceDock.detachedNotice") : t("workspaceDock.attachedNotice"),
  );
}

function move(entry: DockEntry, delta: number): void {
  const reordered = moveDockEntry(entries.value, entry.key, delta);
  if (reordered === entries.value) {
    return;
  }
  const items = buildDockItemsAfterReorder(reordered, dock.value.items);
  void saveDock({ ...dock.value, items });
}

const listener = (event: string): void => {
  if (event === "plugins-changed" || event === "presets-changed" || event === "dock-changed") {
    void refresh();
  }
};

watch([selectedWorkspaceId, domain, activeMenu], () => {
  if (domain.value === "workspace" && activeMenu.value === "dock") {
    void refresh();
  }
});

onMounted(() => {
  store.pushListeners.add(listener);
  void refresh();
});

onBeforeUnmount(() => {
  store.pushListeners.delete(listener);
});
</script>

<template>
  <section class="flex flex-col gap-3 rounded-lg border border-slate-200 bg-white p-4 shadow-sm">
    <div class="flex flex-wrap items-center justify-between gap-2">
      <div>
        <h2 class="text-sm font-semibold text-slate-900">{{ t("workspaceDock.title") }}</h2>
        <p class="text-xs text-slate-500">
          {{
            t("workspaceDock.desc", {
              name: selectedWorkspace?.name ?? t("common.notSelectedWorkspace"),
            })
          }}
        </p>
      </div>
      <div class="flex items-center gap-2">
        <button
          type="button"
          class="rounded border border-slate-300 bg-white px-2 py-1 text-xs text-slate-700 hover:border-sky-500"
          @click="refresh"
        >
          {{ t("workspaceDock.refresh") }}
        </button>
        <button
          type="button"
          class="rounded bg-sky-600 px-2 py-1 text-xs font-medium text-white hover:bg-sky-500"
          @click="toggleDetached"
        >
          {{ dock.detached ? t("workspaceDock.attachAction") : t("workspaceDock.detachAction") }}
        </button>
      </div>
    </div>
    <p class="text-[11px] text-slate-500">
      {{
        t("workspaceDock.formLine", {
          form: dock.detached ? t("workspaceDock.formDetached") : t("workspaceDock.formAttached"),
        })
      }}
    </p>
    <p v-if="notice !== null" class="text-xs text-amber-600">{{ notice }}</p>
    <p v-if="loading" class="text-xs text-slate-400">{{ t("workspaceDock.loading") }}</p>
    <p v-else-if="entries.length === 0" class="text-xs text-slate-400">
      {{ t("workspaceDock.empty") }}
    </p>
    <div class="flex flex-col gap-1.5">
      <div
        v-for="(entry, index) in entries"
        :key="entry.key"
        class="flex items-center justify-between gap-2 rounded border border-slate-200 bg-slate-50/70 px-3 py-2"
        :class="isHidden(entry) ? 'opacity-60' : ''"
      >
        <div class="flex min-w-0 items-center gap-2">
          <span
            class="flex h-7 w-7 shrink-0 items-center justify-center rounded text-xs font-semibold text-white"
            :style="{ backgroundColor: hashTextIconColor(entry.title) }"
          >
            {{ entry.title.trim().charAt(0) || "?" }}
          </span>
          <div class="min-w-0">
            <p class="flex items-center gap-1.5 truncate text-xs font-medium text-slate-900">
              <span class="truncate">{{ entry.title }}</span>
              <span
                v-if="isHidden(entry)"
                class="shrink-0 rounded bg-slate-200 px-1.5 py-0.5 text-[10px] text-slate-600"
              >
                {{ t("workspaceDock.hiddenTag") }}
              </span>
            </p>
            <p class="truncate text-[10px] text-slate-500">
              {{
                entry.kind === "plugin"
                  ? t("workspaceDock.kindPlugin", { id: entry.id })
                  : t("workspaceDock.kindPreset", { id: entry.id })
              }}
            </p>
          </div>
        </div>
        <div class="flex shrink-0 items-center gap-1">
          <button
            type="button"
            class="rounded border border-slate-300 bg-white px-2 py-0.5 text-[11px] text-slate-700 hover:border-sky-500 disabled:opacity-40"
            :disabled="index === 0"
            @click="move(entry, -1)"
          >
            {{ t("workspaceDock.moveUp") }}
          </button>
          <button
            type="button"
            class="rounded border border-slate-300 bg-white px-2 py-0.5 text-[11px] text-slate-700 hover:border-sky-500 disabled:opacity-40"
            :disabled="index === entries.length - 1"
            @click="move(entry, 1)"
          >
            {{ t("workspaceDock.moveDown") }}
          </button>
          <button
            type="button"
            class="rounded border border-slate-300 bg-white px-2 py-0.5 text-[11px] text-slate-700 hover:border-sky-500"
            @click="toggleHidden(entry)"
          >
            {{ isHidden(entry) ? t("workspaceDock.showAction") : t("workspaceDock.hideAction") }}
          </button>
        </div>
      </div>
    </div>
  </section>
</template>
