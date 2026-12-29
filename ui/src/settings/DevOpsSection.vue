<script setup lang="ts">
// Settings, DevOps: the organisation, project and token the DevOps page reads with. Warden tries a connection before it
// keeps it. The token goes one way: the field is never filled in from what Warden has. Connected, the section shows
// the names, what is wrong with them if anything, Change and Disconnect (which asks first).
import { ExternalLink, Unplug } from '@lucide/vue';
import { computed, nextTick, ref, useTemplateRef } from 'vue';
import { api } from '../api';
import AppModal from '../components/AppModal.vue';
import SettingGroup from '../components/SettingGroup.vue';
import SettingRow from '../components/SettingRow.vue';
import WButton from '../components/WButton.vue';
import WTextField from '../components/WTextField.vue';
import { connectionMade } from '../devops';
import { go } from '../route';
import { act, store } from '../store';

const now = computed(() => store.state?.devops ?? null);
const section = useTemplateRef<HTMLElement>('section');

// ---- The form ----

const changing = ref(false);
const organization = ref('');
const project = ref('');
const token = ref('');
const busy = ref(false);
const error = ref<string | null>(null);

/** The name typed is not the connected organisation's; DevOps does not tell case apart. */
const another = computed(() => {
  const typed = organization.value.trim().toLowerCase();
  return !!now.value && !!typed && typed !== now.value.organization.toLowerCase();
});

/** Moves focus once the section has been drawn anew: what had it is gone. */
async function focus(selector: string): Promise<void> {
  await nextTick();
  section.value?.querySelector<HTMLElement>(selector)?.focus();
}

function change(): void {
  organization.value = now.value?.organization ?? '';
  project.value = now.value?.project ?? '';
  token.value = '';
  error.value = null;
  changing.value = true;
  void focus(now.value?.problem?.kind === 'token' ? '#devops-token' : '#devops-organization');
}

function cancel(): void {
  token.value = '';
  error.value = null;
  changing.value = false;
  void focus('[data-devops-change]');
}

async function connect(): Promise<void> {
  if (busy.value) return;
  busy.value = true;
  const pasted = token.value.trim();
  error.value = await act(() => api.connectDevOps(organization.value, project.value, pasted || undefined));
  busy.value = false;
  if (error.value) return;
  connectionMade();
  token.value = '';
  changing.value = false;
  void focus('[data-devops-open]');
}

async function openTokens(): Promise<void> {
  error.value = await act(() => api.openDevOps({ tokensOf: organization.value }));
}

// ---- Disconnect ----

const asking = ref(false);
const leaving = ref(false);
const leaveError = ref<string | null>(null);

function ask(): void {
  leaveError.value = null;
  asking.value = true;
}

async function disconnect(): Promise<void> {
  if (leaving.value) return;
  leaving.value = true;
  leaveError.value = await act(api.disconnectDevOps);
  leaving.value = false;
  if (leaveError.value) return;
  organization.value = '';
  project.value = '';
  error.value = null;
  asking.value = false;
}
</script>

<template>
  <div ref="section" class="flex flex-col gap-4">
    <SettingGroup v-if="now && !changing">
      <SettingRow :title="`Connected to ${now.organization}`">
        <template #help>Project {{ now.project }}. The token is in Windows Credential Manager.</template>
        <div class="flex gap-2">
          <WButton data-devops-change @click="change">{{
            now.problem?.kind === 'token' ? 'Use another token' : 'Change'
          }}</WButton>
          <WButton data-devops-leave @click="ask">Disconnect</WButton>
        </div>
        <template v-if="now.problem" #below>
          <p
            role="status"
            :class="['text-13', now.problem.kind === 'waiting' ? 'text-secondary' : 'font-medium text-attn']"
            data-devops-problem
          >
            {{ now.problem.message }}
          </p>
        </template>
      </SettingRow>
      <SettingRow title="DevOps page">
        <template #help
          >Read every two minutes while the page or the Overview is open, never in the background. How long chats work
          on an item is counted while Warden runs.</template
        >
        <WButton data-devops-open @click="go('devops')">Open the page</WButton>
      </SettingRow>
    </SettingGroup>

    <form v-else class="flex flex-col gap-4" @submit.prevent="connect">
      <SettingGroup>
        <SettingRow title="Organisation" for="devops-organization">
          <template #help
            >Its name in the address, after dev.azure.com/.
            <span role="status" data-devops-another>{{
              another ? 'Changing it starts the time counted on your items over.' : ''
            }}</span></template
          >
          <WTextField
            id="devops-organization"
            v-model="organization"
            autocomplete="off"
            spellcheck="false"
            required
            class="w-64"
          />
        </SettingRow>
        <SettingRow title="Project" for="devops-project">
          <template #help>As DevOps writes it.</template>
          <WTextField
            id="devops-project"
            v-model="project"
            autocomplete="off"
            spellcheck="false"
            required
            class="w-64"
          />
        </SettingRow>
        <SettingRow title="Token" for="devops-token">
          <template #help>{{
            now && !another
              ? 'Leave it empty to keep the one Warden has.'
              : 'A personal access token that can only read.'
          }}</template>
          <WTextField
            id="devops-token"
            v-model="token"
            type="password"
            autocomplete="off"
            :required="!now || another"
            aria-describedby="devops-token-how"
            class="w-64"
          />
          <template #below>
            <div class="flex flex-wrap items-center justify-between gap-x-6 gap-y-3 rounded-lg bg-chip-off p-3">
              <p id="devops-token-how" class="min-w-0 flex-1 basis-65 text-13 text-secondary">
                In DevOps choose New Token, only this organisation, then Work Items: Read and Code: Read. Copy it at
                once: DevOps shows it a single time.
              </p>
              <WButton
                v-if="store.state?.desktop"
                size="sm"
                :icon="ExternalLink"
                :disabled-reason="organization.trim() ? null : 'Write the organisation first: the page belongs to it.'"
                data-devops-tokens
                @click="openTokens"
                >Make a token</WButton
              >
            </div>
          </template>
        </SettingRow>
      </SettingGroup>
      <p v-if="error" role="alert" class="text-13 font-medium text-attn" data-devops-error>{{ error }}</p>
      <div class="flex items-center gap-2">
        <WButton variant="primary" type="submit" :busy="busy" data-devops-connect>{{
          busy ? 'Trying the connection…' : now ? 'Save' : 'Connect'
        }}</WButton>
        <WButton v-if="now" :disabled="busy" @click="cancel">Cancel</WButton>
      </div>
    </form>

    <AppModal v-model:open="asking" title="Disconnect from DevOps?" :blocking="leaving" stacked>
      <form
        class="flex w-full max-w-120 flex-col gap-5 rounded-2xl bg-modal p-6 shadow-modal"
        @submit.prevent="disconnect"
      >
        <div class="flex flex-col gap-1">
          <h2 class="text-16 font-semibold">Disconnect from DevOps?</h2>
          <span class="text-13 text-secondary"
            >The DevOps page goes, and Warden forgets the token and the time it counted on your items. To connect again
            you need a new one, or the old one if you kept it. Nothing changes in DevOps: the token works there until
            you revoke it.</span
          >
        </div>
        <p v-if="leaveError" role="alert" class="text-13 font-medium text-attn">{{ leaveError }}</p>
        <div class="flex justify-end gap-2">
          <WButton variant="primary" type="submit" :icon="Unplug" :busy="leaving">Disconnect</WButton>
          <WButton :disabled="leaving" @click="asking = false">Cancel</WButton>
        </div>
      </form>
    </AppModal>
  </div>
</template>
