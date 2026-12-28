<script setup lang="ts">
import type { HTMLAttributes } from "vue";
import { cn } from "cn";

const props = defineProps<{
  class?: HTMLAttributes["class"];
  bem?: HTMLAttributes["class"];
}>();
</script>

<template>
  <div data-slot="card-content" :class="cn(props.bem, 'px-6', props.class)">
    <slot />
  </div>
</template>
