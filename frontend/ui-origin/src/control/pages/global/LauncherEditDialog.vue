<script setup lang="ts">
// 程序启动器编辑弹窗：展示扫描得到的原始信息，编辑名称、图标、参数与可打开能力。

import { computed, ref, watch } from "vue";
import { useI18n } from "vue-i18n";
import { PhRocketLaunch } from "@phosphor-icons/vue";
import type { LauncherUpdateParams } from "@cogx/shared/types/LauncherUpdateParams";
import type { LauncherView } from "@cogx/shared/types/LauncherView";
import { launcherIconUrl } from "@src/ui/launcher-icon";
import { Button } from "@src/components/ui/button";
import { Checkbox } from "@src/components/ui/checkbox";
import {
  Dialog,
  DialogContent,
  DialogDescription,
  DialogFooter,
  DialogHeader,
  DialogTitle,
} from "@src/components/ui/dialog";
import { Input } from "@src/components/ui/input";
import { Label } from "@src/components/ui/label";

const props = defineProps<{
  launcher: LauncherView | null;
  saving?: boolean;
}>();

const emit = defineEmits<{
  "update:open": [open: boolean];
  save: [params: LauncherUpdateParams];
}>();

const { t } = useI18n();

const name = ref("");
const icon = ref("");
const args = ref("");
const openDirectory = ref(false);
const openFilesText = ref("");
const iconPreview = computed(() => launcherIconUrl(icon.value));

watch(
  () => props.launcher,
  (launcher) => {
    if (launcher === null) {
      return;
    }
    name.value = launcher.name;
    icon.value = launcher.icon ?? "";
    args.value = launcher.args;
    openDirectory.value = launcher.open_directory;
    openFilesText.value = launcher.open_files.join(", ");
  },
  { immediate: true },
);

function sourceLabel(source: LauncherView["sources"][number]): string {
  return t(`globalLaunchers.source.${source}`);
}

// 来源列表拼成一行展示（一个程序可被多个来源命中）。
function sourcesLabel(sources: LauncherView["sources"]): string {
  return sources.map(sourceLabel).join(" · ");
}

function kindLabel(kind: LauncherView["kind"]): string {
  return t(`globalLaunchers.kind.${kind}`);
}

// 解析逗号或空白分隔的后缀列表，去重后交给后端规范化。
function parseExtensions(text: string): string[] {
  const values: string[] = [];
  for (const part of text.split(/[,，\s]+/)) {
    const trimmed = part.trim();
    if (trimmed.length > 0 && !values.includes(trimmed)) {
      values.push(trimmed);
    }
  }
  return values;
}

function closeDialog(): void {
  emit("update:open", false);
}

function submit(): void {
  const current = props.launcher;
  if (current === null || name.value.trim().length === 0 || props.saving === true) {
    return;
  }
  emit("save", {
    launcher_id: current.launcher_id,
    name: name.value.trim(),
    icon: icon.value.trim(),
    args: args.value.trim(),
    open_directory: openDirectory.value,
    open_files: parseExtensions(openFilesText.value),
  });
}
</script>

<template>
  <Dialog
    :open="launcher !== null"
    @update:open="
      (open: boolean) => {
        if (!open) {
          closeDialog();
        }
      }
    "
  >
    <DialogContent bem="cogx-launcher-edit-dialog" class="sm:max-w-lg">
      <DialogHeader>
        <DialogTitle>{{ t("globalLaunchers.editTitle") }}</DialogTitle>
        <DialogDescription>{{ t("globalLaunchers.editDesc") }}</DialogDescription>
      </DialogHeader>
      <div v-if="launcher !== null" class="cogx-launcher-edit-dialog__body flex flex-col gap-3">
        <div
          class="cogx-launcher-edit-dialog__info grid gap-1 rounded-lg border border-border/70 bg-muted/20 px-3 py-2 text-xs"
        >
          <div class="cogx-launcher-edit-dialog__info-row flex gap-2">
            <span class="w-20 shrink-0 text-muted-foreground">{{
              t("globalLaunchers.infoId")
            }}</span>
            <span class="cogx-selectable break-all text-foreground">{{
              launcher.launcher_id
            }}</span>
          </div>
          <div class="cogx-launcher-edit-dialog__info-row flex gap-2">
            <span class="w-20 shrink-0 text-muted-foreground">{{
              t("globalLaunchers.infoSource")
            }}</span>
            <span class="text-foreground">
              {{ sourcesLabel(launcher.sources) }} · {{ kindLabel(launcher.kind) }}
            </span>
          </div>
          <div class="cogx-launcher-edit-dialog__info-row flex gap-2">
            <span class="w-20 shrink-0 text-muted-foreground">{{
              t("globalLaunchers.infoTarget")
            }}</span>
            <span class="cogx-selectable break-all text-foreground">{{ launcher.target }}</span>
          </div>
          <div
            v-if="launcher.install_dir !== null && launcher.install_dir.length > 0"
            class="cogx-launcher-edit-dialog__info-row flex gap-2"
          >
            <span class="w-20 shrink-0 text-muted-foreground">{{
              t("globalLaunchers.infoInstallDir")
            }}</span>
            <span class="cogx-selectable break-all text-foreground">{{
              launcher.install_dir
            }}</span>
          </div>
          <div
            v-if="launcher.publisher !== null && launcher.publisher.length > 0"
            class="cogx-launcher-edit-dialog__info-row flex gap-2"
          >
            <span class="w-20 shrink-0 text-muted-foreground">{{
              t("globalLaunchers.infoPublisher")
            }}</span>
            <span class="text-foreground">{{ launcher.publisher }}</span>
          </div>
          <div
            v-if="launcher.version !== null && launcher.version.length > 0"
            class="cogx-launcher-edit-dialog__info-row flex gap-2"
          >
            <span class="w-20 shrink-0 text-muted-foreground">{{
              t("globalLaunchers.infoVersion")
            }}</span>
            <span class="text-foreground">{{ launcher.version }}</span>
          </div>
        </div>
        <div class="cogx-launcher-edit-dialog__field flex flex-col gap-1">
          <Label for="cogx-launcher-edit-name">{{ t("globalLaunchers.fieldName") }}</Label>
          <Input
            id="cogx-launcher-edit-name"
            v-model="name"
            class="cogx-launcher-edit-dialog__input"
            :disabled="saving === true"
          />
        </div>
        <div class="cogx-launcher-edit-dialog__field flex flex-col gap-1">
          <Label for="cogx-launcher-edit-icon">{{ t("globalLaunchers.fieldIcon") }}</Label>
          <div class="cogx-launcher-edit-dialog__icon-row flex items-center gap-2">
            <span
              class="cogx-launcher-edit-dialog__icon-preview flex size-9 shrink-0 items-center justify-center overflow-hidden rounded-md border border-border/70 bg-muted/40"
            >
              <img
                v-if="iconPreview !== null"
                :src="iconPreview"
                alt=""
                class="size-7 object-contain"
              />
              <PhRocketLaunch v-else class="size-4 text-muted-foreground" />
            </span>
            <Input
              id="cogx-launcher-edit-icon"
              v-model="icon"
              class="cogx-launcher-edit-dialog__input flex-1"
              :placeholder="t('globalLaunchers.fieldIconPlaceholder')"
              :disabled="saving === true"
            />
          </div>
        </div>
        <div class="cogx-launcher-edit-dialog__field flex flex-col gap-1">
          <Label for="cogx-launcher-edit-args">{{ t("globalLaunchers.fieldArgs") }}</Label>
          <Input
            id="cogx-launcher-edit-args"
            v-model="args"
            class="cogx-launcher-edit-dialog__input"
            :placeholder="t('globalLaunchers.fieldArgsPlaceholder')"
            :disabled="saving === true"
          />
          <p class="cogx-launcher-edit-dialog__hint text-xs text-muted-foreground">
            {{ t("globalLaunchers.fieldArgsHint") }}
          </p>
        </div>
        <div class="cogx-launcher-edit-dialog__field flex items-center gap-2">
          <Checkbox
            id="cogx-launcher-edit-directory"
            :model-value="openDirectory"
            :disabled="saving === true"
            @update:model-value="openDirectory = $event === true"
          />
          <Label for="cogx-launcher-edit-directory">{{
            t("globalLaunchers.fieldOpenDirectory")
          }}</Label>
        </div>
        <div class="cogx-launcher-edit-dialog__field flex flex-col gap-1">
          <Label for="cogx-launcher-edit-files">{{ t("globalLaunchers.fieldOpenFiles") }}</Label>
          <Input
            id="cogx-launcher-edit-files"
            v-model="openFilesText"
            class="cogx-launcher-edit-dialog__input"
            :placeholder="t('globalLaunchers.fieldOpenFilesPlaceholder')"
            :disabled="saving === true"
          />
          <p class="cogx-launcher-edit-dialog__hint text-xs text-muted-foreground">
            {{ t("globalLaunchers.fieldOpenFilesHint") }}
          </p>
        </div>
      </div>
      <DialogFooter class="gap-2">
        <Button
          variant="outline"
          bem="cogx-launcher-edit-dialog__cancel-button"
          :disabled="saving === true"
          @click="closeDialog"
        >
          {{ t("common.cancel") }}
        </Button>
        <Button
          bem="cogx-launcher-edit-dialog__save-button"
          :loading="saving === true"
          @click="submit"
        >
          {{ t("common.save") }}
        </Button>
      </DialogFooter>
    </DialogContent>
  </Dialog>
</template>
