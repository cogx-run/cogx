<script setup lang="ts">
// 独立授权弹窗：展示插件信息与申请原因，编辑配额、网络域名与工作区文件授权后保存。

import { computed, onMounted, ref } from "vue";
import type { AuthRecord } from "@cogx/shared/types/AuthRecord";
import type { WorkspaceFileEntry } from "@cogx/shared/types/WorkspaceFileEntry";
import { errorMessage } from "@cogx/ui-api";
import type { HostClient } from "@cogx/ui-api";
import { t } from "@src/i18n";
import WindowTitleBar from "@src/components/WindowTitleBar.vue";
import { Button } from "@src/components/ui/button";
import { Checkbox } from "@src/components/ui/checkbox";
import { Input } from "@src/components/ui/input";

const props = defineProps<{ client: HostClient }>();
const params = new URLSearchParams(window.location.search);
const workspaceId = params.get("workspace_id") ?? "";
const pluginId = params.get("plugin_id") ?? "";
const workspaceName = params.get("workspace_name") ?? workspaceId;
const pluginTitle = params.get("plugin_title") ?? pluginId;

interface DeclaredNetwork {
  host: string;
  reason: string | null;
}

interface DeclaredWorkspace {
  access: string;
  reason: string | null;
}

interface TreeRow {
  path: string;
  name: string;
  is_directory: boolean;
  depth: number;
  expanded: boolean;
}

const loading = ref(true);
const busy = ref(false);
const errorText = ref<string | null>(null);
const record = ref<AuthRecord | null>(null);
const description = ref("");
const declaredNetwork = ref<DeclaredNetwork[]>([]);
const declaredWorkspace = ref<DeclaredWorkspace[]>([]);
const draftNetwork = ref<Set<string>>(new Set());
const draftRead = ref<Set<string>>(new Set());
const draftWrite = ref<Set<string>>(new Set());
const draftQuota = ref("1024");
// 文件树：按目录懒加载子项，展开状态与勾选项分别记录。
const levels = ref<Record<string, WorkspaceFileEntry[]>>({});
const expandedDirs = ref<Set<string>>(new Set());
const selectedPaths = ref<Set<string>>(new Set());
const selectAll = ref(false);

const sourceLine = computed(() =>
  t("authDialog.source", { workspace: workspaceName, plugin: pluginTitle }),
);

const networkHosts = computed(() => {
  const hosts: string[] = [];
  const push = (host: string): void => {
    if (host.length > 0 && !hosts.includes(host)) {
      hosts.push(host);
    }
  };
  for (const item of declaredNetwork.value) {
    push(item.host);
  }
  for (const host of record.value?.network ?? []) {
    push(host);
  }
  return hosts;
});

const networkRows = computed(() =>
  networkHosts.value.map((host) => {
    const declared = declaredNetwork.value.find((item) => item.host === host);
    return {
      host,
      reason: declared?.reason ?? null,
      declared: declared !== undefined,
    };
  }),
);

const hasDeclaredWorkspace = computed(() => declaredWorkspace.value.length > 0);

// 根据目录展开状态把懒加载层级压平成可渲染行。
const treeRows = computed<TreeRow[]>(() => {
  const rows: TreeRow[] = [];
  const walk = (parentPath: string, depth: number): void => {
    const entries = levels.value[parentPath] ?? [];
    for (const entry of entries) {
      const expanded = expandedDirs.value.has(entry.path);
      rows.push({
        path: entry.path,
        name: entry.name,
        is_directory: entry.is_directory,
        depth,
        expanded,
      });
      if (entry.is_directory && expanded) {
        walk(entry.path, depth + 1);
      }
    }
  };
  walk("", 0);
  return rows;
});

const grantPaths = computed(() => {
  const paths = new Set<string>();
  for (const item of draftRead.value) {
    paths.add(item);
  }
  for (const item of draftWrite.value) {
    paths.add(item);
  }
  return Array.from(paths).sort((left, right) => left.localeCompare(right));
});

function reasonLabel(reason: string | null): string {
  if (reason !== null && reason.length > 0) {
    return reason;
  }
  return t("authDialog.noReason");
}

// 加载目录的直接子项并缓存；父路径为空表示工作区根。
async function loadLevel(path: string): Promise<void> {
  const result = await props.client.api.permission.list_entries({
    workspace_id: workspaceId,
    path,
  });
  levels.value = { ...levels.value, [path]: result.entries };
}

// 展开或收起目录，首次展开时懒加载子项。
async function toggleDir(row: TreeRow): Promise<void> {
  if (!row.is_directory) {
    return;
  }
  const next = new Set(expandedDirs.value);
  if (next.has(row.path)) {
    next.delete(row.path);
    expandedDirs.value = next;
    return;
  }
  if (levels.value[row.path] === undefined) {
    try {
      await loadLevel(row.path);
    } catch (error) {
      errorText.value = errorMessage(error);
      return;
    }
  }
  next.add(row.path);
  expandedDirs.value = next;
}

// 勾选单个目录或文件；若此前勾选了“全部”则清空“全部”。
function toggleSelected(path: string, checked: boolean): void {
  const next = new Set(selectedPaths.value);
  if (checked) {
    next.add(path);
  } else {
    next.delete(path);
  }
  if (checked) {
    selectAll.value = false;
  }
  selectedPaths.value = next;
}

// 勾选“全部”：选中工作区根并清空其它目录与文件勾选。
function toggleAll(checked: boolean): void {
  selectAll.value = checked;
  if (checked) {
    selectedPaths.value = new Set();
  }
}

// 把当前勾选（或全部）加入读/写授权草稿。
function grant(access: "read" | "write"): void {
  const target = access === "read" ? new Set(draftRead.value) : new Set(draftWrite.value);
  if (selectAll.value) {
    target.add("");
  } else {
    for (const path of selectedPaths.value) {
      target.add(path);
    }
  }
  if (access === "read") {
    draftRead.value = target;
  } else {
    draftWrite.value = target;
  }
}

// 切换网络授权勾选。
function toggleNetwork(host: string, checked: boolean): void {
  const next = new Set(draftNetwork.value);
  if (checked) {
    next.add(host);
  } else {
    next.delete(host);
  }
  draftNetwork.value = next;
}

// 移除某条路径的全部授权草稿。
function removeGrant(path: string): void {
  const read = new Set(draftRead.value);
  read.delete(path);
  draftRead.value = read;
  const write = new Set(draftWrite.value);
  write.delete(path);
  draftWrite.value = write;
}

function grantTags(path: string): string {
  const tags: string[] = [];
  if (draftRead.value.has(path)) {
    tags.push(t("permissionEditor.readTag"));
  }
  if (draftWrite.value.has(path)) {
    tags.push(t("permissionEditor.writeTag"));
  }
  return tags.join(", ");
}

// 读取授权记录、插件声明和首层文件树。
async function load(): Promise<void> {
  if (workspaceId.length === 0 || pluginId.length === 0) {
    loading.value = false;
    return;
  }
  loading.value = true;
  errorText.value = null;
  try {
    const [recordResult, detail] = await Promise.all([
      props.client.api.permission.detail({ workspace_id: workspaceId, plugin_id: pluginId }),
      props.client.api.plugin.detail({ workspace_id: workspaceId, plugin_id: pluginId }),
    ]);
    record.value = recordResult.record;
    draftNetwork.value = new Set(recordResult.record.network);
    draftRead.value = new Set(recordResult.record.workspace.read);
    draftWrite.value = new Set(recordResult.record.workspace.write);
    draftQuota.value = String(recordResult.record.quota_mb);
    description.value = detail.plugin.meta?.description ?? "";
    const permissions = detail.plugin.meta?.permissions;
    declaredNetwork.value = (permissions?.network ?? []).map((item) => ({
      host: item.host.trim().toLowerCase(),
      reason: item.reason ?? null,
    }));
    declaredWorkspace.value = (permissions?.workspace ?? []).map((item) => ({
      access: item.access,
      reason: item.reason ?? null,
    }));
    await loadLevel("");
  } catch (error) {
    errorText.value = errorMessage(error);
  } finally {
    loading.value = false;
  }
}

// 保存授权：按草稿与原始记录的差异逐项提交，成功后关闭弹窗。
async function save(): Promise<void> {
  const current = record.value;
  if (busy.value || current === null) {
    return;
  }
  const quota = Number.parseInt(draftQuota.value, 10);
  if (!Number.isFinite(quota) || quota < 1) {
    errorText.value = t("permissionEditor.quotaInvalid");
    return;
  }
  busy.value = true;
  errorText.value = null;
  try {
    const api = props.client.api;
    for (const host of networkHosts.value) {
      const allowed = draftNetwork.value.has(host);
      if (allowed !== current.network.includes(host)) {
        await api.permission.set({
          workspace_id: workspaceId,
          plugin_id: pluginId,
          network: { host, allowed },
        });
      }
    }
    const paths = new Set<string>([
      ...current.workspace.read,
      ...current.workspace.write,
      ...draftRead.value,
      ...draftWrite.value,
    ]);
    for (const path of paths) {
      const readNow = current.workspace.read.includes(path);
      const readNext = draftRead.value.has(path);
      if (readNow !== readNext) {
        await api.permission.set({
          workspace_id: workspaceId,
          plugin_id: pluginId,
          workspace: { access: "read", path, allowed: readNext },
        });
      }
      const writeNow = current.workspace.write.includes(path);
      const writeNext = draftWrite.value.has(path);
      if (writeNow !== writeNext) {
        await api.permission.set({
          workspace_id: workspaceId,
          plugin_id: pluginId,
          workspace: { access: "write", path, allowed: writeNext },
        });
      }
    }
    if (quota !== current.quota_mb) {
      await api.permission.set({
        workspace_id: workspaceId,
        plugin_id: pluginId,
        quota_mb: quota,
      });
    }
    await api.dialog.auth_dismiss();
  } catch (error) {
    errorText.value = errorMessage(error);
    busy.value = false;
  }
}

// 取消：直接关闭弹窗，不修改任何授权。
async function cancel(): Promise<void> {
  if (busy.value) {
    return;
  }
  busy.value = true;
  try {
    await props.client.api.dialog.auth_dismiss();
  } catch (error) {
    errorText.value = errorMessage(error);
    busy.value = false;
  }
}

onMounted(() => {
  void load();
});
</script>

<template>
  <div
    class="cogx-window-shell cogx-window-shell--dialog flex h-screen w-screen flex-col overflow-hidden text-foreground"
  >
    <WindowTitleBar :client="client" :title="t('authDialog.title')" mode="dialog" @close="cancel" />
    <div
      v-if="workspaceId.length > 0 && pluginId.length > 0"
      class="flex min-h-0 flex-1 flex-col gap-3 overflow-hidden bg-background p-4"
    >
      <div class="flex items-start justify-between gap-3">
        <div class="min-w-0">
          <p class="truncate text-sm font-medium text-foreground">
            {{ pluginTitle }}
            <span class="text-xs font-normal text-muted-foreground">（{{ pluginId }}）</span>
          </p>
          <p class="truncate text-xs text-muted-foreground">{{ sourceLine }}</p>
          <p v-if="description.length > 0" class="line-clamp-2 text-xs text-muted-foreground">
            {{ description }}
          </p>
        </div>
        <div class="flex shrink-0 items-center gap-1.5">
          <Button variant="outline" size="sm" :disabled="busy || loading" @click="grant('read')">
            {{ t("authDialog.grantRead") }}
          </Button>
          <Button variant="outline" size="sm" :disabled="busy || loading" @click="grant('write')">
            {{ t("authDialog.grantWrite") }}
          </Button>
        </div>
      </div>

      <p v-if="loading" class="text-xs text-muted-foreground">{{ t("authDialog.loading") }}</p>
      <div v-else class="cogx-scroll-area min-h-0 flex-1 overflow-y-auto pr-1">
        <div class="flex flex-col gap-4">
          <!-- 数据存储配额：调整配额无需申请 -->
          <section class="flex flex-wrap items-center gap-2 rounded-lg border border-border/70 p-3">
            <span class="text-xs font-medium text-foreground">
              {{ t("authDialog.quotaLabel") }}
            </span>
            <Input
              v-model="draftQuota"
              type="number"
              min="1"
              class="h-8 w-28 px-2 text-xs"
              :disabled="busy"
            />
            <span class="text-xs text-muted-foreground">{{ t("authDialog.quotaHint") }}</span>
          </section>

          <!-- 网络出口权限 -->
          <section class="flex flex-col gap-2 rounded-lg border border-border/70 p-3">
            <p class="text-xs font-medium text-foreground">{{ t("authDialog.networkTitle") }}</p>
            <p v-if="networkRows.length === 0" class="text-xs text-muted-foreground">
              {{ t("authDialog.unrequested") }}
            </p>
            <label
              v-for="item in networkRows"
              :key="item.host"
              class="flex items-start gap-2 rounded-md px-1 py-0.5"
            >
              <Checkbox
                :model-value="draftNetwork.has(item.host)"
                :disabled="busy"
                class="mt-0.5"
                @update:model-value="toggleNetwork(item.host, $event === true)"
              />
              <span class="flex min-w-0 flex-1 flex-col">
                <span class="flex flex-wrap items-center gap-1.5">
                  <span class="break-all text-xs text-foreground">{{ item.host }}</span>
                  <span v-if="!item.declared" class="text-xs text-muted-foreground">
                    {{ t("authDialog.unrequested") }}
                  </span>
                </span>
                <span class="text-xs text-muted-foreground">
                  {{ t("authDialog.reasonLine", { reason: reasonLabel(item.reason) }) }}
                </span>
              </span>
            </label>
          </section>

          <!-- 工作区文件读写权限 -->
          <section class="flex flex-col gap-2 rounded-lg border border-border/70 p-3">
            <p class="text-xs font-medium text-foreground">{{ t("authDialog.workspaceTitle") }}</p>
            <p v-if="!hasDeclaredWorkspace" class="text-xs text-muted-foreground">
              {{ t("authDialog.unrequested") }}
            </p>
            <div v-else class="flex flex-col gap-0.5">
              <p
                v-for="(item, index) in declaredWorkspace"
                :key="`${item.access}-${index}`"
                class="text-xs text-muted-foreground"
              >
                {{
                  t("authDialog.workspaceDeclared", {
                    access: item.access,
                    reason: reasonLabel(item.reason),
                  })
                }}
              </p>
            </div>

            <!-- 授权结果列表：与插件列表权限与配额共用样式结构 -->
            <div class="rounded-md border border-border/60 bg-muted/20 p-2">
              <p class="mb-1 text-xs font-medium text-foreground">
                {{ t("authDialog.grantsTitle") }}
              </p>
              <p v-if="grantPaths.length === 0" class="text-xs text-muted-foreground">
                {{ t("permissionEditor.none") }}
              </p>
              <div
                v-for="path in grantPaths"
                :key="path"
                class="flex items-center justify-between gap-2 text-xs"
              >
                <span class="min-w-0 flex-1 break-all text-foreground">
                  {{ path.length === 0 ? t("authDialog.workspaceRoot") : path }}（{{
                    grantTags(path)
                  }}）
                </span>
                <button
                  type="button"
                  class="shrink-0 text-destructive disabled:opacity-50"
                  :disabled="busy"
                  @click="removeGrant(path)"
                >
                  {{ t("authDialog.remove") }}
                </button>
              </div>
            </div>

            <div class="flex items-center gap-2 rounded-md bg-muted/20 px-2 py-1.5">
              <Checkbox
                id="cogx-auth-select-all"
                :model-value="selectAll"
                :disabled="busy"
                @update:model-value="toggleAll($event === true)"
              />
              <label for="cogx-auth-select-all" class="cursor-pointer text-xs text-foreground">
                {{ t("authDialog.selectAll") }}
              </label>
            </div>

            <div
              class="cogx-selectable max-h-56 overflow-y-auto rounded-md border border-border/60"
            >
              <p v-if="treeRows.length === 0" class="p-2 text-xs text-muted-foreground">
                {{ t("permissionEditor.noSubdirs") }}
              </p>
              <div
                v-for="row in treeRows"
                :key="row.path"
                class="flex items-center gap-1.5 px-2 py-1 text-xs hover:bg-muted/30"
                :style="{ paddingLeft: `${8 + row.depth * 16}px` }"
              >
                <button
                  v-if="row.is_directory"
                  type="button"
                  class="flex size-4 shrink-0 items-center justify-center rounded text-muted-foreground"
                  :aria-label="
                    row.expanded ? t('permissionEditor.collapse') : t('permissionEditor.expand')
                  "
                  @click="toggleDir(row)"
                >
                  {{ row.expanded ? "▾" : "▸" }}
                </button>
                <span v-else class="size-4 shrink-0"></span>
                <Checkbox
                  :model-value="selectedPaths.has(row.path)"
                  :disabled="busy || selectAll"
                  @update:model-value="toggleSelected(row.path, $event === true)"
                />
                <span class="truncate text-foreground">
                  {{ row.name }}{{ row.is_directory ? "/" : "" }}
                </span>
              </div>
            </div>
          </section>

          <p v-if="errorText !== null" class="text-xs text-destructive">{{ errorText }}</p>
        </div>
      </div>

      <div class="flex shrink-0 items-center justify-end gap-2 border-t border-border/60 pt-3">
        <Button variant="outline" :disabled="busy" @click="cancel">
          {{ t("authDialog.cancel") }}
        </Button>
        <Button :loading="busy" :disabled="loading || record === null" @click="save">
          {{ t("authDialog.save") }}
        </Button>
      </div>
    </div>
    <div
      v-else
      class="flex min-h-0 flex-1 items-center justify-center bg-background p-6 text-sm text-muted-foreground"
    >
      {{ t("authPrompt.missingParams") }}
    </div>
  </div>
</template>
