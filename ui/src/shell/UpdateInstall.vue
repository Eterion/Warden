<script setup lang="ts">
// "Install and restart" for a downloaded update, from the sidebar and from Settings › App: it asks first; on yes the
// same modal blocks the app while the update installs, until Warden closes for the installer and starts again. If the
// installer cannot start, the modal says why and asks again.
import { computed, nextTick, ref } from 'vue';
import { ApiError, api } from '../api';
import AppModal from '../components/AppModal.vue';
import StateIcon from '../components/StateIcon.vue';
import WButton from '../components/WButton.vue';
import { apply } from '../store';

const props = defineProps<{ version: string; stacked?: boolean }>();

const ASK = 'Warden closes, installs the update and starts again.';
const WAIT = 'Warden starts again when it is done.';

const phase = ref<'closed' | 'confirm' | 'installing'>('closed');
const error = ref<string | null>(null);
const form = ref<HTMLFormElement | null>(null);
const installing = ref<HTMLElement | null>(null);

/** The modal is open while asking or installing; only asking can be closed. */
const open = computed({
  get: () => phase.value !== 'closed',
  set: (v) => {
    if (!v && phase.value === 'confirm') phase.value = 'closed';
  },
});

function ask(): void {
  error.value = null;
  phase.value = 'confirm';
}
defineExpose({ ask });

async function install(): Promise<void> {
  error.value = null;
  phase.value = 'installing';
  // Focus moves to what replaced the form, so it stays inside the modal.
  await nextTick();
  installing.value?.focus();
  try {
    apply(await api.installUpdate());
  } catch (e) {
    // Warden closes inside the request when the installer starts, so its answer never comes. An answer with an error
    // means it could not start: say why and ask again.
    if (e instanceof ApiError) {
      error.value = e.message;
      phase.value = 'confirm';
      await nextTick();
      form.value?.querySelector<HTMLButtonElement>('button[type=submit]')?.focus();
    }
  }
}
</script>

<template>
  <AppModal
    v-model:open="open"
    :title="phase === 'installing' ? `Installing Warden ${props.version}` : `Install Warden ${props.version}?`"
    :description="phase === 'installing' ? WAIT : ASK"
    :blocking="phase === 'installing'"
    :stacked="props.stacked"
  >
    <form
      v-if="phase !== 'installing'"
      ref="form"
      class="flex w-full max-w-120 flex-col gap-5 rounded-2xl bg-modal p-6 shadow-modal"
      @submit.prevent="install"
    >
      <div class="flex flex-col gap-1">
        <h2 class="text-16 font-semibold">Install Warden {{ props.version }}?</h2>
        <span class="text-13 text-secondary">{{ ASK }}</span>
      </div>
      <p v-if="error" role="alert" class="text-13 font-medium text-attn">{{ error }}</p>
      <div class="flex justify-end gap-2">
        <WButton variant="primary" type="submit">Install and restart</WButton>
        <WButton @click="phase = 'closed'">Cancel</WButton>
      </div>
    </form>
    <div
      v-else
      ref="installing"
      role="status"
      tabindex="-1"
      class="flex w-full max-w-120 flex-col gap-1 rounded-2xl bg-modal p-6 shadow-modal outline-none"
    >
      <h2 class="flex items-center gap-2.5 text-16 font-semibold">
        Installing Warden {{ props.version }}
        <StateIcon state="working" />
      </h2>
      <span class="text-13 text-secondary">{{ WAIT }}</span>
    </div>
  </AppModal>
</template>
