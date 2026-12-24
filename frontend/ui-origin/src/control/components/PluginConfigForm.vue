<script setup lang="ts">
// 插件配置表单：按宿主下发的扁平 schema 渲染字段，变更交给父级保存。

import { computed } from "vue";
import { useI18n } from "vue-i18n";
import type { PluginConfig } from "@cogx/shared/types/PluginConfig";
import type { JsonValue } from "@cogx/shared/types/serde_json/JsonValue";

interface ConfigField {
  key: string;
  title: string;
  description: string;
  type: string;
  options: JsonValue[];
}

const props = defineProps<{
  config: PluginConfig | undefined;
  schema: JsonValue | undefined;
  configurable: boolean;
}>();

const emit = defineEmits<{
  save: [key: string, value: JsonValue];
}>();

const { t } = useI18n();
const fields = computed(() => parseSchema(props.schema));

// 解析 meta.config 的扁平 schema 为可渲染字段列表。
function parseSchema(schema: JsonValue | undefined): ConfigField[] {
  if (typeof schema !== "object" || schema === null || Array.isArray(schema)) {
    return [];
  }
  const result: ConfigField[] = [];
  for (const [key, raw] of Object.entries(schema as { [key: string]: JsonValue })) {
    if (typeof raw !== "object" || raw === null || Array.isArray(raw)) {
      continue;
    }
    const definition = raw as { [key: string]: JsonValue };
    const type = typeof definition["type"] === "string" ? definition["type"] : "string";
    const title =
      typeof definition["title"] === "string" && definition["title"].length > 0
        ? definition["title"]
        : key;
    const description =
      typeof definition["description"] === "string" ? definition["description"] : "";
    const options = Array.isArray(definition["enum"]) ? (definition["enum"] as JsonValue[]) : [];
    result.push({ key, title, description, type, options });
  }
  return result;
}

function configValue(key: string): JsonValue | undefined {
  if (props.config === undefined) {
    return undefined;
  }
  return props.config[key];
}

function stringValue(key: string): string {
  const value = configValue(key);
  if (typeof value === "string") {
    return value;
  }
  if (value === null || value === undefined) {
    return "";
  }
  return String(value);
}

function numberValue(key: string): number | string {
  const value = configValue(key);
  if (typeof value === "number") {
    return value;
  }
  return "";
}

function booleanValue(key: string): boolean {
  return configValue(key) === true;
}

// 字段变更统一交给父级做 API 保存与状态刷新。
function saveValue(key: string, value: JsonValue): void {
  emit("save", key, value);
}

function onStringChange(key: string, raw: string): void {
  saveValue(key, raw);
}

function onNumberChange(field: ConfigField, raw: string): void {
  const trimmed = raw.trim();
  if (trimmed.length === 0) {
    return;
  }
  const parsed = Number(trimmed);
  if (!Number.isFinite(parsed)) {
    return;
  }
  const value = field.type === "integer" ? Math.trunc(parsed) : parsed;
  saveValue(field.key, value);
}

function onBooleanChange(key: string, checked: boolean): void {
  saveValue(key, checked);
}

function onEnumChange(field: ConfigField, raw: string): void {
  let selected: JsonValue = raw;
  for (const option of field.options) {
    if (String(option) === raw) {
      selected = option;
      break;
    }
  }
  saveValue(field.key, selected);
}

function enumOptions(field: ConfigField): string[] {
  if (field.options.length > 0) {
    return field.options.map((item) => String(item));
  }
  return ["", "true", "false"];
}
</script>

<template>
  <div
    class="flex flex-col gap-2 rounded border border-slate-200 bg-white p-3"
    data-plugin-section="config"
  >
    <p class="text-[11px] font-medium text-slate-700">
      {{ t("workspacePlugins.configTitle") }}
    </p>
    <p v-if="!configurable" class="text-[11px] text-slate-500">
      {{ t("workspacePlugins.noConfig") }}
    </p>
    <div v-for="field in fields" :key="field.key" class="flex flex-col gap-0.5">
      <label class="text-[11px] text-slate-700">{{ field.title }}</label>
      <p v-if="field.description.length > 0" class="text-[10px] text-slate-500">
        {{ field.description }}
      </p>
      <input
        v-if="field.type === 'boolean'"
        type="checkbox"
        :checked="booleanValue(field.key)"
        @change="onBooleanChange(field.key, ($event.target as HTMLInputElement).checked)"
      />
      <select
        v-else-if="field.options.length > 0"
        class="rounded border border-slate-300 bg-white px-2 py-1 text-xs text-slate-900"
        :value="stringValue(field.key)"
        @change="onEnumChange(field, ($event.target as HTMLSelectElement).value)"
      >
        <option v-for="option in enumOptions(field)" :key="option" :value="option">
          {{ option }}
        </option>
      </select>
      <input
        v-else-if="field.type === 'number' || field.type === 'integer'"
        type="number"
        class="w-40 rounded border border-slate-300 bg-white px-2 py-1 text-xs text-slate-900"
        :value="numberValue(field.key)"
        @change="onNumberChange(field, ($event.target as HTMLInputElement).value)"
      />
      <input
        v-else
        type="text"
        class="rounded border border-slate-300 bg-white px-2 py-1 text-xs text-slate-900"
        :value="stringValue(field.key)"
        @change="onStringChange(field.key, ($event.target as HTMLInputElement).value)"
      />
    </div>
  </div>
</template>
