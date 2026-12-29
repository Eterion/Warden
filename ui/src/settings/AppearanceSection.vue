<script setup lang="ts">
// Settings, Appearance: the theme, picked from three small pictures of the window, the accent colour, which changes the
// whole app (and the pictures) at once, and whether the pages animate when switching between them.
import { Monitor, Moon, Sun } from '@lucide/vue';
import { RadioGroupItem, RadioGroupRoot } from 'reka-ui';
import { computed, ref } from 'vue';
import { api, type Accent, type Theme } from '../api';
import ColourSwatches from '../components/ColourSwatches.vue';
import SettingGroup from '../components/SettingGroup.vue';
import SettingRow from '../components/SettingRow.vue';
import WSwitch from '../components/WSwitch.vue';
import { ACCENTS } from '../palette';
import { act, store } from '../store';

const error = ref<string | null>(null);

const theme = computed<Theme>({
  get: () => store.state?.settings.theme ?? 'system',
  set: (v) => void run(() => api.settings({ theme: v })),
});
const accent = computed<Accent>({
  get: () => store.state?.settings.accent ?? 'blue',
  set: (v) => void run(() => api.settings({ accent: v })),
});
const pageTransitions = computed<boolean>({
  get: () => store.state?.settings.pageTransitions ?? true,
  set: (v) => void run(() => api.settings({ pageTransitions: v })),
});

const THEMES = [
  { value: 'system', label: 'System', icon: Monitor, looks: ['light', 'dark'] },
  { value: 'light', label: 'Light', icon: Sun, looks: ['light'] },
  { value: 'dark', label: 'Dark', icon: Moon, looks: ['dark'] },
] as const;
const PICTURE = {
  light: { win: 'bg-pic-light-win', card: 'bg-pic-light-card', ink: 'bg-pic-light-ink' },
  dark: { win: 'bg-pic-dark-win', card: 'bg-pic-dark-card', ink: 'bg-pic-dark-ink' },
} as const;

async function run(f: () => ReturnType<typeof api.settings>): Promise<void> {
  error.value = await act(f);
}
</script>

<template>
  <div class="flex flex-col gap-4">
    <p v-if="error" role="alert" class="text-13 font-medium text-attn">{{ error }}</p>

    <SettingGroup>
      <SettingRow title="Theme">
        <template #help>System follows the Windows setting.</template>
        <template #below>
          <RadioGroupRoot
            v-model="theme"
            aria-label="Theme"
            orientation="horizontal"
            class="grid grid-cols-theme gap-4 pb-1"
          >
            <RadioGroupItem
              v-for="o in THEMES"
              :key="o.value"
              :value="o.value"
              class="group flex min-w-0 cursor-pointer flex-col gap-2 rounded-xl text-left focus-visible:outline-2 focus-visible:outline-offset-4 focus-visible:outline-indicator"
            >
              <!-- A small window in the theme: its sidebar, and cards on its canvas. System is half of each. -->
              <span
                aria-hidden="true"
                class="relative block h-28 w-full overflow-hidden rounded-xl inset-ring-1 inset-ring-outline-border"
              >
                <span
                  v-for="(look, k) in o.looks"
                  :key="look"
                  :class="['absolute inset-0 flex gap-2 p-2.5', PICTURE[look].win, k === 1 && 'theme-half']"
                >
                  <span class="flex w-1/5 flex-col gap-1.5 pt-1">
                    <span class="h-1.5 w-full rounded-full bg-pic-accent"></span>
                    <span v-for="n in 3" :key="n" :class="['h-1.5 w-4/5 rounded-full', PICTURE[look].ink]"></span>
                  </span>
                  <span class="flex min-w-0 flex-auto flex-col gap-2">
                    <span class="flex flex-1 gap-2">
                      <span
                        v-for="n in 2"
                        :key="n"
                        :class="['flex flex-1 flex-col justify-between rounded-md p-1.5', PICTURE[look].card]"
                      >
                        <span :class="['h-1.5 w-1/2 rounded-full', PICTURE[look].ink]"></span>
                        <span :class="['h-1 w-full rounded-full', PICTURE[look].ink]"></span>
                      </span>
                    </span>
                    <span :class="['flex flex-1 flex-col justify-center gap-1.5 rounded-md p-1.5', PICTURE[look].card]">
                      <span :class="['h-1.5 w-3/4 rounded-full', PICTURE[look].ink]"></span>
                      <span :class="['h-1.5 w-1/2 rounded-full', PICTURE[look].ink]"></span>
                    </span>
                  </span>
                </span>
                <span
                  class="absolute inset-0 rounded-xl inset-ring-1 inset-ring-outline-border group-hov:inset-ring-control group-data-[state=checked]:inset-ring-2 group-data-[state=checked]:inset-ring-indicator"
                ></span>
              </span>
              <span
                class="flex items-center justify-center gap-1.5 text-13 font-medium text-secondary group-data-[state=checked]:text-text"
              >
                <component
                  :is="o.icon"
                  class="size-3.5 text-icon group-data-[state=checked]:text-accent-icon"
                  aria-hidden="true"
                />{{ o.label }}
              </span>
            </RadioGroupItem>
          </RadioGroupRoot>
        </template>
      </SettingRow>
      <SettingRow title="Accent colour">
        <template #help>Buttons, switches, and whatever is chosen.</template>
        <ColourSwatches v-model="accent" label="Accent colour" :options="ACCENTS" class="p-1" />
      </SettingRow>
    </SettingGroup>

    <SettingGroup>
      <SettingRow title="Page transitions" for="page-transitions">
        <template #help>Fade when switching between pages. Turn off to switch instantly.</template>
        <WSwitch id="page-transitions" v-model="pageTransitions" label="Page transitions" />
      </SettingRow>
    </SettingGroup>
  </div>
</template>
