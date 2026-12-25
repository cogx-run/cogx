<script setup lang="ts">
// 主题定时切换编辑器：只负责编辑时间表并交给宿主保存，不在前端计时或做存储。

import { ref, watch } from "vue";
import { useI18n } from "vue-i18n";
import type { ThemeScheduleConfig } from "@cogx/shared/types/ThemeScheduleConfig";
import type { ThemeScheduleRule } from "@cogx/shared/types/ThemeScheduleRule";
import type { ThemeView } from "@cogx/shared/types/ThemeView";
import { errorMessage } from "@cogx/ui-api";
import { Button } from "@src/components/ui/button";
import { Input } from "@src/components/ui/input";
import {
  Select,
  SelectContent,
  SelectItem,
  SelectTrigger,
  SelectValue,
} from "@src/components/ui/select";
import { Switch } from "@src/components/ui/switch";

const props = defineProps<{
  schedule: ThemeScheduleConfig;
  themes: ThemeView[];
  submit: (schedule: ThemeScheduleConfig) => Promise<void>;
}>();

const { t } = useI18n();
const enabled = ref(false);
const rules = ref<ThemeScheduleRule[]>([]);
const notice = ref<string | null>(null);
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
    notice.value = t("appearance.scheduleSaved");
  } catch (error) {
    notice.value = errorMessage(error);
  } finally {
    busy.value = false;
  }
}

watch(() => props.schedule, copyFromProps, { immediate: true, deep: true });
</script>

<template>
  <div class="flex flex-col gap-3">
    <div class="flex flex-wrap items-center justify-between gap-2">
      <h3 class="text-sm font-medium text-foreground">{{ t("appearance.scheduleTitle") }}</h3>
      <div class="flex items-center gap-2">
        <span class="text-xs text-muted-foreground">{{ t("appearance.scheduleEnable") }}</span>
        <Switch v-model="enabled" :disabled="busy" />
      </div>
    </div>
    <div
      v-for="(rule, index) in rules"
      :key="index"
      class="flex flex-wrap items-center gap-2 rounded-lg border border-border p-2"
    >
      <Input
        v-model="rule.start"
        type="time"
        class="h-8 w-32"
        :aria-label="t('appearance.scheduleStart')"
      />
      <span class="text-xs text-muted-foreground">-</span>
      <Input
        v-model="rule.end"
        type="time"
        class="h-8 w-32"
        :aria-label="t('appearance.scheduleEnd')"
      />
      <Select v-model="rule.theme">
        <SelectTrigger class="h-8 min-w-0 flex-1">
          <SelectValue />
        </SelectTrigger>
        <SelectContent>
          <SelectItem value="">{{ t("appearance.noTheme") }}</SelectItem>
          <SelectItem v-for="theme in themes" :key="theme.theme_id" :value="theme.theme_id">
            {{ theme.title }}
          </SelectItem>
        </SelectContent>
      </Select>
      <Button variant="destructive" size="sm" :disabled="busy" @click="removeRule(index)">
        {{ t("appearance.scheduleRemove") }}
      </Button>
    </div>
    <div class="flex flex-wrap items-center gap-2">
      <Button variant="outline" size="sm" :disabled="busy" @click="addRule">
        {{ t("appearance.scheduleAdd") }}
      </Button>
      <Button size="sm" :disabled="busy" @click="save">
        {{ t("appearance.scheduleSave") }}
      </Button>
      <span v-if="notice !== null" class="text-xs text-muted-foreground">{{ notice }}</span>
    </div>
  </div>
</template>
