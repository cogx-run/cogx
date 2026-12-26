<script setup lang="ts">
// 作品授权编辑器：展开后读取授权记录与插件声明，逐条批准网络、工作区目录、外部静态资源与配额。

import { computed, ref } from "vue";
import { useI18n } from "vue-i18n";
import type { AuthRecord } from "@cogx/shared/types/AuthRecord";
import type { PluginPermissions } from "@cogx/shared/types/PluginPermissions";
import { errorMessage } from "@cogx/ui-api";
import { useControlStore } from "@src/control/context";

const props = defineProps<{ workspaceId: string; pluginId: string }>();
const { t } = useI18n();
const store = useControlStore();
const api = store.client.api;

// 默认授权记录：未授权 + 1024 MB，加载前占位使用。
function defaultRecord(): AuthRecord {
  return {
    network: [],
    workspace: { read: [], write: [] },
    csp: { static: false },
    quota_mb: 1024,
  };
}

const loaded = ref(false);
const loading = ref(false);
const record = ref<AuthRecord>(defaultRecord());
const declared = ref<PluginPermissions | null>(null);
const isWeblet = ref(false);
const browsePath = ref("");
const dirs = ref<string[]>([]);
const message = ref<string | null>(null);
const messageIsError = ref(false);
const quotaValue = ref("1024");

const declaredNetwork = computed(() => declared.value?.network ?? []);
const declaredWorkspace = computed(() => declared.value?.workspace ?? []);
const cspStatic = computed(() => declared.value?.csp?.static ?? null);
const networkItems = computed(() =>
  declaredNetwork.value.map((item) => ({
    ...item,
    host: item.host.trim().toLowerCase(),
  })),
);
const hasRead = computed(() => declaredWorkspace.value.some((item) => item.access === "read"));
const hasWrite = computed(() => declaredWorkspace.value.some((item) => item.access === "write"));
const cspReason = computed(() => {
  const declaredStatic = cspStatic.value;
  if (declaredStatic === null) {
    return "";
  }
  const reason = declaredStatic.reason;
  if (reason !== null && reason !== undefined && reason.length > 0) {
    return t("permissionEditor.authorReason", { reason });
  }
  return t("permissionEditor.noReason");
});
const webletWorkspaceWarning = computed(() => isWeblet.value && declaredWorkspace.value.length > 0);
const webletNetworkWarning = computed(() => isWeblet.value && declaredNetwork.value.length > 0);

// 取相对目录路径的最后一段用于展示。
function displayName(path: string): string {
  if (path.length === 0) {
    return t("permissionEditor.workspaceRoot");
  }
  const segments = path.split("/");
  return segments[segments.length - 1] ?? path;
}

// 推平父目录路径；根目录返回空串。
function parentPath(path: string): string {
  const index = path.lastIndexOf("/");
  if (index === -1) {
    return "";
  }
  return path.slice(0, index);
}

function reasonText(reason: string | null | undefined): string {
  if (reason !== null && reason !== undefined && reason.length > 0) {
    return reason;
  }
  return t("permissionEditor.noReason");
}

function setNotice(text: string): void {
  message.value = text;
  messageIsError.value = false;
}

function setError(text: string): void {
  message.value = text;
  messageIsError.value = true;
}

function hasGrant(access: "read" | "write", path: string): boolean {
  const grants = access === "read" ? record.value.workspace.read : record.value.workspace.write;
  return grants.includes(path);
}

async function loadDirs(path: string): Promise<void> {
  browsePath.value = path;
  const result = await api.permission.list_dirs({ workspace_id: props.workspaceId, path });
  dirs.value = result.dirs;
}

async function load(): Promise<void> {
  loading.value = true;
  message.value = null;
  messageIsError.value = false;
  try {
    const [recordResult, detail] = await Promise.all([
      api.permission.detail({ workspace_id: props.workspaceId, plugin_id: props.pluginId }),
      api.plugin.detail({ workspace_id: props.workspaceId, plugin_id: props.pluginId }),
    ]);
    record.value = recordResult.record;
    quotaValue.value = String(recordResult.record.quota_mb);
    declared.value = detail.plugin.meta?.permissions ?? null;
    isWeblet.value = detail.plugin.meta?.weblet != null;
    await loadDirs(browsePath.value);
    loaded.value = true;
  } catch (error) {
    setError(errorMessage(error));
  } finally {
    loading.value = false;
  }
}

async function run(operation: () => Promise<void>): Promise<void> {
  try {
    await operation();
  } catch (error) {
    setError(errorMessage(error));
  }
}

function onToggle(event: Event): void {
  const target = event.target;
  if (!(target instanceof HTMLDetailsElement)) {
    return;
  }
  if (target.open && !loaded.value && !loading.value) {
    void load();
  }
}

async function toggleNetwork(host: string, event: Event): Promise<void> {
  const target = event.target;
  if (!(target instanceof HTMLInputElement)) {
    return;
  }
  const allowed = target.checked;
  await run(async () => {
    const result = await api.permission.set({
      workspace_id: props.workspaceId,
      plugin_id: props.pluginId,
      network: { host, allowed },
    });
    record.value = result.record;
    setNotice(t("permissionEditor.networkUpdated", { host }));
  });
  target.checked = record.value.network.includes(host);
}

async function revokeGrant(access: "read" | "write", directory: string): Promise<void> {
  await run(async () => {
    const result = await api.permission.set({
      workspace_id: props.workspaceId,
      plugin_id: props.pluginId,
      workspace: { access, path: directory, allowed: false },
    });
    record.value = result.record;
    setNotice(t("permissionEditor.revokedNotice", { access, dir: displayName(directory) }));
  });
}

async function navigate(path: string): Promise<void> {
  await run(async () => {
    await loadDirs(path);
    message.value = null;
    messageIsError.value = false;
  });
}

function goUp(): void {
  void navigate(parentPath(browsePath.value));
}

function enterDir(directory: string): void {
  void navigate(directory);
}

async function grant(access: "read" | "write"): Promise<void> {
  const path = browsePath.value;
  await run(async () => {
    const result = await api.permission.set({
      workspace_id: props.workspaceId,
      plugin_id: props.pluginId,
      workspace: { access, path, allowed: true },
    });
    record.value = result.record;
    setNotice(
      t(access === "read" ? "permissionEditor.readGranted" : "permissionEditor.writeGranted", {
        dir: displayName(path),
      }),
    );
  });
}

function grantRead(): void {
  void grant("read");
}

function grantWrite(): void {
  void grant("write");
}

async function toggleCsp(event: Event): Promise<void> {
  const target = event.target;
  if (!(target instanceof HTMLInputElement)) {
    return;
  }
  const allowed = target.checked;
  await run(async () => {
    const result = await api.permission.set({
      workspace_id: props.workspaceId,
      plugin_id: props.pluginId,
      csp: { static: allowed },
    });
    record.value = result.record;
    setNotice(t("permissionEditor.cspStaticUpdated"));
  });
  target.checked = record.value.csp.static;
}

async function saveQuota(): Promise<void> {
  const quota = Number.parseInt(quotaValue.value, 10);
  if (!Number.isFinite(quota) || quota < 1) {
    setError(t("permissionEditor.quotaInvalid"));
    return;
  }
  await run(async () => {
    const result = await api.permission.set({
      workspace_id: props.workspaceId,
      plugin_id: props.pluginId,
      quota_mb: quota,
    });
    record.value = result.record;
    quotaValue.value = String(result.record.quota_mb);
    setNotice(t("permissionEditor.quotaUpdated", { quota }));
  });
}
</script>

<template>
  <details class="mt-1 rounded border border-border bg-muted/50 px-2 py-1" @toggle="onToggle">
    <summary class="cursor-pointer select-none text-xs text-foreground">
      {{ t("permissionEditor.summary") }}
    </summary>
    <div class="mt-2 flex flex-col gap-2 text-xs">
      <template v-if="!loaded">
        <p class="text-muted-foreground">
          {{ loading ? t("permissionEditor.loadingPerm") : t("permissionEditor.expandToLoad") }}
        </p>
        <p v-if="message !== null" :class="messageIsError ? 'text-destructive' : 'text-primary'">
          {{ message }}
        </p>
      </template>

      <template v-else>
        <p v-if="webletWorkspaceWarning" class="text-xs text-destructive">
          {{ t("permissionEditor.webletWorkspaceWarning") }}
        </p>
        <p v-if="webletNetworkWarning" class="text-xs text-destructive">
          {{ t("permissionEditor.webletNetworkWarning") }}
        </p>

        <div class="flex flex-col gap-1">
          <p class="font-medium text-foreground">{{ t("permissionEditor.network") }}</p>
          <p v-if="networkItems.length === 0" class="text-muted-foreground">
            {{ t("permissionEditor.noNetwork") }}
          </p>
          <label v-for="item in networkItems" :key="item.host" class="flex items-start gap-1.5">
            <input
              type="checkbox"
              :checked="record.network.includes(item.host)"
              @change="toggleNetwork(item.host, $event)"
            />
            <span class="flex flex-col">
              <span class="text-foreground">{{ item.host }}</span>
              <span class="text-xs text-muted-foreground">{{ reasonText(item.reason) }}</span>
            </span>
          </label>
        </div>

        <div class="flex flex-col gap-1">
          <p class="font-medium text-foreground">{{ t("permissionEditor.workspaceFiles") }}</p>
          <p v-if="declaredWorkspace.length === 0" class="text-muted-foreground">
            {{ t("permissionEditor.noWorkspacePerm") }}
          </p>
          <template v-else>
            <p
              v-for="(item, index) in declaredWorkspace"
              :key="`${item.access}-${index}`"
              class="text-xs text-muted-foreground"
            >
              {{
                t("permissionEditor.declared", {
                  access: item.access,
                  reason: t("permissionEditor.reasonSuffix", {
                    reason: reasonText(item.reason),
                  }),
                })
              }}
            </p>

            <template v-if="record.workspace.read.length > 0">
              <p class="text-muted-foreground">{{ t("permissionEditor.readGrants") }}</p>
              <div
                v-for="directory in record.workspace.read"
                :key="`read-${directory}`"
                class="flex items-center justify-between gap-1"
              >
                <span class="truncate text-foreground">
                  {{
                    t("permissionEditor.accessGrant", {
                      access: "read",
                      dir: displayName(directory),
                    })
                  }}
                </span>
                <button
                  type="button"
                  class="shrink-0 rounded border border-destructive/40 px-1.5 py-0.5 text-xs text-destructive hover:bg-destructive/10"
                  @click="revokeGrant('read', directory)"
                >
                  {{ t("permissionEditor.remove") }}
                </button>
              </div>
            </template>

            <template v-if="record.workspace.write.length > 0">
              <p class="text-muted-foreground">{{ t("permissionEditor.writeGrants") }}</p>
              <div
                v-for="directory in record.workspace.write"
                :key="`write-${directory}`"
                class="flex items-center justify-between gap-1"
              >
                <span class="truncate text-foreground">
                  {{
                    t("permissionEditor.accessGrant", {
                      access: "write",
                      dir: displayName(directory),
                    })
                  }}
                </span>
                <button
                  type="button"
                  class="shrink-0 rounded border border-destructive/40 px-1.5 py-0.5 text-xs text-destructive hover:bg-destructive/10"
                  @click="revokeGrant('write', directory)"
                >
                  {{ t("permissionEditor.remove") }}
                </button>
              </div>
            </template>

            <div class="mt-1 flex flex-col gap-1 rounded border border-border bg-card p-1.5">
              <div class="flex items-center justify-between gap-1">
                <span class="truncate text-foreground">
                  {{ t("permissionEditor.browsing", { dir: displayName(browsePath) }) }}
                </span>
                <div class="flex shrink-0 gap-1">
                  <button
                    v-if="browsePath.length > 0"
                    type="button"
                    class="rounded border border-border bg-card px-1.5 py-0.5 text-xs text-foreground hover:border-primary"
                    @click="goUp"
                  >
                    {{ t("permissionEditor.up") }}
                  </button>
                  <button
                    v-if="hasRead && !hasGrant('read', browsePath)"
                    type="button"
                    class="rounded border border-ring px-1.5 py-0.5 text-xs text-accent-foreground hover:bg-muted"
                    @click="grantRead"
                  >
                    {{ t("permissionEditor.grantRead") }}
                  </button>
                  <button
                    v-if="hasWrite && !hasGrant('write', browsePath)"
                    type="button"
                    class="rounded border border-ring px-1.5 py-0.5 text-xs text-accent-foreground hover:bg-muted"
                    @click="grantWrite"
                  >
                    {{ t("permissionEditor.grantWrite") }}
                  </button>
                </div>
              </div>
              <p v-if="dirs.length === 0" class="text-xs text-muted-foreground">
                {{ t("permissionEditor.noSubdirs") }}
              </p>
              <button
                v-for="directory in dirs"
                :key="directory"
                type="button"
                class="truncate text-left text-xs text-foreground hover:text-accent-foreground"
                @click="enterDir(directory)"
              >
                {{ displayName(directory) }}/
              </button>
            </div>
          </template>
        </div>

        <div v-if="cspStatic !== null" class="flex flex-col gap-1">
          <p class="font-medium text-foreground">{{ t("permissionEditor.cspStatic") }}</p>
          <p class="text-xs text-muted-foreground">{{ cspReason }}</p>
          <label class="flex items-center gap-1.5">
            <input type="checkbox" :checked="record.csp.static" @change="toggleCsp($event)" />
            <span class="text-foreground">{{ t("permissionEditor.cspStaticLabel") }}</span>
          </label>
          <p class="text-xs text-destructive">{{ t("permissionEditor.cspStaticWarning") }}</p>
          <p class="text-xs text-muted-foreground">
            {{ t("permissionEditor.cspStaticReloadHint") }}
          </p>
        </div>

        <div class="flex items-center gap-1.5">
          <span class="text-foreground">{{ t("permissionEditor.quotaLabel") }}</span>
          <input
            v-model="quotaValue"
            type="number"
            min="1"
            class="w-20 rounded border border-border bg-card px-1 py-0.5 text-xs text-foreground"
          />
          <button
            type="button"
            class="rounded border border-border bg-card px-1.5 py-0.5 text-xs text-foreground hover:border-primary"
            @click="saveQuota"
          >
            {{ t("permissionEditor.save") }}
          </button>
        </div>

        <p v-if="message !== null" :class="messageIsError ? 'text-destructive' : 'text-primary'">
          {{ message }}
        </p>
      </template>
    </div>
  </details>
</template>
