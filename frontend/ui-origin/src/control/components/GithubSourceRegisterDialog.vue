<script setup lang="ts">
// 登记 Github 源弹窗：填写或预填仓库地址，校验并登记到工坊源列表；可在 Github 源页与创建插件源流程共用。

import { ref, watch } from "vue";
import { useI18n } from "vue-i18n";
import type { WorkshopSourceTestResult } from "@cogx/shared/types/WorkshopSourceTestResult";
import { errorDetail } from "@cogx/ui-api";
import { useControlStore } from "@src/control/context";
import { showToast } from "@src/control/toast";
import { Button } from "@src/components/ui/button";
import {
  Dialog,
  DialogContent,
  DialogDescription,
  DialogFooter,
  DialogHeader,
  DialogTitle,
} from "@src/components/ui/dialog";
import { Input } from "@src/components/ui/input";

const props = defineProps<{ open: boolean; initialRepo?: string }>();
const emit = defineEmits<{
  (event: "update:open", value: boolean): void;
  (event: "registered", result: WorkshopSourceTestResult): void;
}>();

const { t } = useI18n();
const store = useControlStore();
const { api } = store.client;

const repo = ref("");
const repoError = ref("");
const submitError = ref("");
const submitting = ref(false);

// 打开弹窗时用外部传入的仓库地址预填，并清理旧错误。
watch(
  () => props.open,
  (open) => {
    if (!open) {
      return;
    }
    repo.value = props.initialRepo?.trim() ?? "";
    repoError.value = "";
    submitError.value = "";
  },
  { immediate: true },
);

function closeDialog(): void {
  if (submitting.value) {
    return;
  }
  emit("update:open", false);
}

// 校验仓库地址并调用宿主登记；成功后刷新源列表并通知父级。
async function submit(): Promise<void> {
  if (submitting.value) {
    return;
  }
  repoError.value = repo.value.trim().length === 0 ? t("workshopGithub.repoRequired") : "";
  submitError.value = "";
  if (repoError.value.length > 0) {
    return;
  }
  submitting.value = true;
  try {
    const result = await api.workshop.source_register({ repo: repo.value.trim() });
    await store.refreshGithubSources();
    showToast(t("workshopPublish.sourceRegistered"), "success");
    emit("registered", result);
    emit("update:open", false);
  } catch (error) {
    submitError.value = errorDetail(error);
  } finally {
    submitting.value = false;
  }
}
</script>

<template>
  <Dialog
    :open="props.open"
    @update:open="
      (value: boolean) => {
        if (!value) {
          closeDialog();
        } else {
          emit('update:open', true);
        }
      }
    "
  >
    <DialogContent class="sm:max-w-lg">
      <DialogHeader>
        <DialogTitle>{{ t("workshopGithub.registerTitle") }}</DialogTitle>
        <DialogDescription>{{ t("workshopGithub.registerDialogDesc") }}</DialogDescription>
      </DialogHeader>
      <div class="cogx-github-register-dialog__form flex flex-col gap-1">
        <span class="cogx-github-register-dialog__label text-xs font-medium text-muted-foreground">
          {{ t("workshopPublish.sourceRepoLabel") }}
          <span class="text-destructive">*</span>
        </span>
        <Input
          v-model="repo"
          class="cogx-github-register-dialog__repo-input"
          :placeholder="t('workshopPublish.sourceRepoPlaceholder')"
          :disabled="submitting"
          @update:model-value="
            () => {
              repoError = '';
              submitError = '';
            }
          "
          @keyup.enter="submit"
        />
        <span v-if="repoError.length > 0" class="text-xs text-destructive">{{ repoError }}</span>
        <span v-else class="text-xs text-muted-foreground">{{
          t("workshopGithub.registerHint")
        }}</span>
        <pre
          v-if="submitError.length > 0"
          class="cogx-github-register-dialog__error cogx-selectable whitespace-pre-wrap break-all text-xs text-destructive"
          >{{ submitError }}</pre>
      </div>
      <DialogFooter class="gap-2">
        <Button
          variant="outline"
          bem="cogx-github-register-dialog__cancel-button"
          :disabled="submitting"
          @click="closeDialog"
        >
          {{ t("common.cancel") }}
        </Button>
        <Button
          bem="cogx-github-register-dialog__confirm-button"
          :loading="submitting"
          @click="submit"
        >
          {{ t("workshopGithub.registerConfirm") }}
        </Button>
      </DialogFooter>
    </DialogContent>
  </Dialog>
</template>
