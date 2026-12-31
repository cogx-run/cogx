<script setup lang="ts">
// 全局管理 → 界面 → 快捷键管理：编辑全局与应用内快捷键绑定行，录制组合键并保存生效。
import { computed, onBeforeUnmount, onMounted, ref } from "vue";
import { useI18n } from "vue-i18n";
import type { ShortcutBinding } from "@cogx/shared/types/ShortcutBinding";
import type { ShortcutEventView } from "@cogx/shared/types/ShortcutEventView";
import type { ShortcutListResult } from "@cogx/shared/types/ShortcutListResult";
import { errorMessage } from "@cogx/ui-api";
import { acceleratorFromEvent, formatAccelerator, isMacPlatform } from "@cogx/shared/accelerator";
import { useControlStore } from "@src/control/context";
import { useToastNotice } from "@src/control/composables/useToastNotice";
import { Button } from "@src/components/ui/button";
import PageShell from "@src/components/common/PageShell.vue";
import SectionCard from "@src/components/common/SectionCard.vue";
import ShortcutEventPicker from "@src/control/components/ShortcutEventPicker.vue";

type ScopeKey = "global" | "in_app";

interface RecordingTarget {
  scope: ScopeKey;
  index: number;
}

const { t } = useI18n();
const store = useControlStore();
const { api } = store.client;
const notice = useToastNotice();

const result = ref<ShortcutListResult | null>(null);
const draftGlobal = ref<ShortcutBinding[]>([]);
const draftInApp = ref<ShortcutBinding[]>([]);
const loading = ref(true);
const saving = ref(false);
const recording = ref<RecordingTarget | null>(null);

const globalEvents = computed<ShortcutEventView[]>(
  () => result.value?.events.filter((event) => event.scope === "global") ?? [],
);
const inAppEvents = computed<ShortcutEventView[]>(
  () => result.value?.events.filter((event) => event.scope === "in_app") ?? [],
);

// 冲突状态：按组合键索引，reason 为 occupied / unsupported。
const conflictByAccelerator = computed(() => {
  const map = new Map<string, string>();
  for (const conflict of result.value?.conflicts ?? []) {
    map.set(conflict.accelerator, conflict.reason);
  }
  return map;
});

// 把宿主返回结果同步到页面草稿。
function apply(next: ShortcutListResult): void {
  result.value = next;
  draftGlobal.value = next.global.map((row) => ({ ...row, events: [...row.events] }));
  draftInApp.value = next.in_app.map((row) => ({ ...row, events: [...row.events] }));
}

async function load(): Promise<void> {
  loading.value = true;
  try {
    apply(await api.shortcut.list());
  } catch (error) {
    notice.value = errorMessage(error);
  } finally {
    loading.value = false;
  }
}

// 当前作用域的草稿行数组。
function rowsOf(scope: ScopeKey): ShortcutBinding[] {
  return scope === "global" ? draftGlobal.value : draftInApp.value;
}

function addRow(scope: ScopeKey): void {
  rowsOf(scope).push({ accelerator: "", events: [], enabled: true });
}

function removeRow(scope: ScopeKey, index: number): void {
  rowsOf(scope).splice(index, 1);
  if (recording.value?.scope === scope && recording.value.index === index) {
    recording.value = null;
  }
}

function setEvents(scope: ScopeKey, index: number, events: string[]): void {
  const row = rowsOf(scope)[index];
  if (row !== undefined) {
    row.events = events;
  }
}

// 事件推荐值：优先展示当前作用域目录中该事件的推荐键。
function recommendedFor(scope: ScopeKey, row: ShortcutBinding): string | null {
  const events = scope === "global" ? globalEvents.value : inAppEvents.value;
  for (const id of row.events) {
    const found = events.find((event) => event.id === id);
    if (found?.recommended != null) {
      return formatAccelerator(found.recommended);
    }
  }
  return null;
}

function isRecording(scope: ScopeKey, index: number): boolean {
  return recording.value?.scope === scope && recording.value.index === index;
}

function startRecording(scope: ScopeKey, index: number): void {
  recording.value = { scope, index };
}

// 录制期间捕获组合键：Esc 取消，Backspace/Delete 清除，其余可识别组合写入当前行。
function onRecordKeydown(event: KeyboardEvent): void {
  const target = recording.value;
  if (target === null) {
    return;
  }
  if (event.key === "Escape") {
    event.preventDefault();
    event.stopPropagation();
    recording.value = null;
    return;
  }
  const row = rowsOf(target.scope)[target.index];
  if (row === undefined) {
    recording.value = null;
    return;
  }
  if (event.key === "Backspace" || event.key === "Delete") {
    event.preventDefault();
    event.stopPropagation();
    row.accelerator = "";
    recording.value = null;
    return;
  }
  const accelerator = acceleratorFromEvent(event, isMacPlatform());
  if (accelerator === null) {
    return;
  }
  event.preventDefault();
  event.stopPropagation();
  row.accelerator = accelerator;
  recording.value = null;
}

async function save(): Promise<void> {
  if (saving.value) {
    return;
  }
  saving.value = true;
  notice.value = null;
  try {
    const next = await api.shortcut.update({
      global: draftGlobal.value,
      in_app: draftInApp.value,
    });
    apply(next);
    notice.value = t("shortcuts.saved");
  } catch (error) {
    notice.value = `${t("shortcuts.saveFailed")}: ${errorMessage(error)}`;
  } finally {
    saving.value = false;
  }
}

async function reset(): Promise<void> {
  if (saving.value) {
    return;
  }
  saving.value = true;
  notice.value = null;
  try {
    apply(await api.shortcut.reset());
    notice.value = t("shortcuts.resetDone");
  } catch (error) {
    notice.value = errorMessage(error);
  } finally {
    saving.value = false;
  }
}

const pushDisposer = store.client.onPush("shortcut.changed", (data) => {
  apply(data);
});

onMounted(() => {
  window.addEventListener("keydown", onRecordKeydown, true);
  void load();
});

onBeforeUnmount(() => {
  window.removeEventListener("keydown", onRecordKeydown, true);
  pushDisposer();
});
</script>

<template>
  <PageShell
    block="cogx-page-global-shortcuts"
    :title="t('shortcuts.title')"
    :description="t('shortcuts.desc')"
  >
    <template #actions>
      <div class="flex items-center gap-2">
        <Button variant="outline" size="sm" :disabled="loading || saving" @click="reset">
          {{ t("shortcuts.reset") }}
        </Button>
        <Button size="sm" :loading="saving" :disabled="loading" @click="save">
          {{ t("shortcuts.save") }}
        </Button>
      </div>
    </template>

    <SectionCard
      block="cogx-page-global-shortcuts__global"
      :title="t('shortcuts.globalTitle')"
      :description="t('shortcuts.globalDesc')"
    >
      <template #actions>
        <Button variant="outline" size="sm" @click="addRow('global')">
          + {{ t("shortcuts.addRow") }}
        </Button>
      </template>
      <p v-if="draftGlobal.length === 0" class="text-xs text-muted-foreground">
        {{ t("shortcuts.empty") }}
      </p>
      <div
        v-for="(row, index) in draftGlobal"
        :key="`global-${index}`"
        class="cogx-shortcut-row flex flex-col gap-1.5"
      >
        <div class="flex items-center gap-2">
          <ShortcutEventPicker
            :events="globalEvents"
            :model-value="row.events"
            :placeholder="t('shortcuts.selectEvents')"
            @update:model-value="setEvents('global', index, $event)"
          />
          <button
            type="button"
            class="cogx-shortcut-row__recorder flex h-9 w-52 shrink-0 items-center justify-center rounded-md border px-2 text-xs"
            :class="
              isRecording('global', index)
                ? 'border-primary bg-primary/10 text-primary'
                : 'border-input bg-background text-foreground hover:bg-accent'
            "
            @click="startRecording('global', index)"
          >
            <span v-if="isRecording('global', index)">{{ t("shortcuts.recording") }}</span>
            <span v-else-if="row.accelerator.length > 0">{{
              formatAccelerator(row.accelerator)
            }}</span>
            <span v-else class="text-muted-foreground">
              {{ recommendedFor("global", row) ?? t("shortcuts.recordShortcut") }}
            </span>
          </button>
          <Button variant="ghost" size="sm" @click="removeRow('global', index)">
            {{ t("shortcuts.removeRow") }}
          </Button>
        </div>
        <p
          v-if="row.accelerator.length > 0 && conflictByAccelerator.has(row.accelerator)"
          class="text-[11px] text-destructive"
        >
          {{
            t(
              `shortcuts.conflict_${conflictByAccelerator.get(row.accelerator)}`,
              t("shortcuts.conflict_occupied"),
            )
          }}
        </p>
      </div>
    </SectionCard>

    <SectionCard
      block="cogx-page-global-shortcuts__in-app"
      :title="t('shortcuts.inAppTitle')"
      :description="t('shortcuts.inAppDesc')"
    >
      <template #actions>
        <Button variant="outline" size="sm" @click="addRow('in_app')">
          + {{ t("shortcuts.addRow") }}
        </Button>
      </template>
      <p v-if="draftInApp.length === 0" class="text-xs text-muted-foreground">
        {{ t("shortcuts.empty") }}
      </p>
      <div
        v-for="(row, index) in draftInApp"
        :key="`in-app-${index}`"
        class="cogx-shortcut-row flex items-center gap-2"
      >
        <ShortcutEventPicker
          :events="inAppEvents"
          :model-value="row.events"
          :placeholder="t('shortcuts.selectEvents')"
          @update:model-value="setEvents('in_app', index, $event)"
        />
        <button
          type="button"
          class="cogx-shortcut-row__recorder flex h-9 w-52 shrink-0 items-center justify-center rounded-md border px-2 text-xs"
          :class="
            isRecording('in_app', index)
              ? 'border-primary bg-primary/10 text-primary'
              : 'border-input bg-background text-foreground hover:bg-accent'
          "
          @click="startRecording('in_app', index)"
        >
          <span v-if="isRecording('in_app', index)">{{ t("shortcuts.recording") }}</span>
          <span v-else-if="row.accelerator.length > 0">{{
            formatAccelerator(row.accelerator)
          }}</span>
          <span v-else class="text-muted-foreground">
            {{ recommendedFor("in_app", row) ?? t("shortcuts.recordShortcut") }}
          </span>
        </button>
        <Button variant="ghost" size="sm" @click="removeRow('in_app', index)">
          {{ t("shortcuts.removeRow") }}
        </Button>
      </div>
    </SectionCard>
  </PageShell>
</template>
