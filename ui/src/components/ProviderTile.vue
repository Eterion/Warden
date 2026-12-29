<script setup lang="ts">
// A provider's plain mark in a fixed box, so the names beside marks of either provider line up: lg on cards and in
// Settings, sm in rows and the sidebar.
import type { Provider } from '../api';
import ProviderMark from './ProviderMark.vue';

const props = withDefaults(defineProps<{ provider: Provider; size?: 'sm' | 'lg'; label?: string }>(), {
  size: 'lg',
  label: undefined,
});
</script>

<template>
  <span :class="['inline-flex shrink-0 items-center justify-center', props.size === 'lg' ? 'size-7' : 'size-5']">
    <ProviderMark :provider="props.provider" :size="props.size === 'lg' ? 'lg' : 'sm'" :label="props.label" />
  </span>
</template>
