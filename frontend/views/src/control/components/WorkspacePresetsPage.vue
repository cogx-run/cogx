<script setup lang="ts">
// 工作区 → 分屏预设：预设列表、新建/编辑、删除与打开。

import { computed, onBeforeUnmount, onMounted, ref, watch } from "vue";
import { useI18n } from "vue-i18n";
import type { PluginMode } from "@shared/types/PluginMode";
import type { PluginView } from "@shared/types/PluginView";
import type { PresetInput } from "@shared/types/PresetInput";
import type { PresetLayout } from "@shared/types/PresetLayout";
import type { PresetView } from "@shared/types/PresetView";
import { errorMessage } from "@host-api/error";
import { useControlStore } from "@src/control/context";

const { t } = useI18n();
const store = useControlStore();
const { api } = store.client;
const { selectedWorkspaceId, selectedWorkspace, domain, activeMenu } = store;

const presets = ref<PresetView[]>([]);
const plugins = ref<PluginView[]>([]);
const notice = ref<string | null>(null);
const loading = ref(false);
const formOpen = ref(false);
const editingId = ref<string | null>(null);
const formName = ref("");
const formMode = ref<PluginMode>("dock");
const formLayout = ref<PresetLayout>("two");
const formPanelSlots = ref<Array<string | null>>([null, null]);
const formSoloSlots = ref<string[]>([]);

const panelCandidates = computed(() => {
  const result: PluginView[] = [];
  for (const plugin of plugins.value) {
    if (plugin.installed && !plugin.is_weblet) {
      result.push(plugin);
    }
  }
  return result;
});

const soloCandidates = computed(() => {
  const result: PluginView[] = [];
  for (const plugin of plugins.value) {
    if (plugin.installed) {
      result.push(plugin);
    }
  }
  return result;
});

const layoutOptions = computed<Array<{ value: PresetLayout; label: string }>>(() => [
  { value: "two", label: t("workspacePresets.layoutTwo") },
  { value: "three", label: t("workspacePresets.layoutThree") },
  { value: "four", label: t("workspacePresets.layoutFour") },
]);

function slotCountOf(layout: PresetLayout): number {
  if (layout === "two") {
    return 2;
  }
  if (layout === "three") {
    return 3;
  }
  return 4;
}

function layoutLabel(layout: PresetLayout): string {
  for (const option of layoutOptions.value) {
    if (option.value === layout) {
      return option.label;
    }
  }
  return layout;
}

function pluginTitle(pluginId: string): string {
  for (const plugin of plugins.value) {
    if (plugin.plugin_id === pluginId) {
      return plugin.title;
    }
  }
  return pluginId;
}

function slotSummary(preset: PresetView): string {
  const parts: string[] = [];
  preset.panel_slots.forEach((pluginId, index) => {
    if (pluginId !== null) {
      parts.push(
        t("workspacePresets.slotLabel", {
          index: index + 1,
          title: pluginTitle(pluginId),
        }),
      );
    }
  });
  for (const pluginId of preset.solo_slots) {
    parts.push(`Solo: ${pluginTitle(pluginId)}`);
  }
  if (parts.length === 0) {
    return t("workspacePresets.emptySlots");
  }
  return parts.join(" / ");
}

function usedElsewhere(
  pluginId: string,
  panelIndex: number | null,
  soloIndex: number | null,
): boolean {
  if (panelIndex === null && soloIndex === null) {
    return false;
  }
  for (let index = 0; index < formPanelSlots.value.length; index += 1) {
    if (index !== panelIndex && formPanelSlots.value[index] === pluginId) {
      return true;
    }
  }
  for (let index = 0; index < formSoloSlots.value.length; index += 1) {
    if (index !== soloIndex && formSoloSlots.value[index] === pluginId) {
      return true;
    }
  }
  return false;
}

async function refresh(): Promise<void> {
  const workspaceId = selectedWorkspaceId.value;
  if (workspaceId === null) {
    presets.value = [];
    plugins.value = [];
    return;
  }
  loading.value = true;
  try {
    const [nextPlugins, nextPresets] = await Promise.all([
      api.listPlugins(workspaceId),
      api.listPresets(workspaceId),
    ]);
    plugins.value = nextPlugins;
    presets.value = nextPresets;
  } catch (error) {
    notice.value = errorMessage(error);
  } finally {
    loading.value = false;
  }
}

async function run(operation: () => Promise<unknown>, message?: string): Promise<void> {
  notice.value = null;
  try {
    await operation();
    if (message !== undefined) {
      notice.value = message;
    }
    await refresh();
  } catch (error) {
    notice.value = errorMessage(error);
  }
}

function syncPanelSlotCount(): void {
  const count = slotCountOf(formLayout.value);
  const next: Array<string | null> = [];
  for (let index = 0; index < count; index += 1) {
    next.push(formPanelSlots.value[index] ?? null);
  }
  formPanelSlots.value = next;
}

function openCreate(): void {
  editingId.value = null;
  formName.value = "";
  formMode.value = "dock";
  formLayout.value = "two";
  formPanelSlots.value = [null, null];
  formSoloSlots.value = [];
  formOpen.value = true;
}

function openEdit(preset: PresetView): void {
  editingId.value = preset.preset_id;
  formName.value = preset.name;
  formMode.value = preset.mode;
  formLayout.value = preset.layout;
  formPanelSlots.value = preset.panel_slots.slice();
  formSoloSlots.value = preset.solo_slots.slice();
  formOpen.value = true;
}

function cancelForm(): void {
  formOpen.value = false;
}

function onPanelChange(index: number, event: Event): void {
  const value = (event.target as HTMLSelectElement).value;
  const next = formPanelSlots.value.slice();
  next[index] = value.length === 0 ? null : value;
  formPanelSlots.value = next;
}

function onSoloChange(index: number, event: Event): void {
  const value = (event.target as HTMLSelectElement).value;
  const next = formSoloSlots.value.slice();
  next[index] = value;
  formSoloSlots.value = next;
}

function addSoloSlot(): void {
  formSoloSlots.value = [...formSoloSlots.value, ""];
}

function removeSoloSlot(index: number): void {
  const next = formSoloSlots.value.slice();
  next.splice(index, 1);
  formSoloSlots.value = next;
}

function save(): void {
  const workspaceId = selectedWorkspaceId.value;
  if (workspaceId === null) {
    return;
  }
  const input: PresetInput = {
    preset_id: editingId.value,
    name: formName.value.trim(),
    mode: formMode.value,
    layout: formLayout.value,
    panel_slots: formPanelSlots.value.slice(),
    solo_slots: formSoloSlots.value.filter((id) => id.length > 0),
  };
  void run(async () => {
    await api.savePreset(workspaceId, input);
    formOpen.value = false;
  }, t("workspacePresets.savedNotice"));
}

function removePreset(preset: PresetView): void {
  const workspaceId = selectedWorkspaceId.value;
  if (workspaceId === null) {
    return;
  }
  void run(
    () => api.deletePreset(workspaceId, preset.preset_id),
    t("workspacePresets.deletedNotice", { name: preset.name }),
  );
}

function openPreset(preset: PresetView): void {
  const workspaceId = selectedWorkspaceId.value;
  if (workspaceId === null) {
    return;
  }
  void run(
    async () => {
      const updated = await api.openPreset(workspaceId, preset.preset_id);
      if (updated.running_place === "embedded") {
        await api.openWorkspace(workspaceId);
      }
    },
    t("workspacePresets.openedNotice", { name: preset.name }),
  );
}

const listener = (event: string): void => {
  if (event === "plugins-changed" || event === "presets-changed") {
    void refresh();
  }
};

watch([selectedWorkspaceId, domain, activeMenu], () => {
  if (domain.value === "workspace" && activeMenu.value === "presets") {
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
        <h2 class="text-sm font-semibold text-slate-900">{{ t("workspacePresets.title") }}</h2>
        <p class="text-xs text-slate-500">
          {{
            t("workspacePresets.desc", {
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
          {{ t("workspacePresets.refresh") }}
        </button>
        <button
          type="button"
          class="rounded bg-sky-600 px-2 py-1 text-xs font-medium text-white hover:bg-sky-500"
          @click="openCreate"
        >
          {{ t("workspacePresets.newPreset") }}
        </button>
      </div>
    </div>
    <p v-if="notice !== null" class="text-xs text-amber-600">{{ notice }}</p>

    <div
      v-if="formOpen"
      class="flex flex-col gap-3 rounded border border-sky-200 bg-sky-50/50 p-3 text-xs text-slate-700"
    >
      <p class="text-xs font-medium text-slate-900">
        {{
          editingId === null
            ? t("workspacePresets.formNew")
            : t("workspacePresets.formEdit", { id: editingId })
        }}
      </p>
      <div class="flex flex-wrap items-center gap-3">
        <label class="flex items-center gap-1.5">
          <span>{{ t("workspacePresets.name") }}</span>
          <input
            v-model="formName"
            class="w-48 rounded border border-slate-300 bg-white px-2 py-1 text-xs text-slate-900"
            :placeholder="t('workspacePresets.namePlaceholder')"
          />
        </label>
        <label class="flex items-center gap-1.5">
          <span>{{ t("workspacePresets.mode") }}</span>
          <select
            v-model="formMode"
            class="rounded border border-slate-300 bg-white px-2 py-1 text-xs"
          >
            <option value="dock">{{ t("workspacePresets.modeDockOption") }}</option>
            <option value="solo">{{ t("workspacePresets.modeSoloOption") }}</option>
          </select>
        </label>
        <label class="flex items-center gap-1.5">
          <span>{{ t("workspacePresets.layout") }}</span>
          <select
            v-model="formLayout"
            class="rounded border border-slate-300 bg-white px-2 py-1 text-xs"
            @change="syncPanelSlotCount"
          >
            <option v-for="option in layoutOptions" :key="option.value" :value="option.value">
              {{ option.label }}
            </option>
          </select>
        </label>
      </div>
      <div class="flex flex-col gap-1.5">
        <span class="font-medium text-slate-800">{{ t("workspacePresets.panelSlotsTitle") }}</span>
        <div
          v-for="(slot, index) in formPanelSlots"
          :key="`panel-${index}`"
          class="flex items-center gap-2"
        >
          <span class="w-14 shrink-0 text-[11px] text-slate-500">
            {{ t("workspacePresets.slotIndex", { index: index + 1 }) }}
          </span>
          <select
            class="w-64 rounded border border-slate-300 bg-white px-2 py-1 text-xs"
            :value="slot ?? ''"
            @change="onPanelChange(index, $event)"
          >
            <option value="">{{ t("workspacePresets.emptySlot") }}</option>
            <option
              v-for="plugin in panelCandidates"
              :key="plugin.plugin_id"
              :value="plugin.plugin_id"
              :disabled="usedElsewhere(plugin.plugin_id, index, null)"
            >
              {{
                t("workspacePresets.pluginOption", { title: plugin.title, id: plugin.plugin_id })
              }}
            </option>
          </select>
        </div>
      </div>
      <div class="flex flex-col gap-1.5">
        <div class="flex items-center gap-2">
          <span class="font-medium text-slate-800">{{ t("workspacePresets.soloSlotsTitle") }}</span>
          <button
            type="button"
            class="rounded border border-slate-300 bg-white px-2 py-0.5 text-[11px] text-slate-700 hover:border-sky-500"
            @click="addSoloSlot"
          >
            {{ t("workspacePresets.addSolo") }}
          </button>
        </div>
        <p v-if="formSoloSlots.length === 0" class="text-[11px] text-slate-500">
          {{ t("workspacePresets.noSolo") }}
        </p>
        <div
          v-for="(solo, index) in formSoloSlots"
          :key="`solo-${index}`"
          class="flex items-center gap-2"
        >
          <span class="w-14 shrink-0 text-[11px] text-slate-500">Solo {{ index + 1 }}</span>
          <select
            class="w-64 rounded border border-slate-300 bg-white px-2 py-1 text-xs"
            :value="solo"
            @change="onSoloChange(index, $event)"
          >
            <option value="">{{ t("workspacePresets.selectPlugin") }}</option>
            <option
              v-for="plugin in soloCandidates"
              :key="plugin.plugin_id"
              :value="plugin.plugin_id"
              :disabled="usedElsewhere(plugin.plugin_id, null, index)"
            >
              {{
                t("workspacePresets.pluginOption", { title: plugin.title, id: plugin.plugin_id })
              }}
            </option>
          </select>
          <button
            type="button"
            class="rounded border border-rose-300 bg-white px-2 py-0.5 text-[11px] text-rose-600 hover:bg-rose-50"
            @click="removeSoloSlot(index)"
          >
            {{ t("workspacePresets.remove") }}
          </button>
        </div>
      </div>
      <div class="flex items-center gap-2">
        <button
          type="button"
          class="rounded bg-sky-600 px-3 py-1 text-xs font-medium text-white hover:bg-sky-500"
          @click="save"
        >
          {{ t("workspacePresets.savePreset") }}
        </button>
        <button
          type="button"
          class="rounded border border-slate-300 bg-white px-3 py-1 text-xs text-slate-700 hover:border-slate-400"
          @click="cancelForm"
        >
          {{ t("workspacePresets.cancel") }}
        </button>
      </div>
    </div>

    <p v-if="loading" class="text-xs text-slate-400">{{ t("workspacePresets.loading") }}</p>
    <p v-else-if="presets.length === 0" class="text-xs text-slate-400">
      {{ t("workspacePresets.empty") }}
    </p>
    <div class="flex flex-col gap-2">
      <div
        v-for="preset in presets"
        :key="preset.preset_id"
        class="flex flex-col gap-1.5 rounded border border-slate-200 bg-slate-50/70 p-3"
      >
        <div class="flex flex-wrap items-center justify-between gap-2">
          <div class="min-w-0">
            <p class="truncate text-xs font-medium text-slate-900">{{ preset.name }}</p>
            <p class="truncate text-[11px] text-slate-500">
              {{ preset.preset_id }} ·
              {{
                preset.mode === "dock"
                  ? t("workspacePresets.modeEmbedded")
                  : t("workspacePresets.modeWindow")
              }}
              · {{ layoutLabel(preset.layout) }}
            </p>
          </div>
          <div class="flex shrink-0 items-center gap-1">
            <span
              class="rounded px-1.5 py-0.5 text-[10px]"
              :class="
                preset.running ? 'bg-emerald-100 text-emerald-700' : 'bg-slate-200 text-slate-600'
              "
            >
              {{
                preset.running
                  ? preset.running_place === "window"
                    ? t("workspacePresets.runningWindow")
                    : t("workspacePresets.runningMain")
                  : t("workspacePresets.notOpen")
              }}
            </span>
            <button
              type="button"
              class="rounded border border-slate-300 bg-white px-2 py-1 text-xs text-slate-700 hover:border-sky-500"
              @click="openEdit(preset)"
            >
              {{ t("workspacePresets.edit") }}
            </button>
            <button
              type="button"
              class="rounded bg-sky-600 px-2 py-1 text-xs font-medium text-white hover:bg-sky-500"
              @click="openPreset(preset)"
            >
              {{ t("workspacePresets.open") }}
            </button>
            <button
              type="button"
              class="rounded border border-rose-300 bg-white px-2 py-1 text-xs text-rose-600 hover:bg-rose-50"
              @click="removePreset(preset)"
            >
              {{ t("workspacePresets.delete") }}
            </button>
          </div>
        </div>
        <p class="text-[11px] text-slate-600">{{ slotSummary(preset) }}</p>
      </div>
    </div>
  </section>
</template>
