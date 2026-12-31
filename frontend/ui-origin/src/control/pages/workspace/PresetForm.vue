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
import { Button } from "@src/components/ui/button";
import { Card, CardContent } from "@src/components/ui/card";
import { Input } from "@src/components/ui/input";
import { Label } from "@src/components/ui/label";
import {
  Select,
  SelectContent,
  SelectItem,
  SelectTrigger,
  SelectValue,
} from "@src/components/ui/select";

const props = defineProps<{
  preset: PresetView | null;
  plugins: PluginViewModel[];
  busy?: boolean;
}>();

const emit = defineEmits<{
  save: [input: PresetInput];
  cancel: [];
}>();

const { t } = useI18n();
// SelectItem 不接受空字符串 value；空槽与未选插件用哨兵值展示，提交前映射回 null 或空字符串。
const EMPTY_SLOT_VALUE = "__empty__";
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

function onLayoutChange(value: string): void {
  layout.value = value as PresetLayout;
  syncPanelSlotCount();
}

function onPanelSelect(index: number, value: string): void {
  const next = panelSlots.value.slice();
  next[index] = value === EMPTY_SLOT_VALUE ? null : value;
  panelSlots.value = next;
}

function onSoloSelect(index: number, value: string): void {
  const next = soloSlots.value.slice();
  next[index] = value === EMPTY_SLOT_VALUE ? "" : value;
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
  <Card bem="cogx-preset-form" class="gap-0 py-5 text-sm text-foreground">
    <CardContent class="flex flex-col gap-4 px-5">
      <p class="cogx-preset-form__title text-sm font-medium text-foreground">
        {{
          preset === null
            ? t("workspacePresets.formNew")
            : t("workspacePresets.formEdit", { id: preset.preset_id })
        }}
      </p>
      <div class="cogx-preset-form__fields flex flex-wrap items-end gap-4">
        <div class="cogx-preset-form__field flex flex-col gap-1.5">
          <Label for="cogx-preset-name">{{ t("workspacePresets.name") }}</Label>
          <Input
            id="cogx-preset-name"
            v-model="name"
            class="w-56"
            :placeholder="t('workspacePresets.namePlaceholder')"
          />
        </div>
        <div class="cogx-preset-form__field flex flex-col gap-1.5">
          <Label>{{ t("workspacePresets.mode") }}</Label>
          <Select v-model="mode">
            <SelectTrigger class="w-44">
              <SelectValue />
            </SelectTrigger>
            <SelectContent>
              <SelectItem value="dock">{{ t("workspacePresets.modeDockOption") }}</SelectItem>
              <SelectItem value="solo">{{ t("workspacePresets.modeSoloOption") }}</SelectItem>
            </SelectContent>
          </Select>
        </div>
        <div class="cogx-preset-form__field flex flex-col gap-1.5">
          <Label>{{ t("workspacePresets.layout") }}</Label>
          <Select
            :model-value="layout"
            @update:model-value="(value) => onLayoutChange(String(value))"
          >
            <SelectTrigger class="w-44">
              <SelectValue />
            </SelectTrigger>
            <SelectContent>
              <SelectItem v-for="option in layoutOptions" :key="option.value" :value="option.value">
                {{ option.label }}
              </SelectItem>
            </SelectContent>
          </Select>
        </div>
      </div>
      <div class="cogx-preset-form__panel-slots flex flex-col gap-2">
        <span class="cogx-preset-form__section-title text-sm font-medium text-foreground">{{
          t("workspacePresets.panelSlotsTitle")
        }}</span>
        <div
          v-for="(slot, index) in panelSlots"
          :key="`panel-${index}`"
          class="cogx-preset-form__slot-row flex items-center gap-3"
        >
          <span class="cogx-preset-form__slot-label w-16 shrink-0 text-xs text-muted-foreground">
            {{ t("workspacePresets.slotIndex", { index: index + 1 }) }}
          </span>
          <Select
            :model-value="slot !== null && slot.length > 0 ? slot : EMPTY_SLOT_VALUE"
            @update:model-value="(value) => onPanelSelect(index, String(value))"
          >
            <SelectTrigger class="w-72">
              <SelectValue />
            </SelectTrigger>
            <SelectContent>
              <SelectItem :value="EMPTY_SLOT_VALUE">{{
                t("workspacePresets.emptySlot")
              }}</SelectItem>
              <SelectItem
                v-for="plugin in panelCandidates"
                :key="plugin.plugin_id"
                :value="plugin.plugin_id"
                :disabled="usedElsewhere(plugin.plugin_id, index, null, panelSlots, soloSlots)"
              >
                {{
                  t("workspacePresets.pluginOption", {
                    title: plugin.title,
                    id: plugin.plugin_name,
                  })
                }}
              </SelectItem>
            </SelectContent>
          </Select>
        </div>
      </div>
      <div class="cogx-preset-form__solo-slots flex flex-col gap-2">
        <div class="cogx-preset-form__solo-header flex items-center gap-3">
          <span class="cogx-preset-form__section-title text-sm font-medium text-foreground">{{
            t("workspacePresets.soloSlotsTitle")
          }}</span>
          <Button
            variant="outline"
            size="sm"
            bem="cogx-preset-form__add-solo-button"
            @click="addSoloSlot"
          >
            {{ t("workspacePresets.addSolo") }}
          </Button>
        </div>
        <p
          v-if="soloSlots.length === 0"
          class="cogx-preset-form__solo-empty text-xs text-muted-foreground"
        >
          {{ t("workspacePresets.noSolo") }}
        </p>
        <div
          v-for="(solo, index) in soloSlots"
          :key="`solo-${index}`"
          class="cogx-preset-form__slot-row flex items-center gap-3"
        >
          <span class="cogx-preset-form__slot-label w-16 shrink-0 text-xs text-muted-foreground">
            Solo {{ index + 1 }}
          </span>
          <Select
            :model-value="solo.length > 0 ? solo : EMPTY_SLOT_VALUE"
            @update:model-value="(value) => onSoloSelect(index, String(value))"
          >
            <SelectTrigger class="w-72">
              <SelectValue />
            </SelectTrigger>
            <SelectContent>
              <SelectItem :value="EMPTY_SLOT_VALUE">{{
                t("workspacePresets.selectPlugin")
              }}</SelectItem>
              <SelectItem
                v-for="plugin in soloCandidates"
                :key="plugin.plugin_id"
                :value="plugin.plugin_id"
                :disabled="usedElsewhere(plugin.plugin_id, null, index, panelSlots, soloSlots)"
              >
                {{
                  t("workspacePresets.pluginOption", {
                    title: plugin.title,
                    id: plugin.plugin_name,
                  })
                }}
              </SelectItem>
            </SelectContent>
          </Select>
          <Button
            variant="destructive"
            size="sm"
            bem="cogx-preset-form__remove-solo-button"
            @click="removeSoloSlot(index)"
          >
            {{ t("workspacePresets.remove") }}
          </Button>
        </div>
      </div>
      <div class="cogx-preset-form__actions flex flex-wrap items-center gap-2">
        <Button bem="cogx-preset-form__save-button" :loading="busy" @click="save">
          {{ t("workspacePresets.savePreset") }}
        </Button>
        <Button
          variant="outline"
          bem="cogx-preset-form__cancel-button"
          :disabled="busy"
          @click="emit('cancel')"
        >
          {{ t("workspacePresets.cancel") }}
        </Button>
      </div>
    </CardContent>
  </Card>
</template>
