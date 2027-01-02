<script setup lang="ts">
// 工坊本地插件选择器：带搜索的下拉面板，按标题、标识与来源过滤候选插件。

import { computed, nextTick, ref } from "vue";
import { useI18n } from "vue-i18n";
import { PhCaretDown, PhMagnifyingGlass } from "@phosphor-icons/vue";
import type { WorkshopPublishCandidate } from "@cogx/shared/types/WorkshopPublishCandidate";
import { Badge } from "@src/components/ui/badge";
import { Button } from "@src/components/ui/button";
import { Input } from "@src/components/ui/input";
import { candidateKeyOf } from "@src/control/workshop-candidate";

const props = defineProps<{
  candidates: WorkshopPublishCandidate[];
  modelValue: string;
  disabled?: boolean;
  placeholder: string;
}>();
const emit = defineEmits<{ (event: "update:modelValue", value: string): void }>();

const { t } = useI18n();
const open = ref(false);
const search = ref("");
const searchInput = ref<{ focus: () => void } | null>(null);

const selected = computed(
  () =>
    props.candidates.find((candidate) => candidateKeyOf(candidate) === props.modelValue) ?? null,
);
const filtered = computed(() => {
  const keyword = search.value.trim().toLowerCase();
  if (keyword.length === 0) {
    return props.candidates;
  }
  return props.candidates.filter((candidate) => {
    const haystack = [
      candidate.title,
      candidate.plugin_name,
      candidate.plugin_id,
      candidate.version,
      candidate.source_title,
    ]
      .join(" ")
      .toLowerCase();
    return haystack.includes(keyword);
  });
});

function toggle(): void {
  if (props.disabled === true) {
    return;
  }
  open.value = !open.value;
  if (open.value) {
    search.value = "";
    void nextTick(() => {
      searchInput.value?.focus();
    });
  }
}

function close(): void {
  open.value = false;
}

function choose(candidate: WorkshopPublishCandidate): void {
  emit("update:modelValue", candidateKeyOf(candidate));
  open.value = false;
}
</script>

<template>
  <div class="cogx-workshop-plugin-picker relative">
    <Button
      variant="outline"
      bem="cogx-workshop-plugin-picker__trigger"
      class="w-full justify-between"
      :disabled="disabled === true"
      :aria-expanded="open"
      @click="toggle"
    >
      <span
        class="cogx-workshop-plugin-picker__value truncate text-left"
        :class="selected === null ? 'text-muted-foreground' : ''"
      >
        {{
          selected !== null
            ? `${selected.title || selected.plugin_name} (${selected.version})`
            : placeholder
        }}
      </span>
      <PhCaretDown class="size-4 shrink-0 opacity-60" aria-hidden="true" />
    </Button>
    <template v-if="open">
      <div class="cogx-workshop-plugin-picker__backdrop fixed inset-0 z-40" @click="close" />
      <div
        class="cogx-workshop-plugin-picker__panel absolute top-full left-0 z-50 mt-1 flex max-h-80 w-full flex-col gap-1 rounded-md border border-border bg-popover p-1 shadow-md"
      >
        <div class="cogx-workshop-plugin-picker__search relative px-1 pt-1">
          <PhMagnifyingGlass
            class="pointer-events-none absolute top-1/2 left-3 size-3.5 -translate-y-1/2 text-muted-foreground"
            aria-hidden="true"
          />
          <Input
            ref="searchInput"
            v-model="search"
            class="cogx-workshop-plugin-picker__search-input h-8 pl-7 text-xs"
            :placeholder="t('workshopPublish.pluginPickerSearchPlaceholder')"
          />
        </div>
        <div class="cogx-workshop-plugin-picker__list flex min-h-0 flex-1 flex-col overflow-y-auto">
          <span
            v-if="filtered.length === 0"
            class="cogx-workshop-plugin-picker__empty px-2 py-2 text-xs text-muted-foreground"
          >
            {{ t("workshopPublish.pluginPickerNoMatch") }}
          </span>
          <button
            v-for="candidate in filtered"
            :key="candidateKeyOf(candidate)"
            type="button"
            class="cogx-workshop-plugin-picker__option flex w-full flex-col gap-0.5 rounded-sm px-2 py-1.5 text-left hover:bg-accent"
            :class="candidateKeyOf(candidate) === modelValue ? 'bg-accent' : ''"
            @click="choose(candidate)"
          >
            <span class="flex flex-wrap items-center gap-1.5">
              <span class="text-sm font-medium text-foreground">
                {{ candidate.title || candidate.plugin_name }}
              </span>
              <Badge variant="secondary">{{ candidate.version }}</Badge>
              <Badge :variant="candidate.publishable ? 'outline' : 'destructive'">
                {{
                  candidate.publishable
                    ? t("workshopPublish.candidatePublishable")
                    : t("workshopPublish.candidateProblems", { count: candidate.problems.length })
                }}
              </Badge>
            </span>
            <span class="text-xs text-muted-foreground">{{ candidate.source_title }}</span>
          </button>
        </div>
      </div>
    </template>
  </div>
</template>
