<script setup lang="ts">
// 插件配置表单：按宿主下发的扁平 schema 渲染字段，变更交给父级保存。
// 支持布尔开关、枚举下拉、数组（items.enum 多选 / 标量多值）与 minItems/maxItems 校验。

import { computed, ref } from "vue";
import { useI18n } from "vue-i18n";
import type { PluginConfig } from "@cogx/shared/types/PluginConfig";
import type { JsonValue } from "@cogx/shared/types/serde_json/JsonValue";
import { Card, CardContent } from "@src/components/ui/card";
import { Checkbox } from "@src/components/ui/checkbox";
import { Input } from "@src/components/ui/input";
import { Label } from "@src/components/ui/label";
import {
  Select,
  SelectContent,
  SelectItem,
  SelectTrigger,
  SelectValue,
} from "@src/components/ui/select";
import { Switch } from "@src/components/ui/switch";

interface ConfigField {
  key: string;
  title: string;
  description: string;
  type: string;
  options: JsonValue[];
  items: { [key: string]: JsonValue } | null;
  minItems: number | null;
  maxItems: number | null;
}

const props = defineProps<{
  config: PluginConfig | undefined;
  schema: JsonValue | undefined;
  configurable: boolean;
  busy?: boolean;
}>();

const emit = defineEmits<{
  save: [key: string, value: JsonValue];
}>();

const { t } = useI18n();
const errorText = ref<string | null>(null);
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
    const rawItems = definition["items"];
    const items =
      typeof rawItems === "object" && rawItems !== null && !Array.isArray(rawItems)
        ? (rawItems as { [key: string]: JsonValue })
        : null;
    const minItems = typeof definition["minItems"] === "number" ? definition["minItems"] : null;
    const maxItems = typeof definition["maxItems"] === "number" ? definition["maxItems"] : null;
    result.push({ key, title, description, type, options, items, minItems, maxItems });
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

function arrayValue(key: string): JsonValue[] {
  const value = configValue(key);
  if (Array.isArray(value)) {
    return value;
  }
  return [];
}

function enumOptions(field: ConfigField): JsonValue[] {
  if (field.options.length > 0) {
    return field.options;
  }
  return ["", "true", "false"];
}

function itemEnumOptions(field: ConfigField): JsonValue[] {
  const raw = field.items?.["enum"];
  if (Array.isArray(raw)) {
    return raw;
  }
  return [];
}

function scalarArrayText(key: string): string {
  return arrayValue(key)
    .map((item) => (typeof item === "string" ? item : JSON.stringify(item)))
    .join(", ");
}

function includesOption(list: JsonValue[], option: JsonValue): boolean {
  return list.some((item) => JSON.stringify(item) === JSON.stringify(option));
}

function validateCountLimit(field: ConfigField, count: number): string | null {
  if (field.minItems !== null && count < field.minItems) {
    return t("workspacePlugins.configMinItems", { field: field.title, min: field.minItems });
  }
  if (field.maxItems !== null && count > field.maxItems) {
    return t("workspacePlugins.configMaxItems", { field: field.title, max: field.maxItems });
  }
  return null;
}

// 字段变更统一交给父级做 API 保存与状态刷新。
function saveValue(key: string, value: JsonValue): void {
  errorText.value = null;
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
  for (const option of enumOptions(field)) {
    if (String(option) === raw) {
      selected = option;
      break;
    }
  }
  saveValue(field.key, selected);
}

function toggleEnumArrayItem(field: ConfigField, option: JsonValue, checked: boolean): void {
  const current = arrayValue(field.key);
  let next = current.filter((item) => JSON.stringify(item) !== JSON.stringify(option));
  if (checked) {
    next = [...next, option];
  }
  const error = validateCountLimit(field, next.length);
  if (error !== null) {
    errorText.value = error;
    return;
  }
  saveValue(field.key, next);
}

function onScalarArrayChange(field: ConfigField, raw: string): void {
  const parts = raw
    .split(",")
    .map((part) => part.trim())
    .filter((part) => part.length > 0);
  const error = validateCountLimit(field, parts.length);
  if (error !== null) {
    errorText.value = error;
    return;
  }
  const itemType = typeof field.items?.["type"] === "string" ? field.items["type"] : "string";
  let next: JsonValue[] = parts;
  if (itemType === "number" || itemType === "integer") {
    const numbers: number[] = [];
    for (const part of parts) {
      const parsed = Number(part);
      if (!Number.isFinite(parsed)) {
        errorText.value = t("workspacePlugins.configArrayNumber", { field: field.title });
        return;
      }
      numbers.push(itemType === "integer" ? Math.trunc(parsed) : parsed);
    }
    next = numbers;
  } else if (itemType === "boolean") {
    next = parts.map((part) => part === "true");
  }
  saveValue(field.key, next);
}

function countHint(field: ConfigField): string {
  if (field.minItems === null && field.maxItems === null) {
    return "";
  }
  const min = field.minItems ?? 0;
  const max = field.maxItems;
  if (max === null) {
    return t("workspacePlugins.configItemsMin", { min });
  }
  return t("workspacePlugins.configItemsRange", { min, max });
}
</script>

<template>
  <Card bem="cogx-plugin-config-form" class="gap-0 bg-muted/30 py-4" data-plugin-section="config">
    <CardContent class="flex flex-col gap-3 px-4">
      <p class="cogx-plugin-config-form__title text-sm font-medium text-foreground">
        {{ t("workspacePlugins.configTitle") }}
      </p>
      <p v-if="!configurable" class="cogx-plugin-config-form__empty text-sm text-muted-foreground">
        {{ t("workspacePlugins.noConfig") }}
      </p>
      <p v-if="errorText !== null" class="cogx-plugin-config-form__error text-xs text-destructive">
        {{ errorText }}
      </p>
      <div
        v-for="field in fields"
        :key="field.key"
        class="cogx-plugin-config-form__field flex flex-col gap-1.5"
      >
        <div class="cogx-plugin-config-form__field-header flex flex-wrap items-center gap-2">
          <Label class="text-sm text-foreground">{{ field.title }}</Label>
          <Switch
            v-if="field.type === 'boolean'"
            :model-value="booleanValue(field.key)"
            :disabled="busy"
            @update:model-value="onBooleanChange(field.key, $event === true)"
          />
          <span
            v-if="countHint(field).length > 0"
            class="cogx-plugin-config-form__count-hint text-xs text-muted-foreground"
          >
            {{ countHint(field) }}
          </span>
        </div>
        <p
          v-if="field.description.length > 0"
          class="cogx-plugin-config-form__field-description text-xs text-muted-foreground"
        >
          {{ field.description }}
        </p>
        <template v-if="field.type !== 'boolean'">
          <template v-if="field.type === 'array'">
            <Card
              v-if="itemEnumOptions(field).length > 0"
              bem="cogx-plugin-config-form__enum-options"
              class="flex flex-wrap gap-3 bg-card p-3 shadow-none"
            >
              <div
                v-for="option in itemEnumOptions(field)"
                :key="String(option)"
                class="cogx-plugin-config-form__enum-option flex items-center gap-2"
              >
                <Checkbox
                  :id="`cogx-config-${field.key}-${String(option)}`"
                  :model-value="includesOption(arrayValue(field.key), option)"
                  :disabled="busy"
                  @update:model-value="toggleEnumArrayItem(field, option, $event === true)"
                />
                <Label
                  :for="`cogx-config-${field.key}-${String(option)}`"
                  class="cursor-pointer text-sm font-normal"
                >
                  {{ String(option) }}
                </Label>
              </div>
            </Card>
            <Input
              v-else
              :model-value="scalarArrayText(field.key)"
              :placeholder="t('workspacePlugins.configArraySeparator')"
              :disabled="busy"
              @change="onScalarArrayChange(field, ($event.target as HTMLInputElement).value)"
            />
          </template>
          <Select
            v-else-if="enumOptions(field).length > 0"
            :model-value="stringValue(field.key)"
            :disabled="busy"
            @update:model-value="(value) => onEnumChange(field, String(value))"
          >
            <SelectTrigger class="w-full max-w-xs">
              <SelectValue />
            </SelectTrigger>
            <SelectContent>
              <SelectItem
                v-for="option in enumOptions(field)"
                :key="String(option)"
                :value="String(option)"
              >
                {{ String(option) }}
              </SelectItem>
            </SelectContent>
          </Select>
          <Input
            v-else-if="field.type === 'number' || field.type === 'integer'"
            type="number"
            class="w-44"
            :model-value="numberValue(field.key)"
            :disabled="busy"
            @change="onNumberChange(field, ($event.target as HTMLInputElement).value)"
          />
          <Input
            v-else
            :model-value="stringValue(field.key)"
            :disabled="busy"
            @change="onStringChange(field.key, ($event.target as HTMLInputElement).value)"
          />
        </template>
      </div>
    </CardContent>
  </Card>
</template>
