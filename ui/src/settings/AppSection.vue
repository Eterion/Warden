<script setup lang="ts">
// Settings, App: the usage interval, reset warning, data and logs. The desktop app adds Keep running in the tray,
// Start with Windows, Open log folder and Quit Warden. The browser demo shows the log folder's path.
import { FolderOpen } from '@lucide/vue';
import { computed, ref, watch } from 'vue';
import { api } from '../api';
import SegmentedControl from '../components/SegmentedControl.vue';
import SettingGroup from '../components/SettingGroup.vue';
import SettingRow from '../components/SettingRow.vue';
import WButton from '../components/WButton.vue';
import WSlider from '../components/WSlider.vue';
import WSwitch from '../components/WSwitch.vue';
import { desktop, quit } from '../desktop';
import { go } from '../route';
import { act, store } from '../store';

const error = ref<string | null>(null);

const interval = computed<string>({
  get: () => String(store.state?.settings.usageIntervalMin ?? 5),
  set: (v) => void run(() => api.settings({ usageIntervalMin: Number(v) })),
});
const keepInTray = computed<boolean>({
  get: () => store.state?.settings.keepInTray ?? false,
  set: (v) => void run(() => api.settings({ keepInTray: v })),
});
const startWithWindows = computed<boolean>({
  get: () => store.state?.desktop?.startWithWindows ?? false,
  set: (v) => void run(() => api.settings({ startWithWindows: v })),
});

// The warning follows the drag and is saved once, where the thumb is let go; a refused one goes back to the saved one.
const warnDays = ref(store.state?.settings.resetWarningDays ?? 3);
watch(
  () => store.state?.settings.resetWarningDays,
  (d) => {
    if (d !== undefined) warnDays.value = d;
  },
);
const warnDaysText = computed(() => (warnDays.value === 1 ? '1 day' : `${warnDays.value} days`));
async function saveWarnDays(value: number | number[]): Promise<void> {
  if (typeof value !== 'number') return;
  await run(() => api.settings({ resetWarningDays: value }));
  if (error.value) warnDays.value = store.state?.settings.resetWarningDays ?? warnDays.value;
}

async function run(f: () => ReturnType<typeof api.settings>): Promise<void> {
  error.value = await act(f);
}

async function runSetupAgain(): Promise<void> {
  error.value = await act(api.restartSetup);
  if (!error.value) go('');
}
</script>

<template>
  <div class="flex flex-col gap-4">
    <p v-if="error" role="alert" class="text-13 font-medium text-attn">{{ error }}</p>

    <SettingGroup>
      <SettingRow title="Read usage every" label-id="interval-label">
        <template #help>One small request per account; Codex usage is read from its logs. No model tokens.</template>
        <SegmentedControl
          v-model="interval"
          label="Read usage every"
          :options="[
            { value: '2', label: '2 min' },
            { value: '5', label: '5 min' },
            { value: '10', label: '10 min' },
            { value: '30', label: '30 min' },
          ]"
        />
      </SettingRow>
      <SettingRow title="Warn before a reset expires" label-id="reset-warning-label" even>
        <template #help>A limit reset this close to expiring shows in amber on the Overview.</template>
        <WSlider
          v-model="warnDays"
          labelledby="reset-warning-label"
          :min="1"
          :max="14"
          :step="1"
          :value-text="warnDaysText"
          @commit="saveWarnDays"
        />
        <span
          class="w-14 shrink-0 text-right text-13 whitespace-nowrap text-secondary tabular-nums"
          data-reset-warning
          >{{ warnDaysText }}</span
        >
      </SettingRow>
    </SettingGroup>

    <SettingGroup v-if="store.state?.desktop">
      <SettingRow title="Keep running in the tray" for="keep-in-tray">
        <template #help>{{
          keepInTray
            ? 'Closing the window leaves Warden in the tray, still watching your sessions.'
            : 'Closing the window quits Warden. Routing still works; live monitoring stops.'
        }}</template>
        <WSwitch id="keep-in-tray" v-model="keepInTray" label="Keep running in the tray" />
      </SettingRow>
      <SettingRow title="Start with Windows" for="start-with-windows">
        <template #help>{{
          keepInTray ? 'Start Warden in the tray when you sign in.' : 'Open Warden when you sign in.'
        }}</template>
        <WSwitch id="start-with-windows" v-model="startWithWindows" label="Start with Windows" />
      </SettingRow>
    </SettingGroup>

    <SettingGroup>
      <SettingRow title="Warden's data" mono>
        <template #help>{{ store.state?.dataDir }}</template>
        <WButton @click="runSetupAgain">Run setup again</WButton>
      </SettingRow>
      <SettingRow title="Log files" mono>
        <template #help>{{ store.state?.logDir }}</template>
        <WButton v-if="store.state?.desktop" :icon="FolderOpen" @click="run(api.openLogFolder)"
          >Open log folder</WButton
        >
      </SettingRow>
    </SettingGroup>

    <SettingGroup v-if="desktop.inApp">
      <SettingRow title="Quit Warden">
        <template #help>Routing still works; live monitoring stops until you open it again.</template>
        <WButton data-quit @click="quit">Quit Warden</WButton>
      </SettingRow>
    </SettingGroup>
  </div>
</template>
