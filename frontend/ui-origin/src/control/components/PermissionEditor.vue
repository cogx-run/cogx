<script setup lang="ts">
// 插件展开区权限与配额摘要：直接展示已授权项与配额用量，修改授权交给独立授权弹窗。

import { computed, onMounted, ref, watch } from "vue";
import { useI18n } from "vue-i18n";
import type { AuthRecord } from "@cogx/shared/types/AuthRecord";
import type { PluginViewModel } from "@src/ui/plugin-model";
import { errorMessage } from "@cogx/ui-api";
import { useControlStore } from "@src/control/context";
import { Button } from "@src/components/ui/button";

const props = defineProps<{ workspaceId: string; plugin: PluginViewModel }>();
const { t } = useI18n();
const store = useControlStore();
const api = store.client.api;

const loaded = ref(false);
const loading = ref(false);
const busy = ref(false);
const record = ref<AuthRecord | null>(null);
const message = ref<string | null>(null);

const usedMb = computed(() => {
  const bytes = props.plugin.data_bytes;
  return (bytes / (1024 * 1024)).toFixed(2);
});

const quotaText = computed(() => {
  const quota = record.value?.quota_mb ?? props.plugin.quota_mb;
  return t("permissionEditor.quotaValue", { used: usedMb.value, quota });
});

const grantedNetwork = computed(() => record.value?.network ?? []);
const workspaceRows = computed(() => {
  const auth = record.value;
  if (auth === null) {
    return [];
  }
  const paths = new Set<string>();
  for (const item of auth.workspace.read) {
    paths.add(item);
  }
  for (const item of auth.workspace.write) {
    paths.add(item);
  }
  const rows: Array<{ path: string; access: string }> = [];
  for (const path of paths) {
    const read = auth.workspace.read.includes(path);
    const write = auth.workspace.write.includes(path);
    const tags: string[] = [];
    if (read) {
      tags.push(t("permissionEditor.readTag"));
    }
    if (write) {
      tags.push(t("permissionEditor.writeTag"));
    }
    rows.push({ path, access: tags.join(", ") });
  }
  rows.sort((left, right) => left.path.localeCompare(right.path));
  return rows;
});
const cspGranted = computed(() => record.value?.csp.static === true);

// 加载授权记录；失败时保留空展示并提示。
async function load(): Promise<void> {
  if (props.workspaceId.length === 0) {
    return;
  }
  loading.value = true;
  message.value = null;
  try {
    const result = await api.permission.detail({
      workspace_id: props.workspaceId,
      plugin_id: props.plugin.plugin_id,
    });
    record.value = result.record;
    loaded.value = true;
  } catch (error) {
    message.value = errorMessage(error);
  } finally {
    loading.value = false;
  }
}

// 打开独立授权弹窗修改权限。
async function openDialog(): Promise<void> {
  if (busy.value || props.workspaceId.length === 0) {
    return;
  }
  busy.value = true;
  message.value = null;
  try {
    await api.permission.open_dialog({
      workspace_id: props.workspaceId,
      plugin_id: props.plugin.plugin_id,
    });
  } catch (error) {
    message.value = errorMessage(error);
  } finally {
    busy.value = false;
  }
}

onMounted(() => {
  void load();
});

watch(
  () => [props.workspaceId, props.plugin.plugin_id] as const,
  () => {
    void load();
  },
);
</script>

<template>
  <div class="rounded-lg border border-border/70 bg-background/60 p-3">
    <div class="mb-2 flex items-center justify-between gap-2">
      <span class="text-xs font-medium text-foreground">{{ t("permissionEditor.summary") }}</span>
      <Button variant="outline" size="xs" :loading="busy" :disabled="loading" @click="openDialog">
        {{ t("permissionEditor.modify") }}
      </Button>
    </div>
    <p v-if="loading && !loaded" class="text-xs text-muted-foreground">
      {{ t("permissionEditor.loadingPerm") }}
    </p>
    <p v-else-if="message !== null" class="text-xs text-destructive">{{ message }}</p>
    <div v-else class="flex flex-col gap-2 text-xs">
      <div class="flex items-start gap-2">
        <span class="w-24 shrink-0 text-muted-foreground">{{
          t("permissionEditor.quotaLabel")
        }}</span>
        <span class="text-foreground">{{ quotaText }}</span>
      </div>
      <div class="flex items-start gap-2">
        <span class="w-24 shrink-0 text-muted-foreground">{{ t("permissionEditor.network") }}</span>
        <span v-if="grantedNetwork.length === 0" class="text-muted-foreground">
          {{ t("permissionEditor.none") }}
        </span>
        <div v-else class="flex min-w-0 flex-1 flex-wrap gap-1">
          <span
            v-for="host in grantedNetwork"
            :key="host"
            class="rounded bg-muted px-1.5 py-0.5 text-foreground"
          >
            {{ host }}
          </span>
        </div>
      </div>
      <div class="flex items-start gap-2">
        <span class="w-24 shrink-0 text-muted-foreground">
          {{ t("permissionEditor.workspaceFiles") }}
        </span>
        <span v-if="workspaceRows.length === 0" class="text-muted-foreground">
          {{ t("permissionEditor.none") }}
        </span>
        <div v-else class="flex min-w-0 flex-1 flex-col gap-0.5">
          <span v-for="row in workspaceRows" :key="row.path" class="break-all text-foreground">
            {{ row.path }}（{{ row.access }}）
          </span>
        </div>
      </div>
      <div class="flex items-start gap-2">
        <span class="w-24 shrink-0 text-muted-foreground">
          {{ t("permissionEditor.cspStatic") }}
        </span>
        <span :class="cspGranted ? 'text-foreground' : 'text-muted-foreground'">
          {{ cspGranted ? t("permissionEditor.granted") : t("permissionEditor.none") }}
        </span>
      </div>
    </div>
  </div>
</template>
