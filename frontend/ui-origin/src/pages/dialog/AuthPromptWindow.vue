<script setup lang="ts">
// 独立授权弹窗：展示插件信息与申请原因，编辑配额、网络域名与工作区文件授权后保存。

import { computed, onMounted, ref } from "vue";
import { PhCaretRight, PhFile, PhFolder } from "@phosphor-icons/vue";
import type { AuthRecord } from "@cogx/shared/types/AuthRecord";
import type { WorkspaceFileEntry } from "@cogx/shared/types/WorkspaceFileEntry";
import { errorMessage } from "@cogx/ui-api";
import type { HostClient } from "@cogx/ui-api";
import { t } from "@src/i18n";
import WindowTitleBar from "@src/components/WindowTitleBar.vue";
import WindowResizeHandles from "@src/components/WindowResizeHandles.vue";
import { Button } from "@src/components/ui/button";
import { Checkbox } from "@src/components/ui/checkbox";
import { Input } from "@src/components/ui/input";
import { Spinner } from "@src/components/ui/spinner";
import { flattenExplorerRows } from "@src/components/workspace/explorer-rows";
import { authorReasonText } from "@src/ui/permission-reason";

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

const loading = ref(true);
const busy = ref(false);
const errorText = ref<string | null>(null);
const record = ref<AuthRecord | null>(null);
const description = ref("");
const declaredNetwork = ref<DeclaredNetwork[]>([]);
// 当前插件是否为 Weblet：Weblet 申请网络或工作区权限时要展示额外风险提示。
const isWeblet = ref(false);
const declaredWorkspace = ref<DeclaredWorkspace[]>([]);
const draftNetwork = ref<Set<string>>(new Set());
const draftRead = ref<Set<string>>(new Set());
const draftWrite = ref<Set<string>>(new Set());
const draftQuota = ref("1024");
// 文件树：默认只加载根目录并折叠目录，展开时懒加载子项；勾选项与“全部”分别记录。
const entriesByDir = ref<Record<string, WorkspaceFileEntry[]>>({});
const expandedDirs = ref<Record<string, boolean>>({});
const loadingDirs = ref<Record<string, boolean>>({});
const selectedPaths = ref<Set<string>>(new Set());
const selectAll = ref(false);

const windowTitle = computed(() =>
  t("authDialog.windowTitle", { workspace: workspaceName, plugin: pluginTitle }),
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

// 复用工作区文件列表的扁平化逻辑：按展开状态输出当前可见行。
const treeRows = computed(() =>
  flattenExplorerRows(entriesByDir.value, expandedDirs.value, loadingDirs.value),
);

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

// 申请原因展示：作者原文，缺失或空白回落为“作者没说明用途”。
function reasonLabel(reason: string | null): string {
  return authorReasonText(reason, t("authDialog.noReason"));
}

// 懒加载单层目录；父路径为空表示工作区根。
async function fetchDir(path: string): Promise<void> {
  if (loadingDirs.value[path] === true) {
    return;
  }
  loadingDirs.value = { ...loadingDirs.value, [path]: true };
  try {
    const result = await props.client.api.permission.entries({
      workspace_id: workspaceId,
      path,
    });
    entriesByDir.value = { ...entriesByDir.value, [path]: result.entries };
  } catch (error) {
    errorText.value = errorMessage(error);
  } finally {
    const next = { ...loadingDirs.value };
    delete next[path];
    loadingDirs.value = next;
  }
}

// 切换目录展开态；首次展开时读取该目录的直接子项。
async function toggleTreeDir(path: string): Promise<void> {
  if (expandedDirs.value[path] === true) {
    const next = { ...expandedDirs.value };
    delete next[path];
    expandedDirs.value = next;
    return;
  }
  expandedDirs.value = { ...expandedDirs.value, [path]: true };
  if (entriesByDir.value[path] === undefined) {
    await fetchDir(path);
  }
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
  return tags.join(t("common.listSeparator"));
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
      props.client.api.permission.get({ workspace_id: workspaceId, plugin_id: pluginId }),
      props.client.api.plugin.get({ workspace_id: workspaceId, plugin_id: pluginId }),
    ]);
    record.value = recordResult;
    draftNetwork.value = new Set(recordResult.network);
    draftRead.value = new Set(recordResult.workspace.read);
    draftWrite.value = new Set(recordResult.workspace.write);
    draftQuota.value = String(recordResult.quota_mb);
    entriesByDir.value = {};
    expandedDirs.value = {};
    loadingDirs.value = {};
    selectedPaths.value = new Set();
    selectAll.value = false;
    description.value = detail.plugin.meta?.description ?? "";
    isWeblet.value = detail.plugin.meta?.weblet != null;
    const permissions = detail.plugin.meta?.permissions;
    declaredNetwork.value = (permissions?.network ?? []).map((item) => ({
      host: item.host.trim().toLowerCase(),
      reason: item.reason ?? null,
    }));
    declaredWorkspace.value = (permissions?.workspace ?? []).map((item) => ({
      access: item.access,
      reason: item.reason ?? null,
    }));
    await fetchDir("");
  } catch (error) {
    errorText.value = errorMessage(error);
  } finally {
    loading.value = false;
  }
}

// 保存授权：把草稿组装成完整记录一次性提交，成功后关闭弹窗。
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
    const nextRecord: AuthRecord = {
      network: networkHosts.value.filter((host) => draftNetwork.value.has(host)),
      workspace: {
        read: Array.from(draftRead.value),
        write: Array.from(draftWrite.value),
      },
      csp: current.csp,
      quota_mb: quota,
    };
    const saved = await api.permission.save({
      workspace_id: workspaceId,
      plugin_id: pluginId,
      record: nextRecord,
    });
    record.value = saved;
    await api.dialog.resolve({ kind: "auth_dismiss" });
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
    await props.client.api.dialog.resolve({ kind: "auth_dismiss" });
  } catch (error) {
    errorText.value = errorMessage(error);
    busy.value = false;
  }
}

// 缩放请求失败时显示提示。
function handleResizeError(message: string): void {
  errorText.value = message;
}

onMounted(() => {
  void load();
});
</script>

<template>
  <div
    class="cogx-window-shell cogx-auth-prompt-window cogx-window-shell--dialog relative flex h-screen w-screen flex-col overflow-hidden text-foreground"
    data-cogx-dialog-window
    data-cogx-window-kind="auth"
  >
    <WindowResizeHandles :client="client" @error="handleResizeError" />
    <WindowTitleBar :client="client" :title="windowTitle" mode="dialog" @close="cancel" />
    <div
      v-if="workspaceId.length > 0 && pluginId.length > 0"
      class="cogx-auth-prompt-window__body flex min-h-0 flex-1 flex-col gap-3 overflow-hidden bg-background p-4"
    >
      <div
        v-if="loading"
        class="cogx-auth-prompt-window__loading flex min-h-0 flex-1 items-center justify-center"
      >
        <p class="cogx-auth-prompt-window__loading-text text-xs text-muted-foreground">
          {{ t("authDialog.loading") }}
        </p>
      </div>
      <div
        v-else
        class="cogx-auth-prompt-window__form cogx-scroll-area min-h-0 flex-1 overflow-y-auto pr-1"
      >
        <div class="cogx-auth-prompt-window__header mb-3 flex flex-col gap-1">
          <p
            class="cogx-auth-prompt-window__plugin-title break-all text-sm font-medium text-foreground"
          >
            {{ pluginTitle }}
          </p>
          <p
            class="cogx-auth-prompt-window__plugin-id cogx-selectable break-all text-xs text-muted-foreground"
          >
            {{ pluginId }}
          </p>
          <p
            v-if="description.length > 0"
            class="cogx-auth-prompt-window__description whitespace-pre-wrap break-words text-xs text-muted-foreground"
          >
            {{ description }}
          </p>
        </div>
        <div class="cogx-auth-prompt-window__sections flex flex-col gap-4">
          <!-- 数据存储配额：调整配额无需申请 -->
          <section
            class="cogx-auth-prompt-window__quota-section flex flex-wrap items-center gap-1.5 rounded-lg border border-border/70 p-3"
          >
            <label
              for="cogx-auth-quota"
              class="cogx-auth-prompt-window__quota-label text-xs font-medium text-foreground"
            >
              {{ t("authDialog.quotaLabel") }}：
            </label>
            <Input
              id="cogx-auth-quota"
              v-model="draftQuota"
              type="number"
              min="1"
              class="h-8 w-28 px-2 text-xs"
              :disabled="busy"
            />
            <span class="text-xs text-muted-foreground">MB</span>
            <span class="ml-2 text-xs text-muted-foreground">{{ t("authDialog.quotaHint") }}</span>
          </section>

          <!-- 网络出口权限 -->
          <section
            class="cogx-auth-prompt-window__network-section flex flex-col gap-2 rounded-lg border border-border/70 p-3"
          >
            <p class="cogx-auth-prompt-window__network-title text-xs font-medium text-foreground">
              {{ t("authDialog.networkTitle") }}
            </p>
            <p
              v-if="isWeblet && declaredNetwork.length > 0"
              class="cogx-auth-prompt-window__risk cogx-auth-prompt-window__risk--network rounded-md border border-destructive/40 bg-destructive/10 px-2 py-1.5 text-xs text-destructive"
              role="note"
            >
              {{ t("authDialog.webletNetworkWarning") }}
            </p>
            <p
              v-if="networkRows.length === 0"
              class="cogx-auth-prompt-window__network-empty text-xs text-muted-foreground"
            >
              {{ t("authDialog.unrequested") }}
            </p>
            <label
              v-for="item in networkRows"
              :key="item.host"
              class="cogx-auth-prompt-window__network-row flex items-start gap-2 rounded-md px-1 py-0.5"
            >
              <Checkbox
                :model-value="draftNetwork.has(item.host)"
                :disabled="busy"
                class="mt-0.5"
                @update:model-value="toggleNetwork(item.host, $event === true)"
              />
              <span class="cogx-auth-prompt-window__network-row-main flex min-w-0 flex-1 flex-col">
                <span
                  class="cogx-auth-prompt-window__network-host-row flex flex-wrap items-center gap-1.5"
                >
                  <span
                    class="cogx-auth-prompt-window__network-host break-all text-xs text-foreground"
                    >{{ item.host }}</span
                  >
                  <span
                    v-if="!item.declared"
                    class="cogx-auth-prompt-window__network-unrequested text-xs text-muted-foreground"
                  >
                    {{ t("authDialog.unrequested") }}
                  </span>
                </span>
                <span class="cogx-auth-prompt-window__network-reason text-xs text-muted-foreground">
                  {{ t("authDialog.reasonLine", { reason: reasonLabel(item.reason) }) }}
                </span>
              </span>
            </label>
          </section>

          <!-- 工作区文件读写权限 -->
          <section
            class="cogx-auth-prompt-window__workspace-section flex flex-col gap-2 rounded-lg border border-border/70 p-3"
          >
            <div
              class="cogx-auth-prompt-window__workspace-header flex flex-wrap items-center justify-between gap-2"
            >
              <p
                class="cogx-auth-prompt-window__workspace-title text-xs font-medium text-foreground"
              >
                {{ t("authDialog.workspaceTitle") }}
              </p>
              <div
                class="cogx-auth-prompt-window__workspace-actions flex shrink-0 items-center gap-1.5"
              >
                <Button
                  variant="outline"
                  size="sm"
                  bem="cogx-auth-prompt-window__grant-read-button"
                  :disabled="busy || loading"
                  @click="grant('read')"
                >
                  {{ t("authDialog.grantRead") }}
                </Button>
                <Button
                  variant="outline"
                  size="sm"
                  bem="cogx-auth-prompt-window__grant-write-button"
                  :disabled="busy || loading"
                  @click="grant('write')"
                >
                  {{ t("authDialog.grantWrite") }}
                </Button>
              </div>
            </div>
            <p
              v-if="isWeblet && hasDeclaredWorkspace"
              class="cogx-auth-prompt-window__risk cogx-auth-prompt-window__risk--workspace rounded-md border border-destructive/40 bg-destructive/10 px-2 py-1.5 text-xs text-destructive"
              role="note"
            >
              {{ t("authDialog.webletWorkspaceWarning") }}
            </p>
            <p
              v-if="!hasDeclaredWorkspace"
              class="cogx-auth-prompt-window__workspace-empty text-xs text-muted-foreground"
            >
              {{ t("authDialog.unrequested") }}
            </p>
            <div v-else class="cogx-auth-prompt-window__workspace-declared flex flex-col gap-0.5">
              <p
                v-for="(item, index) in declaredWorkspace"
                :key="`${item.access}-${index}`"
                class="cogx-auth-prompt-window__workspace-declared-item text-xs text-muted-foreground"
              >
                {{
                  t("authDialog.workspaceDeclared", {
                    access: item.access,
                    reason: reasonLabel(item.reason),
                  })
                }}
              </p>
            </div>

            <!-- 已授权列表：每个文件或目录整行展示，右侧跟移除按钮 -->
            <div class="cogx-auth-prompt-window__grants flex flex-col gap-1">
              <p class="cogx-auth-prompt-window__grants-title text-xs font-medium text-foreground">
                {{ t("authDialog.grantsTitle") }}：
              </p>
              <p
                v-if="grantPaths.length === 0"
                class="cogx-auth-prompt-window__grants-empty text-xs text-muted-foreground"
              >
                {{ t("permissionEditor.none") }}
              </p>
              <div
                v-for="path in grantPaths"
                :key="path"
                class="cogx-auth-prompt-window__grant-row flex w-full items-center justify-between gap-2 text-xs"
              >
                <span
                  class="cogx-auth-prompt-window__grant-path cogx-selectable min-w-0 flex-1 break-all text-foreground"
                >
                  {{ path.length === 0 ? t("authDialog.workspaceRoot") : path }}（{{
                    grantTags(path)
                  }}）
                </span>
                <button
                  type="button"
                  class="cogx-auth-prompt-window__grant-remove shrink-0 text-destructive disabled:opacity-50"
                  :disabled="busy"
                  @click="removeGrant(path)"
                >
                  {{ t("authDialog.remove") }}
                </button>
              </div>
            </div>

            <!-- 目录列表：全部选项在最上方，目录默认折叠，点击目录按需展开 -->
            <div
              class="cogx-auth-prompt-window__tree cogx-selectable flex flex-col gap-0.5"
              data-cogx-tree
            >
              <div class="cogx-auth-prompt-window__tree-all flex items-center gap-2 px-1 py-0.5">
                <Checkbox
                  id="cogx-auth-select-all"
                  :model-value="selectAll"
                  :disabled="busy"
                  @update:model-value="toggleAll($event === true)"
                />
                <label
                  for="cogx-auth-select-all"
                  class="cogx-auth-prompt-window__tree-all-label cursor-pointer text-xs text-foreground"
                >
                  {{ t("authDialog.selectAll") }}
                </label>
              </div>
              <p
                v-if="treeRows.length === 0"
                class="cogx-auth-prompt-window__tree-empty px-1 py-0.5 text-xs text-muted-foreground"
              >
                {{ t("permissionEditor.noSubdirs") }}
              </p>
              <div
                v-for="row in treeRows"
                :key="row.entry.path"
                class="cogx-auth-prompt-window__tree-row cogx-tree-row hover:bg-muted/30"
                :style="{ paddingLeft: `${4 + row.depth * 14}px` }"
              >
                <Checkbox
                  :model-value="selectedPaths.has(row.entry.path)"
                  :disabled="busy || selectAll"
                  @update:model-value="toggleSelected(row.entry.path, $event === true)"
                />
                <button
                  v-if="row.entry.is_directory"
                  type="button"
                  class="cogx-auth-prompt-window__tree-toggle flex min-w-0 flex-1 items-center gap-1.5 text-left"
                  :aria-expanded="row.expanded"
                  @click="toggleTreeDir(row.entry.path)"
                >
                  <PhCaretRight
                    class="cogx-auth-prompt-window__tree-caret cogx-tree-row__caret"
                    :class="{ 'cogx-tree-row__caret--expanded': row.expanded }"
                    aria-hidden="true"
                  />
                  <PhFolder class="cogx-tree-row__icon" aria-hidden="true" />
                  <span
                    class="cogx-auth-prompt-window__tree-row-name cogx-tree-row__name text-foreground"
                  >
                    {{ row.entry.name }}/
                  </span>
                  <Spinner
                    v-if="row.loading"
                    class="cogx-auth-prompt-window__tree-spinner cogx-tree-row__spinner"
                  />
                </button>
                <button
                  v-else
                  type="button"
                  class="cogx-auth-prompt-window__tree-toggle flex min-w-0 flex-1 items-center gap-1.5 text-left"
                  @click="toggleSelected(row.entry.path, !selectedPaths.has(row.entry.path))"
                >
                  <span class="cogx-tree-row__spacer"></span>
                  <PhFile class="cogx-tree-row__icon" aria-hidden="true" />
                  <span
                    class="cogx-auth-prompt-window__tree-row-name cogx-tree-row__name text-foreground"
                  >
                    {{ row.entry.name }}
                  </span>
                </button>
              </div>
            </div>
          </section>

          <p
            v-if="errorText !== null"
            class="cogx-auth-prompt-window__error text-xs text-destructive"
          >
            {{ errorText }}
          </p>
        </div>
      </div>

      <div
        class="cogx-auth-prompt-window__footer flex shrink-0 items-center justify-end gap-2 border-t border-border/60 pt-3"
      >
        <Button
          variant="outline"
          bem="cogx-auth-prompt-window__cancel-button"
          :disabled="busy"
          @click="cancel"
        >
          {{ t("authDialog.cancel") }}
        </Button>
        <Button
          bem="cogx-auth-prompt-window__save-button"
          :loading="busy"
          :disabled="loading || record === null"
          @click="save"
        >
          {{ t("authDialog.save") }}
        </Button>
      </div>
    </div>
    <div
      v-else
      class="cogx-auth-prompt-window__missing flex min-h-0 flex-1 items-center justify-center bg-background p-6 text-sm text-muted-foreground"
    >
      {{ t("authPrompt.missingParams") }}
    </div>
  </div>
</template>
