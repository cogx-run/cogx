<script setup lang="ts">
// CogX 工坊 → 单个挂载源：只读展示该源扫描到的插件与目录入口。

import { computed, onMounted, ref } from "vue";
import { useI18n } from "vue-i18n";
import { useControlStore } from "@src/control/context";
import { useToastNotice } from "@src/control/composables/useToastNotice";
import { errorMessage } from "@cogx/ui-api";
import { Badge } from "@src/components/ui/badge";
import { Button } from "@src/components/ui/button";
import { Card, CardContent } from "@src/components/ui/card";
import { Input } from "@src/components/ui/input";
import EmptyState from "@src/components/common/EmptyState.vue";
import PageShell from "@src/components/common/PageShell.vue";
import SectionCard from "@src/components/common/SectionCard.vue";

const props = defineProps<{ sourceId: string }>();
const { t } = useI18n();
const store = useControlStore();
const { api } = store.client;
const { mountSources } = store;
const notice = useToastNotice();
const search = ref("");
const opening = ref(false);

const source = computed(
  () => mountSources.value.find((item) => item.source_id === props.sourceId) ?? null,
);
const filteredPlugins = computed(() => {
  const list = source.value?.plugins ?? [];
  const needle = search.value.trim().toLowerCase();
  if (needle.length === 0) {
    return list;
  }
  return list.filter((plugin) =>
    `${plugin.plugin_name} ${plugin.title} ${plugin.description}`.toLowerCase().includes(needle),
  );
});

async function openDir(): Promise<void> {
  if (opening.value || source.value === null) {
    return;
  }
  opening.value = true;
  try {
    await api.source.mount.open_dir({ source_id: source.value.source_id });
  } catch (error) {
    notice.value = errorMessage(error);
  } finally {
    opening.value = false;
  }
}

onMounted(() => {
  void store.refreshMountSources();
});
</script>

<template>
  <PageShell :title="source?.path ?? sourceId" :description="t('workshopMountSource.desc')">
    <SectionCard v-if="source === null">
      <EmptyState :title="t('workshopMountSource.missing')" />
    </SectionCard>
    <template v-else>
      <SectionCard>
        <div class="flex flex-wrap items-center justify-between gap-2">
          <div class="flex min-w-0 flex-col gap-0.5">
            <span class="cogx-selectable break-all text-sm font-medium text-foreground">
              {{ source.path }}
            </span>
            <span class="text-xs text-muted-foreground">
              {{ source.source_id }} ·
              {{ t("workshopMountSource.total", { count: source.plugins.length }) }}
            </span>
          </div>
          <div class="flex items-center gap-2">
            <Badge :variant="source.available ? 'secondary' : 'destructive'">
              {{ source.available ? t("workshopMount.available") : t("workshopMount.unavailable") }}
            </Badge>
            <Button variant="outline" :loading="opening" @click="openDir">
              {{ t("workshopMountSource.openDir") }}
            </Button>
          </div>
        </div>
        <Input
          v-model="search"
          class="max-w-sm"
          :placeholder="t('workshopMountSource.searchPlaceholder')"
        />
      </SectionCard>
      <SectionCard>
        <EmptyState v-if="filteredPlugins.length === 0" :title="t('workshopMountSource.empty')" />
        <div v-else class="grid gap-2 sm:grid-cols-2">
          <Card
            v-for="plugin in filteredPlugins"
            :key="plugin.plugin_name"
            class="gap-0 border-border/70 bg-card/80 py-4"
          >
            <CardContent class="flex flex-col gap-1.5 px-4">
              <div class="flex flex-wrap items-center gap-2">
                <span class="truncate text-sm font-medium text-foreground">{{ plugin.title }}</span>
                <Badge variant="outline">v{{ plugin.version }}</Badge>
              </div>
              <span class="text-xs text-muted-foreground">{{ plugin.plugin_name }}</span>
              <p v-if="plugin.description" class="text-xs text-muted-foreground">
                {{ plugin.description }}
              </p>
            </CardContent>
          </Card>
        </div>
      </SectionCard>
    </template>
  </PageShell>
</template>
