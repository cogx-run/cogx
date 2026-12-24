<script setup lang="ts">
// 分屏预设表单：新建或编辑预设的名称、形态、布局与槽位，提交交给页面保存。

import { computed, ref, watch } from "vue";
import { useI18n } from "vue-i18n";
import type { PluginMode } from "@cogx/shared/types/PluginMode";
import type { PluginViewModel } from "@src/ui/plugin-model";
import type { PresetInput } from "@cogx/shared/types/PresetInput";
import type { PresetLayout } from "@cogx/shared/types/PresetLayout";
import type { PresetView } from "@cogx/shared/types/PresetView";
import {
  buildPresetInput,
  presetLayoutOptions,
  slotCountOf,
  usedElsewhere,
} from "@src/control/pages/workspace/presets-helpers";

const props = defineProps<{
  preset: PresetView | null;
  plugins: PluginViewModel[];
}>();

const emit = defineEmits<{
  save: [input: PresetInput];
  cancel: [];
}>();

const { t } = useI18n();
const name = ref("");
const mode = ref<PluginMode>("dock");
const layout = ref<PresetLayout>("two");
const panelSlots = ref<Array<string | null>>([null, null]);
const soloSlots = ref<string[]>([]);

const layoutOptions = computed(() => presetLayoutOptions(t));

const panelCandidates = computed(() => {
  const result: PluginViewModel[] = [];
  for (const plugin of props.plugins) {
    if (plugin.installed && !plugin.is_weblet) {
      result.push(plugin);
    }
  }
  return result;
});

const soloCandidates = computed(() => {
  const result: PluginViewModel[] = [];
  for (const plugin of props.plugins) {
    if (plugin.installed) {
      result.push(plugin);
    }
  }
  return result;
});

// 初始化表单：编辑时带入预设字段，新建时使用默认值。
function loadPreset(): void {
  if (props.preset === null) {
    name.value = "";
    mode.value = "dock";
    layout.value = "two";
    panelSlots.value = [null, null];
    soloSlots.value = [];
    return;
  }
  name.value = props.preset.name;
  mode.value = props.preset.mode;
  layout.value = props.preset.layout;
  panelSlots.value = props.preset.panel_slots.slice();
  soloSlots.value = props.preset.solo_slots.slice();
}

watch(() => props.preset, loadPreset, { immediate: true });

// 布局变化时同步面板槽位数量：多退少补，保留已有选择。
function syncPanelSlotCount(): void {
  const count = slotCountOf(layout.value);
  const next: Array<string | null> = [];
  for (let index = 0; index < count; index += 1) {
    next.push(panelSlots.value[index] ?? null);
  }
  panelSlots.value = next;
}

function onPanelChange(index: number, event: Event): void {
  const value = (event.target as HTMLSelectElement).value;
  const next = panelSlots.value.slice();
  next[index] = value.length === 0 ? null : value;
  panelSlots.value = next;
}

function onSoloChange(index: number, event: Event): void {
  const value = (event.target as HTMLSelectElement).value;
  const next = soloSlots.value.slice();
  next[index] = value;
  soloSlots.value = next;
}

function addSoloSlot(): void {
  soloSlots.value = [...soloSlots.value, ""];
}

function removeSoloSlot(index: number): void {
  const next = soloSlots.value.slice();
  next.splice(index, 1);
  soloSlots.value = next;
}

// 提交表单：把当前字段拼装成保存入参。
function save(): void {
  emit(
    "save",
    buildPresetInput(
      props.preset?.preset_id ?? null,
      name.value,
      mode.value,
      layout.value,
      panelSlots.value,
      soloSlots.value,
    ),
  );
}
</script>

<template>
  <div
    class="flex flex-col gap-3 rounded border border-sky-200 bg-sky-50/50 p-3 text-xs text-slate-700"
  >
    <p class="text-xs font-medium text-slate-900">
      {{
        preset === null
          ? t("workspacePresets.formNew")
          : t("workspacePresets.formEdit", { id: preset.preset_id })
      }}
    </p>
    <div class="flex flex-wrap items-center gap-3">
      <label class="flex items-center gap-1.5">
        <span>{{ t("workspacePresets.name") }}</span>
        <input
          v-model="name"
          class="w-48 rounded border border-slate-300 bg-white px-2 py-1 text-xs text-slate-900"
          :placeholder="t('workspacePresets.namePlaceholder')"
        />
      </label>
      <label class="flex items-center gap-1.5">
        <span>{{ t("workspacePresets.mode") }}</span>
        <select v-model="mode" class="rounded border border-slate-300 bg-white px-2 py-1 text-xs">
          <option value="dock">{{ t("workspacePresets.modeDockOption") }}</option>
          <option value="solo">{{ t("workspacePresets.modeSoloOption") }}</option>
        </select>
      </label>
      <label class="flex items-center gap-1.5">
        <span>{{ t("workspacePresets.layout") }}</span>
        <select
          v-model="layout"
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
        v-for="(slot, index) in panelSlots"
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
            :disabled="usedElsewhere(plugin.plugin_id, index, null, panelSlots, soloSlots)"
          >
            {{ t("workspacePresets.pluginOption", { title: plugin.title, id: plugin.plugin_id }) }}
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
      <p v-if="soloSlots.length === 0" class="text-[11px] text-slate-500">
        {{ t("workspacePresets.noSolo") }}
      </p>
      <div
        v-for="(solo, index) in soloSlots"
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
            :disabled="usedElsewhere(plugin.plugin_id, null, index, panelSlots, soloSlots)"
          >
            {{ t("workspacePresets.pluginOption", { title: plugin.title, id: plugin.plugin_id }) }}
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
        @click="emit('cancel')"
      >
        {{ t("workspacePresets.cancel") }}
      </button>
    </div>
  </div>
</template>
