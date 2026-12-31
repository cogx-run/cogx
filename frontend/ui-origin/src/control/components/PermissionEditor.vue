<script setup lang="ts">
// 插件展开区权限与配额摘要：直接展示已授权项与配额用量，修改授权交给独立授权弹窗。

import { computed, inject, onMounted, ref, watch } from "vue";
import { useI18n } from "vue-i18n";
import type { AuthRecord } from "@cogx/shared/types/AuthRecord";
import type { PluginViewModel } from "@src/ui/plugin-model";
import { errorMessage } from "@cogx/ui-api";
import type { HostClient } from "@cogx/ui-api";
import { CONTROL_STORE_KEY } from "@src/control/context";
import { Button } from "@src/components/ui/button";
import { authorReasonText } from "@src/ui/permission-reason";

const props = defineProps<{ workspaceId: string; plugin: PluginViewModel; client?: HostClient }>();
const { t } = useI18n();
const injected = inject(CONTROL_STORE_KEY, null);
const resolvedApi = props.client?.api ?? injected?.client.api;
if (resolvedApi === undefined) {
  throw new Error("control store is not provided");
}
const api = resolvedApi;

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
    rows.push({ path, access: tags.join(t("common.listSeparator")) });
  }
  rows.sort((left, right) => left.path.localeCompare(right.path));
  return rows;
});
const cspGranted = computed(() => record.value?.csp.static === true);
const cspText = computed(() =>
  cspGranted.value ? t("permissionEditor.granted") : t("permissionEditor.none"),
);
// 网络出口值用分号分隔的纯文本展示。
const networkText = computed(() => {
  if (grantedNetwork.value.length === 0) {
    return t("permissionEditor.none");
  }
  return grantedNetwork.value.join(t("permissionEditor.valueSeparator"));
});
// 工作区文件读写值按“路径（读写状态）；路径（读写状态）”纯文本展示。
const workspaceText = computed(() => {
  if (workspaceRows.value.length === 0) {
    return t("permissionEditor.none");
  }
  return workspaceRows.value
    .map((row) => `${row.path}（${row.access}）`)
    .join(t("permissionEditor.valueSeparator"));
});

// 插件在 meta.permissions 中声明的权限申请与作者自述；缺失原因回落为“作者没说明用途”。
const declaredPermissions = computed(() => {
  const permissions = props.plugin.meta?.permissions;
  const missing = t("authDialog.noReason");
  const network = (permissions?.network ?? []).map((item, index) => ({
    key: `network:${item.host}:${index}`,
    text: item.host,
    reason: authorReasonText(item.reason, missing),
  }));
  const workspace = (permissions?.workspace ?? []).map((item, index) => ({
    key: `workspace:${item.access}:${index}`,
    text: item.access,
    reason: authorReasonText(item.reason, missing),
  }));
  const cspStatic = permissions?.csp.static ?? null;
  const csp =
    cspStatic === null
      ? null
      : {
          key: "csp:static",
          text: t("permissionEditor.cspStatic"),
          reason: authorReasonText(cspStatic.reason, missing),
        };
  return { network, workspace, csp };
});
const hasDeclaredPermissions = computed(
  () =>
    declaredPermissions.value.network.length > 0 ||
    declaredPermissions.value.workspace.length > 0 ||
    declaredPermissions.value.csp !== null,
);

// 加载授权记录；失败时保留空展示并提示。
async function load(): Promise<void> {
  if (props.workspaceId.length === 0) {
    return;
  }
  loading.value = true;
  message.value = null;
  try {
    const result = await api.permission.get({
      workspace_id: props.workspaceId,
      plugin_id: props.plugin.plugin_id,
    });
    record.value = result;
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
    await api.view.open_permission({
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
  <div class="cogx-permission-editor rounded-lg border border-border/70 bg-background/60 p-3">
    <div class="cogx-permission-editor__header mb-2 flex items-center justify-between gap-2">
      <span class="cogx-permission-editor__title text-xs font-medium text-foreground">{{
        t("permissionEditor.summary")
      }}</span>
      <Button
        variant="outline"
        size="xs"
        bem="cogx-permission-editor__modify-button"
        :loading="busy"
        :disabled="loading"
        @click="openDialog"
      >
        {{ t("permissionEditor.modify") }}
      </Button>
    </div>
    <div class="cogx-permission-editor__body min-h-[5.5rem]">
      <p
        v-if="loading && !loaded"
        class="cogx-permission-editor__loading text-xs text-muted-foreground"
      >
        {{ t("permissionEditor.loadingPerm") }}
      </p>
      <p
        v-else-if="message !== null"
        class="cogx-permission-editor__error text-xs text-destructive"
      >
        {{ message }}
      </p>
      <div v-else class="cogx-permission-editor__summary flex flex-col gap-1 text-xs leading-5">
        <p class="cogx-permission-editor__row cogx-permission-editor__row--quota break-words">
          <span class="cogx-permission-editor__label text-muted-foreground"
            >{{ t("permissionEditor.quotaLabel") }}：</span
          >
          <span class="cogx-permission-editor__value text-foreground">{{ quotaText }}</span>
        </p>
        <p class="cogx-permission-editor__row cogx-permission-editor__row--network break-words">
          <span class="cogx-permission-editor__label text-muted-foreground"
            >{{ t("permissionEditor.network") }}：</span
          >
          <span
            class="cogx-permission-editor__value"
            :class="grantedNetwork.length === 0 ? 'text-muted-foreground' : 'text-foreground'"
          >
            {{ networkText }}
          </span>
        </p>
        <p class="cogx-permission-editor__row cogx-permission-editor__row--workspace break-words">
          <span class="cogx-permission-editor__label text-muted-foreground"
            >{{ t("permissionEditor.workspaceFiles") }}：</span
          >
          <span
            class="cogx-permission-editor__value"
            :class="workspaceRows.length === 0 ? 'text-muted-foreground' : 'text-foreground'"
          >
            {{ workspaceText }}
          </span>
        </p>
        <p class="cogx-permission-editor__row cogx-permission-editor__row--csp break-words">
          <span class="cogx-permission-editor__label text-muted-foreground"
            >{{ t("permissionEditor.cspStatic") }}：</span
          >
          <span
            class="cogx-permission-editor__value"
            :class="cspGranted ? 'text-foreground' : 'text-muted-foreground'"
          >
            {{ cspText }}
          </span>
        </p>
        <div
          v-if="
            plugin.is_weblet &&
            (declaredPermissions.network.length > 0 || declaredPermissions.workspace.length > 0)
          "
          class="cogx-permission-editor__risks mt-1 flex flex-col gap-1"
        >
          <p
            v-if="declaredPermissions.network.length > 0"
            class="cogx-permission-editor__risk cogx-permission-editor__risk--network rounded-md border border-destructive/40 bg-destructive/10 px-2 py-1.5 text-destructive"
            role="note"
          >
            {{ t("authDialog.webletNetworkWarning") }}
          </p>
          <p
            v-if="declaredPermissions.workspace.length > 0"
            class="cogx-permission-editor__risk cogx-permission-editor__risk--workspace rounded-md border border-destructive/40 bg-destructive/10 px-2 py-1.5 text-destructive"
            role="note"
          >
            {{ t("authDialog.webletWorkspaceWarning") }}
          </p>
        </div>
        <div
          class="cogx-permission-editor__declared mt-2 flex flex-col gap-1 border-t border-border/60 pt-2"
        >
          <p class="cogx-permission-editor__declared-title text-muted-foreground">
            {{ t("permissionEditor.declaredTitle") }}
          </p>
          <p
            v-if="!hasDeclaredPermissions"
            class="cogx-permission-editor__declared-empty text-muted-foreground"
          >
            {{ t("permissionEditor.declaredEmpty") }}
          </p>
          <p
            v-for="item in declaredPermissions.network"
            :key="item.key"
            class="cogx-permission-editor__declared-row break-words"
          >
            <span class="cogx-permission-editor__declared-label text-muted-foreground"
              >{{ t("permissionEditor.network") }} · {{ item.text }}：</span
            ><span class="cogx-permission-editor__declared-reason text-foreground">{{
              item.reason
            }}</span>
          </p>
          <p
            v-for="item in declaredPermissions.workspace"
            :key="item.key"
            class="cogx-permission-editor__declared-row break-words"
          >
            <span class="cogx-permission-editor__declared-label text-muted-foreground"
              >{{ t("permissionEditor.workspaceFiles") }} · {{ item.text }}：</span
            ><span class="cogx-permission-editor__declared-reason text-foreground">{{
              item.reason
            }}</span>
          </p>
          <p
            v-if="declaredPermissions.csp !== null"
            class="cogx-permission-editor__declared-row break-words"
          >
            <span class="cogx-permission-editor__declared-label text-muted-foreground"
              >{{ declaredPermissions.csp.text }}：</span
            ><span class="cogx-permission-editor__declared-reason text-foreground">{{
              declaredPermissions.csp.reason
            }}</span>
          </p>
        </div>
      </div>
    </div>
  </div>
</template>
