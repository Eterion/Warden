<script setup lang="ts">
// The Settings modal: its own sidebar with the sections and a search box.
import { ChevronRight, Plus, X } from '@lucide/vue';
import { computed, ref, watch } from 'vue';
import AppModal from '../components/AppModal.vue';
import NavItem from '../components/NavItem.vue';
import WButton from '../components/WButton.vue';
import WList from '../components/WList.vue';
import WListItem from '../components/WListItem.vue';
import WIconButton from '../components/WIconButton.vue';
import WTag from '../components/WTag.vue';
import WTextField from '../components/WTextField.vue';
import { closeModal, go, route, SECTIONS, type Section } from '../route';
import { keptWhileClosing } from '../components/kept';
import { store } from '../store';
import AccountsSection from './AccountsSection.vue';
import AddAccountModal from './AddAccountModal.vue';
import AppearanceSection from './AppearanceSection.vue';
import AppSection from './AppSection.vue';
import DevOpsSection from './DevOpsSection.vue';
import { sections } from './sections';

const open = computed({
  get: () => route.settingsOpen.value,
  set: (v: boolean) => {
    if (!v) closeModal();
  },
});
const addOpen = computed({
  get: () => route.addOpen.value,
  set: (v: boolean) => {
    if (v) go('settings/accounts/add');
    // Opened on its own (from the sidebar): closing goes back to the page, not to Settings.
    else if (route.addAlone.value) closeModal();
    else go('settings/accounts');
  },
});
/** Whether Add account sits over Settings; kept while it closes, so its backdrop does not change as it goes. */
const addOverSettings = keptWhileClosing(
  () => addOpen.value,
  () => !route.addAlone.value,
);

const query = ref('');
// Cleared when Settings opens again, not as it closes, so the closing modal keeps what it showed.
watch(open, (o) => {
  if (o) query.value = '';
});
/** The section drawn: closing clears the address, which would otherwise show App while the modal closes. */
const section = keptWhileClosing(
  () => open.value,
  () => route.section.value,
);
const searching = computed(() => query.value.trim().length > 0);

const INDEX: {
  s: Section;
  label: string;
  help: string;
  keys: string;
  add?: boolean;
  desktop?: boolean;
  /** Only where Warden updates itself. */
  updates?: boolean;
}[] = [
  {
    s: 'accounts',
    label: 'Add account',
    help: 'A new Claude or Codex account, or an existing folder.',
    keys: 'new login folder',
    add: true,
  },
  {
    s: 'accounts',
    label: 'Sign in',
    help: "Warden's sign-in for main's usage, or an account signed out.",
    keys: 'login sign in usage expired',
  },
  {
    s: 'accounts',
    label: 'Keep for my own work',
    help: "How much of main's week it keeps before handing work to the other accounts.",
    keys: 'reserve main delegate delegated work limit',
  },
  {
    s: 'accounts',
    label: 'My work hours',
    help: "The days and hours you usually work: main's reserve shrinks only during them.",
    keys: 'work hours days time schedule reserve weekend evening',
  },
  {
    s: 'accounts',
    label: 'Use an account',
    help: 'Switch an account off so Warden knows it but never sends it delegated work.',
    keys: 'enable disable off personal exclude delegated work hooks',
  },
  {
    s: 'appearance',
    label: 'Theme',
    help: 'System, light or dark.',
    keys: 'dark light appearance',
  },
  {
    s: 'appearance',
    label: 'Accent colour',
    help: 'Blue, teal, orange, rose or graphite.',
    keys: 'accent color colour highlight buttons',
  },
  {
    s: 'accounts',
    label: 'Name of an account',
    help: "Edit, on the account's row.",
    keys: 'rename name edit pencil',
  },
  {
    s: 'appearance',
    label: 'Page transitions',
    help: 'Fade when switching between pages.',
    keys: 'animation motion fade',
  },
  {
    s: 'app',
    label: 'Read usage every',
    help: 'How often account limits are read.',
    keys: 'usage refresh interval limit',
  },
  {
    s: 'app',
    label: 'Warn before a reset expires',
    help: 'How many days before a limit reset expires it shows in amber.',
    keys: 'limit resets expiry expire warning days amber banked',
  },
  {
    s: 'app',
    label: 'Keep running in the tray',
    help: 'Closing the window quits Warden unless this is on.',
    keys: 'close quit background tray notification area',
    desktop: true,
  },
  {
    s: 'app',
    label: 'Start with Windows',
    help: 'Open in the background when you sign in.',
    keys: 'startup autostart login',
    desktop: true,
  },
  {
    s: 'app',
    label: 'Updates',
    help: 'Look for a newer Warden now, or install the one that is ready.',
    keys: 'update upgrade version release check install restart',
    updates: true,
  },
  {
    s: 'app',
    label: "Warden's data",
    help: 'Where Warden keeps its data; run setup again.',
    keys: 'first run setup account folders',
  },
  {
    s: 'app',
    label: 'Log files',
    help: 'Where Warden keeps its logs.',
    keys: 'logs open log folder explorer',
  },
  {
    s: 'app',
    label: 'Quit Warden',
    help: 'Routing still works; live monitoring stops until you open it again.',
    keys: 'close exit stop',
    desktop: true,
  },
  {
    s: 'devops',
    label: 'Azure DevOps',
    help: 'The organisation, project and token the DevOps page reads with.',
    keys: 'connect disconnect work items personal access token pat bugs stories tasks',
  },
];

const results = computed(() => {
  const q = query.value.trim().toLowerCase();
  const inApp = store.state?.desktop != null;
  const updates = store.state?.updateCheck != null;
  return INDEX.filter(
    (i) =>
      (inApp || !i.desktop) && (updates || !i.updates) && `${i.label} ${i.help} ${i.keys}`.toLowerCase().includes(q),
  );
});

const current = computed(() => sections[section.value]);
const title = computed(() => (searching.value ? 'Search' : current.value.label));
const subtitle = computed(() => {
  if (!searching.value) return current.value.subtitle;
  const n = results.value.length;
  return `${n} ${n === 1 ? 'setting matches' : 'settings match'} "${query.value.trim()}"`;
});

function pick(s: Section): void {
  query.value = '';
  go(`settings/${s}`);
}

function goTo(r: (typeof INDEX)[number]): void {
  query.value = '';
  go(r.add ? 'settings/accounts/add' : `settings/${r.s}`);
}
</script>

<template>
  <AppModal v-model:open="open" title="Settings">
    <div class="flex h-205 max-h-full w-full max-w-240 flex-wrap overflow-hidden rounded-2xl bg-win shadow-modal">
      <nav
        aria-label="Settings sections"
        class="flex max-w-55 grow basis-47.5 flex-col gap-0.5 border-r border-divider px-3 py-4"
      >
        <WTextField
          v-model="query"
          kind="search"
          label="Search settings"
          placeholder="Search settings"
          class="mb-3.5"
        />
        <NavItem
          v-for="id in SECTIONS"
          :key="id"
          :icon="sections[id].icon"
          :current="!searching && id === section"
          @click="pick(id)"
        >
          {{ sections[id].label }}
        </NavItem>
        <span v-if="store.state?.hooksOff" class="mt-auto px-2 text-12 text-secondary">Hooks are off for this run</span>
        <span :class="['px-2 text-12 text-secondary', !store.state?.hooksOff && 'mt-auto']"
          >Warden {{ store.state?.version }}</span
        >
      </nav>

      <div class="flex max-h-full min-w-0 grow-999 basis-130 flex-col">
        <div class="flex items-start justify-between gap-4 px-6 pt-5 pb-4">
          <div class="flex flex-col gap-0.5">
            <h2 class="text-16 font-semibold">{{ title }}</h2>
            <span class="text-13 text-tertiary">{{ subtitle }}</span>
          </div>
          <div class="flex shrink-0 items-center gap-2">
            <WButton v-if="!searching && section === 'accounts'" variant="primary" :icon="Plus" @click="addOpen = true">
              Add account
            </WButton>
            <WIconButton label="Close settings" :icon="X" @click="open = false" />
          </div>
        </div>

        <div class="flex flex-auto flex-col gap-4 overflow-y-auto px-6 pt-0.5 pb-6">
          <div v-if="searching" class="flex flex-col">
            <WList v-if="results.length">
              <WListItem v-for="r in results" :key="r.label" action @select="goTo(r)">
                <span class="flex min-w-0 flex-auto flex-col gap-0.5">
                  <span class="text-14 font-medium text-text">{{ r.label }}</span>
                  <span class="text-13 text-tertiary">{{ r.help }}</span>
                </span>
                <WTag>{{ sections[r.s].label }}</WTag>
                <ChevronRight class="size-4 shrink-0 text-icon" aria-hidden="true" />
              </WListItem>
            </WList>
            <span v-else class="text-14 text-tertiary">Nothing matches that search.</span>
          </div>
          <AppSection v-else-if="section === 'app'" />
          <AppearanceSection v-else-if="section === 'appearance'" />
          <AccountsSection v-else-if="section === 'accounts'" />
          <DevOpsSection v-else-if="section === 'devops'" />
        </div>
      </div>
    </div>
  </AppModal>
  <AddAccountModal v-model:open="addOpen" :stacked="addOverSettings" />
</template>
