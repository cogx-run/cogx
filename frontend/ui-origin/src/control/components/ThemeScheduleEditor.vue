<script setup lang="ts">
// 主题定时切换编辑器：只负责编辑时间表并交给宿主保存，不在前端计时或做存储。

import { ref, watch } from "vue";
import { useI18n } from "vue-i18n";
import type { ThemeScheduleConfig } from "@cogx/shared/types/ThemeScheduleConfig";
import type { ThemeScheduleRule } from "@cogx/shared/types/ThemeScheduleRule";
import type { ThemeView } from "@cogx/shared/types/ThemeView";
import { errorMessage } from "@cogx/ui-api";
import { useToastNotice } from "@src/control/composables/useToastNotice";
import { Button } from "@src/components/ui/button";
import { Input } from "@src/components/ui/input";
import { Item } from "@src/components/ui/item";
import {
  Select,
  SelectContent,
  SelectItem,
  SelectTrigger,
  SelectValue,
} from "@src/components/ui/select";
import { Checkbox } from "@src/components/ui/checkbox";

const props = defineProps<{
  schedule: ThemeScheduleConfig;
  themes: ThemeView[];
  submit: (schedule: ThemeScheduleConfig) => Promise<void>;
}>();

const { t } = useI18n();
// SelectItem 不接受空字符串 value；无主题用哨兵值，保存前再映射回空字符串。
const NO_THEME_VALUE = "__none__";
const enabled = ref(false);
const rules = ref<ThemeScheduleRule[]>([]);
const notice = useToastNotice();
const busy = ref(false);

function copyFromProps(): void {
  enabled.value = props.schedule.enabled;
  rules.value = props.schedule.rules.map((rule) => ({ ...rule }));
}

function addRule(): void {
  rules.value.push({ start: "08:00", end: "18:00", theme: "" });
}

function removeRule(index: number): void {
  rules.value.splice(index, 1);
}

async function save(): Promise<void> {
  if (busy.value) {
    return;
  }
  busy.value = true;
  notice.value = null;
  try {
    await props.submit({
      enabled: enabled.value,
      rules: rules.value.map((rule) => ({ ...rule })),
    });
  } catch (error) {
    notice.value = errorMessage(error);
  } finally {
    busy.value = false;
  }
}

watch(() => props.schedule, copyFromProps, { immediate: true, deep: true });
</script>

<template>
  <div class="cogx-theme-schedule-editor flex flex-col gap-3">
    <div
      class="cogx-theme-schedule-editor__header flex flex-wrap items-center justify-between gap-2"
    >
      <h3 class="cogx-theme-schedule-editor__title text-sm font-medium text-foreground">
        {{ t("appearance.scheduleTitle") }}
      </h3>
      <div class="cogx-theme-schedule-editor__enable flex items-center gap-2">
        <span class="cogx-theme-schedule-editor__enable-label text-xs text-muted-foreground">{{
          t("appearance.scheduleEnable")
        }}</span>
        <Checkbox
          id="cogx-theme-schedule-enabled"
          :model-value="enabled"
          :disabled="busy"
          @update:model-value="enabled = $event === true"
        />
      </div>
    </div>
    <Item
      v-for="(rule, index) in rules"
      :key="index"
      bem="cogx-theme-schedule-editor__rule"
      variant="outline"
      size="sm"
      class="flex-wrap gap-2"
    >
      <Input
        v-model="rule.start"
        type="time"
        class="h-7 w-28 shrink-0 px-2 text-xs"
        :aria-label="t('appearance.scheduleStart')"
      />
      <span class="cogx-theme-schedule-editor__separator text-xs text-muted-foreground">-</span>
      <Input
        v-model="rule.end"
        type="time"
        class="h-7 w-28 shrink-0 px-2 text-xs"
        :aria-label="t('appearance.scheduleEnd')"
      />
      <Select
        :model-value="rule.theme.length > 0 ? rule.theme : NO_THEME_VALUE"
        @update:model-value="
          (value) => {
            rule.theme = String(value) === NO_THEME_VALUE ? '' : String(value);
          }
        "
      >
        <SelectTrigger class="h-7 max-w-48 min-w-28 flex-1 text-xs">
          <SelectValue />
        </SelectTrigger>
        <SelectContent>
          <SelectItem :value="NO_THEME_VALUE">{{ t("appearance.noTheme") }}</SelectItem>
          <SelectItem v-for="theme in themes" :key="theme.theme_id" :value="theme.theme_id">
            {{ theme.title }}
          </SelectItem>
        </SelectContent>
      </Select>
      <Button
        variant="destructive"
        size="xs"
        bem="cogx-theme-schedule-editor__remove-button"
        :disabled="busy"
        @click="removeRule(index)"
      >
        {{ t("appearance.scheduleRemove") }}
      </Button>
    </Item>
    <div class="cogx-theme-schedule-editor__actions flex flex-wrap items-center gap-2">
      <Button
        variant="outline"
        size="sm"
        bem="cogx-theme-schedule-editor__add-button"
        :disabled="busy"
        @click="addRule"
      >
        {{ t("appearance.scheduleAdd") }}
      </Button>
      <Button size="sm" bem="cogx-theme-schedule-editor__save-button" :loading="busy" @click="save">
        {{ t("appearance.scheduleSave") }}
      </Button>
    </div>
  </div>
</template>
