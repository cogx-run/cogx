<script setup lang="ts">
// 全局管理 → 界面 → 快捷键管理：编辑全局与应用内快捷键绑定行，改动即时保存生效；录制弹窗保存后立即写入当前行。
import { setNotice } from "@src/control/toast";
import { computed, onBeforeUnmount, onMounted, ref } from "vue";
import { useI18n } from "vue-i18n";
import type { ShortcutBinding } from "@cogx/shared/types/ShortcutBinding";
import type { ShortcutEventView } from "@cogx/shared/types/ShortcutEventView";
import type { ShortcutListResult } from "@cogx/shared/types/ShortcutListResult";
import { errorMessage } from "@cogx/ui-api";
import { formatAccelerator } from "@cogx/shared/accelerator";
import { useControlStore } from "@src/control/context";
import { Button } from "@src/components/ui/button";
import PageShell from "@src/components/common/PageShell.vue";
import SectionCard from "@src/components/common/SectionCard.vue";
import ShortcutBindingRow from "@src/control/components/ShortcutBindingRow.vue";
import ShortcutRecordDialog from "@src/control/components/ShortcutRecordDialog.vue";

type ScopeKey = "global" | "in_app";

interface RecordingTarget {
  scope: ScopeKey;
  index: number;
}

const { t } = useI18n();
const store = useControlStore();
const { api } = store.client;

const result = ref<ShortcutListResult | null>(null);
const loading = ref(true);
const saving = ref(false);
// 当前正在通过录制弹窗编辑的绑定行；null 表示弹窗关闭。
const recording = ref<RecordingTarget | null>(null);

const globalRows = computed<ShortcutBinding[]>(() => result.value?.global ?? []);
const inAppRows = computed<ShortcutBinding[]>(() => result.value?.in_app ?? []);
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

// 当前录制弹窗对应的绑定行；弹窗关闭或行已删除时为 null。
const recordingRow = computed<ShortcutBinding | null>(() => {
  const target = recording.value;
  if (target === null) {
    return null;
  }
  return rowsOf(target.scope)[target.index] ?? null;
});

// 录制作用域文案：展示在弹窗顶部说明正在编辑全局还是应用内快捷键。
const recordingScopeLabel = computed(() =>
  recording.value?.scope === "in_app" ? t("shortcuts.inAppTitle") : t("shortcuts.globalTitle"),
);

// 录制行已选事件的标题列表，供弹窗展示上下文。
const recordingEventLabels = computed<string[]>(() => {
  const row = recordingRow.value;
  if (row === null || recording.value === null) {
    return [];
  }
  const events = eventsOf(recording.value.scope);
  const labels: string[] = [];
  for (const id of row.events) {
    const found = events.find((event) => event.id === id);
    if (found === undefined) {
      labels.push(t("shortcuts.unavailableEvent", { id }));
    } else {
      labels.push(eventLabel(found));
    }
  }
  return labels;
});

// 把宿主返回结果同步到页面列表。
function apply(next: ShortcutListResult): void {
  result.value = next;
}

async function load(): Promise<void> {
  loading.value = true;
  try {
    apply(await api.shortcut.list());
  } catch (error) {
    setNotice(errorMessage(error));
  } finally {
    loading.value = false;
  }
}

// 当前作用域的绑定行列表。
function rowsOf(scope: ScopeKey): ShortcutBinding[] {
  return scope === "global" ? globalRows.value : inAppRows.value;
}

// 当前作用域可选事件目录。
function eventsOf(scope: ScopeKey): ShortcutEventView[] {
  return scope === "global" ? globalEvents.value : inAppEvents.value;
}

// 事件标题：宿主与工作区事件按 id 查字典，插件事件直接用声明标题。
function eventLabel(event: ShortcutEventView): string {
  if (event.plugin_id !== null) {
    return event.title;
  }
  return t(`shortcuts.events.${event.id.replaceAll(".", "_")}`, event.title);
}

// 保存指定作用域的一整组绑定；成功返回 true 并同步服务端结果，失败提示原因并保留原列表。
async function persist(scope: ScopeKey, rows: ShortcutBinding[]): Promise<boolean> {
  if (saving.value) {
    return false;
  }
  saving.value = true;
  try {
    const next = await api.shortcut.update(
      scope === "global" ? { global: rows, in_app: null } : { global: null, in_app: rows },
    );
    apply(next);
    return true;
  } catch (error) {
    setNotice(`${t("shortcuts.saveFailed")}: ${errorMessage(error)}`);
    return false;
  } finally {
    saving.value = false;
  }
}

// 新增一行并立即保存为未绑定占位行。
function addRow(scope: ScopeKey): void {
  const rows = rowsOf(scope).slice();
  rows.push({ accelerator: "", events: [], enabled: true });
  void persist(scope, rows);
}

// 删除指定行并立即保存。
function removeRow(scope: ScopeKey, index: number): void {
  if (recording.value?.scope === scope && recording.value.index === index) {
    recording.value = null;
  }
  const rows = rowsOf(scope).filter((_, itemIndex) => itemIndex !== index);
  void persist(scope, rows);
}

// 更新单行绑定（事件选择或启用状态变化）并立即保存。
function updateRow(scope: ScopeKey, index: number, value: ShortcutBinding): void {
  const rows = rowsOf(scope).slice();
  rows[index] = value;
  void persist(scope, rows);
}

// 当前行录制框未填时展示的推荐键文本；无可推荐值时返回 null。
function recommendedText(scope: ScopeKey, row: ShortcutBinding): string | null {
  const recommended = recommendedFor(scope, row);
  return recommended === null ? null : formatAccelerator(recommended);
}

// 事件推荐值：取当前作用域目录中该行第一个带推荐键事件的原始推荐键。
function recommendedFor(scope: ScopeKey, row: ShortcutBinding): string | null {
  const events = eventsOf(scope);
  for (const id of row.events) {
    const found = events.find((event) => event.id === id);
    if (found?.recommended != null) {
      return found.recommended;
    }
  }
  return null;
}

// 打开录制弹窗，针对指定作用域与行号。
function startRecording(scope: ScopeKey, index: number): void {
  recording.value = { scope, index };
}

// 关闭录制弹窗并放弃本次输入。
function cancelRecording(): void {
  recording.value = null;
}

// 弹窗保存：把录制到的组合键写入当前行并立即保存生效；失败时保持弹窗以便重试。
async function saveRecording(accelerator: string): Promise<void> {
  const target = recording.value;
  if (target === null) {
    return;
  }
  const rows = rowsOf(target.scope).slice();
  const row = rows[target.index];
  if (row === undefined) {
    recording.value = null;
    return;
  }
  rows[target.index] = { ...row, accelerator };
  if (await persist(target.scope, rows)) {
    recording.value = null;
    setNotice(t("shortcuts.saved"));
  }
}

// 弹窗清除：清空当前行的组合键并立即保存生效。
async function clearRecording(): Promise<void> {
  const target = recording.value;
  if (target === null) {
    return;
  }
  const rows = rowsOf(target.scope).slice();
  const row = rows[target.index];
  if (row === undefined) {
    recording.value = null;
    return;
  }
  rows[target.index] = { ...row, accelerator: "" };
  if (await persist(target.scope, rows)) {
    recording.value = null;
    setNotice(t("shortcuts.saved"));
  }
}

async function reset(): Promise<void> {
  if (saving.value) {
    return;
  }
  saving.value = true;
  try {
    apply(await api.shortcut.reset());
    setNotice(t("shortcuts.resetDone"));
  } catch (error) {
    setNotice(errorMessage(error));
  } finally {
    saving.value = false;
  }
}

const pushDisposer = store.client.onPush("shortcut.changed", (data) => {
  apply(data);
});

onMounted(() => {
  void load();
});

onBeforeUnmount(() => {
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
      <Button variant="outline" size="sm" :disabled="loading || saving" @click="reset">
        {{ t("shortcuts.reset") }}
      </Button>
    </template>

    <SectionCard
      block="cogx-page-global-shortcuts__global"
      :title="t('shortcuts.globalTitle')"
      :description="t('shortcuts.globalDesc')"
    >
      <template #actions>
        <Button variant="outline" size="sm" :disabled="loading || saving" @click="addRow('global')">
          + {{ t("shortcuts.addRow") }}
        </Button>
      </template>
      <p v-if="globalRows.length === 0" class="text-xs text-muted-foreground">
        {{ t("shortcuts.empty") }}
      </p>
      <ShortcutBindingRow
        v-for="(row, index) in globalRows"
        :key="`global-${index}`"
        :events="globalEvents"
        :binding="row"
        :recommended="recommendedText('global', row)"
        :disabled="loading || saving"
        :conflict-reason="
          row.accelerator.length > 0 ? (conflictByAccelerator.get(row.accelerator) ?? null) : null
        "
        @update:binding="updateRow('global', index, $event)"
        @open-recorder="startRecording('global', index)"
        @remove="removeRow('global', index)"
      />
    </SectionCard>

    <SectionCard
      block="cogx-page-global-shortcuts__in-app"
      :title="t('shortcuts.inAppTitle')"
      :description="t('shortcuts.inAppDesc')"
    >
      <template #actions>
        <Button variant="outline" size="sm" :disabled="loading || saving" @click="addRow('in_app')">
          + {{ t("shortcuts.addRow") }}
        </Button>
      </template>
      <p v-if="inAppRows.length === 0" class="text-xs text-muted-foreground">
        {{ t("shortcuts.empty") }}
      </p>
      <ShortcutBindingRow
        v-for="(row, index) in inAppRows"
        :key="`in-app-${index}`"
        :events="inAppEvents"
        :binding="row"
        :recommended="recommendedText('in_app', row)"
        :disabled="loading || saving"
        :conflict-reason="null"
        @update:binding="updateRow('in_app', index, $event)"
        @open-recorder="startRecording('in_app', index)"
        @remove="removeRow('in_app', index)"
      />
    </SectionCard>

    <ShortcutRecordDialog
      :open="recording !== null"
      :scope-label="recordingScopeLabel"
      :current="recordingRow?.accelerator ?? ''"
      :event-labels="recordingEventLabels"
      :saving="saving"
      @cancel="cancelRecording"
      @save="saveRecording"
      @clear="clearRecording"
    />
  </PageShell>
</template>
