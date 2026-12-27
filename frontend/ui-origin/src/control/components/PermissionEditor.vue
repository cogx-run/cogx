<script setup lang="ts">
// 插件授权编辑器：展开后读取授权记录与插件声明，逐条批准网络、工作区目录、外部静态资源与配额。

import { computed, ref } from "vue";
import { useI18n } from "vue-i18n";
import type { AuthRecord } from "@cogx/shared/types/AuthRecord";
import type { PluginPermissions } from "@cogx/shared/types/PluginPermissions";
import { errorMessage } from "@cogx/ui-api";
import { useControlStore } from "@src/control/context";
import {
  Accordion,
  AccordionContent,
  AccordionItem,
  AccordionTrigger,
} from "@src/components/ui/accordion";
import { Button } from "@src/components/ui/button";
import { Card, CardContent } from "@src/components/ui/card";
import { Checkbox } from "@src/components/ui/checkbox";
import { Input } from "@src/components/ui/input";
import { Label } from "@src/components/ui/label";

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
const busy = ref(false);
const openSection = ref<string | undefined>(undefined);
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
  if (busy.value) {
    return;
  }
  busy.value = true;
  try {
    await operation();
  } catch (error) {
    setError(errorMessage(error));
  } finally {
    busy.value = false;
  }
}

// 首次展开授权面板时再按需加载记录与插件声明。
function onAccordionChange(value: string | string[] | undefined): void {
  const next = Array.isArray(value) ? value[0] : value;
  openSection.value = next;
  if (next === "permissions" && !loaded.value && !loading.value) {
    void load();
  }
}

async function toggleNetwork(host: string, allowed: boolean): Promise<void> {
  await run(async () => {
    const result = await api.permission.set({
      workspace_id: props.workspaceId,
      plugin_id: props.pluginId,
      network: { host, allowed },
    });
    record.value = result.record;
    setNotice(t("permissionEditor.networkUpdated", { host }));
  });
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

async function toggleCsp(allowed: boolean): Promise<void> {
  await run(async () => {
    const result = await api.permission.set({
      workspace_id: props.workspaceId,
      plugin_id: props.pluginId,
      csp: { static: allowed },
    });
    record.value = result.record;
    setNotice(t("permissionEditor.cspStaticUpdated"));
  });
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
  <Accordion
    type="single"
    collapsible
    :model-value="openSection"
    class="mt-1 rounded-lg border border-border bg-muted/50 px-3"
    @update:model-value="onAccordionChange"
  >
    <AccordionItem value="permissions" class="border-b-0">
      <AccordionTrigger class="py-2 text-xs hover:no-underline">
        {{ t("permissionEditor.summary") }}
      </AccordionTrigger>
      <AccordionContent class="flex flex-col gap-2 pb-2 text-xs">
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
              <Checkbox
                :model-value="record.network.includes(item.host)"
                :disabled="busy"
                class="mt-0.5"
                @update:model-value="(checked) => toggleNetwork(item.host, checked === true)"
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
                  <Button
                    variant="outline"
                    size="xs"
                    class="shrink-0 text-destructive hover:text-destructive"
                    :disabled="busy"
                    @click="revokeGrant('read', directory)"
                  >
                    {{ t("permissionEditor.remove") }}
                  </Button>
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
                  <Button
                    variant="outline"
                    size="xs"
                    class="shrink-0 text-destructive hover:text-destructive"
                    :disabled="busy"
                    @click="revokeGrant('write', directory)"
                  >
                    {{ t("permissionEditor.remove") }}
                  </Button>
                </div>
              </template>

              <Card class="mt-1 gap-0 py-1.5 shadow-none">
                <CardContent class="flex flex-col gap-1 px-1.5">
                  <div class="flex items-center justify-between gap-1">
                    <span class="truncate text-foreground">
                      {{ t("permissionEditor.browsing", { dir: displayName(browsePath) }) }}
                    </span>
                    <div class="flex shrink-0 gap-1">
                      <Button
                        v-if="browsePath.length > 0"
                        variant="outline"
                        size="xs"
                        :disabled="busy"
                        @click="goUp"
                      >
                        {{ t("permissionEditor.up") }}
                      </Button>
                      <Button
                        v-if="hasRead && !hasGrant('read', browsePath)"
                        variant="outline"
                        size="xs"
                        :disabled="busy"
                        @click="grantRead"
                      >
                        {{ t("permissionEditor.grantRead") }}
                      </Button>
                      <Button
                        v-if="hasWrite && !hasGrant('write', browsePath)"
                        variant="outline"
                        size="xs"
                        :disabled="busy"
                        @click="grantWrite"
                      >
                        {{ t("permissionEditor.grantWrite") }}
                      </Button>
                    </div>
                  </div>
                  <p v-if="dirs.length === 0" class="text-xs text-muted-foreground">
                    {{ t("permissionEditor.noSubdirs") }}
                  </p>
                  <Button
                    v-for="directory in dirs"
                    :key="directory"
                    variant="ghost"
                    size="xs"
                    class="justify-start px-1"
                    :disabled="busy"
                    @click="enterDir(directory)"
                  >
                    {{ displayName(directory) }}/
                  </Button>
                </CardContent>
              </Card>
            </template>
          </div>

          <div v-if="cspStatic !== null" class="flex flex-col gap-1">
            <p class="font-medium text-foreground">{{ t("permissionEditor.cspStatic") }}</p>
            <p class="text-xs text-muted-foreground">{{ cspReason }}</p>
            <div class="flex items-center gap-1.5">
              <Checkbox
                id="cogx-permission-csp"
                :model-value="record.csp.static"
                :disabled="busy"
                @update:model-value="(checked) => toggleCsp(checked === true)"
              />
              <Label for="cogx-permission-csp" class="cursor-pointer text-xs font-normal">
                {{ t("permissionEditor.cspStaticLabel") }}
              </Label>
            </div>
            <p class="text-xs text-destructive">{{ t("permissionEditor.cspStaticWarning") }}</p>
            <p class="text-xs text-muted-foreground">
              {{ t("permissionEditor.cspStaticReloadHint") }}
            </p>
          </div>

          <div class="flex items-center gap-1.5">
            <span class="text-foreground">{{ t("permissionEditor.quotaLabel") }}</span>
            <Input
              v-model="quotaValue"
              type="number"
              min="1"
              class="h-7 w-20 px-2 py-0.5 text-xs"
              :disabled="busy"
            />
            <Button variant="outline" size="xs" :loading="busy" @click="saveQuota">
              {{ t("permissionEditor.save") }}
            </Button>
          </div>

          <p v-if="message !== null" :class="messageIsError ? 'text-destructive' : 'text-primary'">
            {{ message }}
          </p>
        </template>
      </AccordionContent>
    </AccordionItem>
  </Accordion>
</template>
