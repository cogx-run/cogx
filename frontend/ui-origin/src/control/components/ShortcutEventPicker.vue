<script setup lang="ts">
// 快捷键事件多选下拉：按分组列出当前作用域的可绑定事件，选中项显示为摘要；值变化通过 v-model 回传。
import { SHORTCUT_PLUGIN_EVENT_PREFIX } from "@cogx/shared/types/events";
import { formatAccelerator } from "@cogx/shared/accelerator";
import type { ShortcutEventView } from "@cogx/shared/types/ShortcutEventView";
import { Button } from "@src/components/ui/button";
import { Checkbox } from "@src/components/ui/checkbox";
import { pluginShortName } from "@src/ui/display-name";
import { computed, onBeforeUnmount, onMounted, ref } from "vue";
import { useI18n } from "vue-i18n";

const props = defineProps<{
  events: ShortcutEventView[];
  modelValue: string[];
  placeholder: string;
  disabled?: boolean;
}>();

const emit = defineEmits<{ "update:modelValue": [value: string[]] }>();

const { t } = useI18n();
const open = ref(false);
const root = ref<HTMLElement | null>(null);

// 事件标题：宿主与工作区事件按 id 查字典，插件事件直接用声明标题。
function eventLabel(event: ShortcutEventView): string {
  if (event.plugin_id !== null) {
    return event.title;
  }
  return t(`shortcuts.events.${event.id.replaceAll(".", "_")}`, event.title);
}

// 不可用事件的展示文本：只显示插件短名，不把完整插件标识暴露到界面。
function unavailableLabel(id: string): string {
  if (!id.startsWith(SHORTCUT_PLUGIN_EVENT_PREFIX)) {
    return id;
  }
  const rest = id.slice(SHORTCUT_PLUGIN_EVENT_PREFIX.length);
  const separator = rest.lastIndexOf(":");
  const pluginId = separator > 0 ? rest.slice(0, separator) : rest;
  return pluginShortName(pluginId);
}

// 事件分组标题。
function groupLabel(group: string): string {
  if (group === "host") {
    return t("shortcuts.eventGroupHost");
  }
  if (group === "workspace") {
    return t("shortcuts.eventGroupWorkspace");
  }
  return t("shortcuts.eventGroupPlugin");
}

// 选中摘要：按当前顺序拼接标题；未知 id 原样保留提示。
const summary = computed(() => {
  if (props.modelValue.length === 0) {
    return props.placeholder;
  }
  const labels = props.modelValue.map((id) => {
    const found = props.events.find((event) => event.id === id);
    return found === undefined
      ? t("shortcuts.unavailableEvent", { id: unavailableLabel(id) })
      : eventLabel(found);
  });
  return labels.join(" / ");
});

// 当前选中但不在目录中的事件（插件未加载或已卸载），允许用户取消勾选。
const missingSelected = computed(() =>
  props.modelValue.filter((id) => !props.events.some((event) => event.id === id)),
);

// 分组顺序稳定：host → workspace → plugin。
const grouped = computed(() => {
  const order = ["host", "workspace", "plugin"];
  const groups: Array<{ id: string; label: string; items: ShortcutEventView[] }> = [];
  for (const id of order) {
    const items = props.events.filter((event) => event.group === id);
    if (items.length > 0) {
      groups.push({ id, label: groupLabel(id), items });
    }
  }
  return groups;
});

function toggle(id: string, checked: boolean): void {
  if (props.disabled) {
    return;
  }
  const next = checked
    ? [...props.modelValue.filter((item) => item !== id), id]
    : props.modelValue.filter((item) => item !== id);
  emit("update:modelValue", next);
}

function onDocumentClick(event: MouseEvent): void {
  if (!open.value || root.value === null) {
    return;
  }
  if (!root.value.contains(event.target as Node)) {
    open.value = false;
  }
}

function onKeydown(event: KeyboardEvent): void {
  if (event.key === "Escape" && open.value) {
    open.value = false;
  }
}

onMounted(() => {
  document.addEventListener("click", onDocumentClick);
  document.addEventListener("keydown", onKeydown);
});

onBeforeUnmount(() => {
  document.removeEventListener("click", onDocumentClick);
  document.removeEventListener("keydown", onKeydown);
});
</script>

<template>
  <div ref="root" class="cogx-shortcut-picker relative min-w-0 flex-1">
    <Button
      type="button"
      variant="outline"
      size="sm"
      bem="cogx-shortcut-picker__trigger"
      class="h-9 w-full justify-between gap-2 px-3 text-left text-xs font-normal"
      :disabled="disabled"
      :aria-expanded="open"
      @click="open = !open"
    >
      <span class="truncate" :class="{ 'text-muted-foreground': modelValue.length === 0 }">
        {{ summary }}
      </span>
      <span class="text-muted-foreground">▾</span>
    </Button>
    <div
      v-if="open"
      class="cogx-shortcut-picker__panel absolute left-0 top-full z-50 mt-1 max-h-72 w-full min-w-72 overflow-y-auto rounded-md border border-border bg-popover p-1 text-popover-foreground shadow-md"
    >
      <p
        v-if="grouped.length === 0 && missingSelected.length === 0"
        class="px-2 py-3 text-xs text-muted-foreground"
      >
        {{ t("shortcuts.noEvents") }}
      </p>
      <div v-for="group in grouped" :key="group.id" class="cogx-shortcut-picker__group py-1">
        <p class="px-2 py-1 text-[11px] font-medium text-muted-foreground">{{ group.label }}</p>
        <div
          v-for="event in group.items"
          :key="event.id"
          class="cogx-shortcut-picker__item flex cursor-pointer items-start gap-2 rounded px-2 py-1.5 text-xs hover:bg-accent"
          @click="toggle(event.id, !modelValue.includes(event.id))"
        >
          <span class="mt-0.5" @click.stop>
            <Checkbox
              :model-value="modelValue.includes(event.id)"
              :disabled="disabled"
              @update:model-value="toggle(event.id, $event === true)"
            />
          </span>
          <span class="min-w-0 flex-1">
            <span class="block truncate text-foreground">{{ eventLabel(event) }}</span>
            <span class="block truncate text-[11px] text-muted-foreground">
              {{ event.plugin_name ?? event.description }}
            </span>
          </span>
          <span
            v-if="event.recommended !== null"
            class="shrink-0 text-[10px] text-muted-foreground"
          >
            {{ formatAccelerator(event.recommended) }}
          </span>
        </div>
      </div>
      <div v-if="missingSelected.length > 0" class="cogx-shortcut-picker__group py-1">
        <p class="px-2 py-1 text-[11px] font-medium text-muted-foreground">
          {{ t("shortcuts.eventGroupPlugin") }}
        </p>
        <div
          v-for="id in missingSelected"
          :key="id"
          class="cogx-shortcut-picker__item flex cursor-pointer items-start gap-2 rounded px-2 py-1.5 text-xs hover:bg-accent"
          @click="toggle(id, false)"
        >
          <span class="mt-0.5" @click.stop>
            <Checkbox
              :model-value="true"
              :disabled="disabled"
              @update:model-value="toggle(id, $event === true)"
            />
          </span>
          <span class="min-w-0 flex-1 truncate text-muted-foreground">
            {{ t("shortcuts.unavailableEvent", { id: unavailableLabel(id) }) }}
          </span>
        </div>
      </div>
    </div>
  </div>
</template>
