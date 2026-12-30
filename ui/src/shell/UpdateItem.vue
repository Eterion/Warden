<script setup lang="ts">
// The sidebar's update, above Settings (desktop app): "Downloading update" with its version and progress while a newer
// Warden downloads, then one "Install and restart" button, which asks first (`UpdateInstall`). Nothing while there is no
// update. In the collapsed sidebar both are an icon, named in the tooltip.
import { CircleFadingArrowUp } from '@lucide/vue';
import { computed, ref } from 'vue';
import WButton from '../components/WButton.vue';
import WIconButton from '../components/WIconButton.vue';
import WTooltip from '../components/WTooltip.vue';
import { store } from '../store';
import UpdateInstall from './UpdateInstall.vue';

const props = defineProps<{ collapsed?: boolean }>();

const update = computed(() => store.state?.update ?? null);
const install = ref<InstanceType<typeof UpdateInstall> | null>(null);
</script>

<template>
  <div v-if="update" :class="['flex flex-col gap-2', !props.collapsed && 'px-2 pb-2']">
    <WTooltip
      v-if="!update.ready && props.collapsed"
      :text="`Downloading update ${update.version}`"
      side="right"
      as-child
    >
      <span
        role="progressbar"
        :aria-label="`Downloading Warden ${update.version}`"
        aria-valuemin="0"
        aria-valuemax="100"
        :aria-valuenow="update.downloaded ?? undefined"
        class="relative flex size-9 items-center justify-center text-icon"
      >
        <CircleFadingArrowUp class="size-4.5" aria-hidden="true" />
        <span class="absolute inset-x-2 bottom-0.5 h-0.75 overflow-hidden rounded-full bg-track-win">
          <span class="block h-full rounded-full bg-primary" :style="{ width: `${update.downloaded ?? 0}%` }"></span>
        </span>
      </span>
    </WTooltip>
    <WIconButton
      v-else-if="props.collapsed"
      size="nav"
      class="text-accent-icon"
      :icon="CircleFadingArrowUp"
      :label="`Install and restart, Warden ${update.version}`"
      tip="Install and restart"
      side="right"
      @click="install?.ask()"
    />
    <template v-else-if="!update.ready">
      <div class="flex items-baseline justify-between gap-2 text-13">
        <span class="font-medium">Downloading update</span>
        <span class="text-secondary">{{ update.version }}</span>
      </div>
      <div
        role="progressbar"
        :aria-label="`Downloading Warden ${update.version}`"
        aria-valuemin="0"
        aria-valuemax="100"
        :aria-valuenow="update.downloaded ?? undefined"
        class="h-1 overflow-hidden rounded-full bg-track-win"
      >
        <span class="block h-full rounded-full bg-primary" :style="{ width: `${update.downloaded ?? 0}%` }"></span>
      </div>
    </template>
    <WButton
      v-else
      :icon="CircleFadingArrowUp"
      :aria-label="`Install and restart, Warden ${update.version}`"
      class="justify-center"
      @click="install?.ask()"
      >Install and restart</WButton
    >

    <UpdateInstall ref="install" :version="update.version" />
  </div>
</template>
