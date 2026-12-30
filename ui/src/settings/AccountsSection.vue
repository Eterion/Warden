<script setup lang="ts">
// Main on top, then Warden's accounts, each with one switch: it takes delegated work, and installs or removes the
// account's status hook. The Hooks column always says how each account's hooks are; the sign-in, usage, CLI and the
// sync with main's instructions and skills say something only when something is wrong, in amber, with the fix beside
// it. Under the table, main's reserve and the work hours it shrinks with.
import { Check, Pencil, RotateCw, Trash2 } from '@lucide/vue';
import { computed, nextTick, ref, watch } from 'vue';
import { api, type Account, type WorkHours } from '../api';
import AccountIcon from '../components/AccountIcon.vue';
import SettingGroup from '../components/SettingGroup.vue';
import SettingRow from '../components/SettingRow.vue';
import ToggleChip from '../components/ToggleChip.vue';
import WButton from '../components/WButton.vue';
import WIconButton from '../components/WIconButton.vue';
import WSlider from '../components/WSlider.vue';
import WSwitch from '../components/WSwitch.vue';
import WTag from '../components/WTag.vue';
import WTable from '../components/WTable.vue';
import WTableRow from '../components/WTableRow.vue';
import WTooltip from '../components/WTooltip.vue';
import {
  FIX_LABEL,
  WEEKDAYS,
  accountProblems,
  clock,
  handOffPreview,
  reserveText,
  hooksCell,
  mainTag,
  retryAnnouncement,
  retryRemoves,
  type Fix,
  whereText,
  workHoursText,
} from '../format';
import { act, store } from '../store';
import { syncTip } from '../tips';
import AccountEditModal from './AccountEditModal.vue';

const accounts = computed(() =>
  store.state ? [...(store.state.main ? [store.state.main] : []), ...store.state.accounts] : [],
);
const error = ref<string | null>(null);

async function run(f: () => ReturnType<typeof api.state>): Promise<void> {
  error.value = await act(f);
}

function setUse(a: Account, on: boolean): void {
  void run(() => api.update(a.id, { enabled: on }));
}

function problems(a: Account, identity: boolean) {
  const all = accountProblems(a, { all: accounts.value, problems: store.state?.problems ?? [] });
  return all.filter((p) => !!p.identity === identity);
}

function hooks(a: Account) {
  return hooksCell(a, store.state?.hooksOff ?? false);
}

function fix(a: Account, f: Fix, event: MouseEvent): void {
  switch (f) {
    case 'signInMain':
    case 'signInMainAgain':
      void run(api.signInMain);
      return;
    case 'signIn':
    case 'undo':
      void run(() => api.signIn(a.id));
      return;
    case 'accept':
      void run(() => api.acceptIdentity(a.id));
      return;
    case 'scan':
      void run(api.scanTools);
      return;
    case 'retrySync':
      void retry(a, event.currentTarget instanceof HTMLElement ? event.currentTarget : null);
  }
}

// Retry repeats what failed: the sync, or a switched-off account's clean-up; beside a Remove that failed while the
// account was switched on, it opens the same Remove confirmation the row's Remove button does, and the removal runs again on
// confirm. It shows busy while it runs; its result is announced politely, the same problem too. When the warning goes,
// focus that was on Retry moves to the row's Edit button, which stays.
const retrying = ref<string | null>(null);
const announced = ref('');
async function retry(a: Account, button: HTMLElement | null): Promise<void> {
  if (retrying.value) return;
  if (retryRemoves(a)) {
    editing.value = { account: a, mode: 'remove', retry: true };
    return;
  }
  retrying.value = a.id;
  const done = afterRetry(a, button);
  await run(() => api.syncAccount(a.id));
  retrying.value = null;
  await done();
}

/** What follows a Retry, once it has run: its announcement, and focus moved off a Retry that went. */
function afterRetry(a: Account, button: HTMLElement | null): () => Promise<void> {
  const focused = !!button && document.activeElement === button;
  const row = button?.closest('[role=row]') ?? null;
  return async () => {
    const now = store.state?.accounts.find((x) => x.id === a.id);
    announced.value = '';
    await nextTick();
    if (!error.value) announced.value = now ? retryAnnouncement(now) : `${a.label} is removed.`;
    if (focused && button && !button.isConnected) row?.querySelector<HTMLElement>('[data-edit]')?.focus();
  };
}

// A Remove opened by Retry: Retry is busy while the removal runs, and its result is announced as a Retry's.
let removalDone: (() => Promise<void>) | null = null;
function removing(busy: boolean): void {
  const e = editing.value;
  if (!e?.retry) return;
  if (busy) {
    retrying.value = e.account.id;
    removalDone = afterRetry(e.account, null);
    return;
  }
  retrying.value = null;
  const done = removalDone;
  removalDone = null;
  void done?.();
}

// The reserve follows the drag and is saved once, where the thumb is let go. While it differs from the saved one, the
// hand-off point is worked out here with the server's formula; then the server's own is shown.
const reserve = ref(store.state?.settings.reserve ?? 25);
watch(
  () => store.state?.settings.reserve,
  (r) => {
    if (r !== undefined) reserve.value = r;
  },
);
async function saveReserve(value: number | number[]): Promise<void> {
  if (typeof value !== 'number') return;
  await run(() => api.settings({ reserve: value }));
  // Refused: the slider goes back to the reserve that still decides delegation.
  if (error.value) reserve.value = store.state?.settings.reserve ?? reserve.value;
}
const handOffAt = computed(() => {
  const s = store.state;
  if (!s) return 100;
  if (reserve.value === s.settings.reserve) return s.delegation.handOffAt;
  return handOffPreview(reserve.value, s.settings.workHours, s.main?.usage?.weekly?.resetsAt ?? null, store.now);
});

/** Below the reserve row: up to where main takes work and what it keeps, then why, with the core's figures. */
const reserveLines = computed(() => {
  const s = store.state;
  if (!s?.main) return null;
  return reserveText(s.delegation.reserve, reserve.value, handOffAt.value, s.main.label, store.now);
});

// Work hours: a switch, the days, and one range for the hours; each change is saved at once (the range once per drag).
const workHours = computed(() => store.state?.settings.workHours ?? null);
const FIRST: WorkHours = { days: [1, 2, 3, 4, 5], from: 9 * 60, to: 18 * 60 };
function saveWorkHours(w: WorkHours | null): void {
  void run(() => api.settings({ workHours: w }));
}
// The days as last clicked, until the server has answered every click: two quick clicks build on each other, and a
// refused one goes back to the saved days.
const draftDays = ref<number[] | null>(null);
const days = computed(() => draftDays.value ?? workHours.value?.days ?? []);
let dayChanges = 0;
async function toggleDay(day: number): Promise<void> {
  const w = workHours.value;
  if (!w) return;
  const now = days.value;
  if (now.includes(day) && now.length === 1) return;
  const next = now.includes(day) ? now.filter((d) => d !== day) : [...now, day].sort((a, b) => a - b);
  draftDays.value = next;
  const mine = ++dayChanges;
  await run(() => api.settings({ workHours: { ...w, days: next } }));
  if (mine === dayChanges) draftDays.value = null;
}
// The hours follow the drag and are saved where the thumb is let go. A new state from the server (a session event,
// say) only moves them when the saved hours themselves change, and never during a drag.
const hours = ref<number[]>([FIRST.from, FIRST.to]);
const dragging = ref(false);
watch(
  () => (workHours.value ? `${workHours.value.from}-${workHours.value.to}` : null),
  () => {
    const w = workHours.value;
    if (w && !dragging.value) hours.value = [w.from, w.to];
  },
  { immediate: true },
);
function moveHours(value: number | number[]): void {
  if (!Array.isArray(value)) return;
  dragging.value = true;
  hours.value = value;
}
async function saveHours(value: number | number[]): Promise<void> {
  dragging.value = false;
  const w = workHours.value;
  if (!w || !Array.isArray(value) || value[0] === undefined || value[1] === undefined) return;
  await run(() => api.settings({ workHours: { ...w, days: days.value, from: value[0]!, to: value[1]! } }));
  if (error.value && workHours.value) hours.value = [workHours.value.from, workHours.value.to];
}

// Edit (its pencil, or its coloured tile) and remove open a second modal on top; `retry`: Remove opened by Retry.
const editing = ref<{ account: Account; mode: 'edit' | 'remove'; retry?: boolean } | null>(null);
const editOpen = computed({
  get: () => editing.value !== null,
  set: (v: boolean) => {
    if (!v) editing.value = null;
  },
});

function edit(a: Account, mode: 'edit' | 'remove'): void {
  editing.value = { account: a, mode };
}

/** The line under the name: where it runs, unless the tag beside main's name says that, and who is signed in. */
function subline(a: Account): string {
  const where = mainTag(a) === 'Claude app' ? '' : whereText(a);
  return [where, a.identityChange ? null : identityLine(a)].filter(Boolean).join(', ') || a.folder;
}

function identityLine(a: Account): string | null {
  const id = a.identity;
  if (!id) return null;
  return id.organization ? `${id.email}, ${id.organization}` : id.email;
}
</script>

<template>
  <div class="flex flex-col gap-4">
    <p v-if="error" role="alert" class="text-13 font-medium text-attn">{{ error }}</p>
    <p role="status" class="sr-only" data-retry-status>{{ announced }}</p>

    <div v-if="accounts.length === 0" class="card p-4 text-14 text-tertiary">No accounts yet.</div>

    <WTable v-else aria-label="Accounts" cols="grid-cols-account-list gap-3">
      <template #head>
        <span role="columnheader">Account</span>
        <span role="columnheader">Hooks</span>
        <span role="columnheader" class="text-center"><WTooltip text="Takes delegated work">Use</WTooltip></span>
        <span role="columnheader"><span class="sr-only">Edit or remove</span></span>
      </template>
      <WTableRow v-for="a in accounts" :key="a.id" :off="!a.enabled" class="py-3">
        <div role="cell" class="flex min-w-0 items-center gap-3">
          <!-- Switched off: the icon is dimmed; the text stays at full contrast in grey, which opacity would break. -->
          <AccountIcon :account="a" size="lg" :class="['self-start', !a.enabled && 'opacity-55']" />
          <div class="flex min-w-0 flex-auto flex-col gap-px">
            <span class="flex flex-wrap items-center gap-x-2">
              <span :class="['max-w-full truncate text-14 font-semibold', !a.enabled && 'text-secondary']">{{
                a.label
              }}</span>
              <WTag v-if="mainTag(a)">{{ mainTag(a) }}</WTag>
              <WTag v-if="!a.enabled">Not used</WTag>
            </span>
            <!-- The folder is in the tooltip; a changed sign-in stands in the email's place. -->
            <WTooltip :text="a.folder" class="max-w-full min-w-0 self-start truncate text-left text-13 text-tertiary">
              {{ subline(a) }}
            </WTooltip>
            <ul
              v-if="problems(a, true).length"
              class="mt-1.5 flex flex-col gap-1.5"
              :aria-label="`Sign-in of ${a.label}`"
            >
              <li v-for="(p, k) in problems(a, true)" :key="k" class="flex flex-wrap items-center gap-x-3 gap-y-1.5">
                <WTooltip
                  v-if="p.tooltip"
                  :text="p.tooltip"
                  class="min-w-0 text-left text-13 font-medium wrap-anywhere text-attn"
                  >{{ p.text }}</WTooltip
                >
                <span v-else class="min-w-0 text-13 font-medium text-attn">{{ p.text }}</span>
                <span v-if="p.fixes.length" class="flex gap-2">
                  <WButton
                    v-for="f in p.fixes"
                    :key="f"
                    :aria-label="`${FIX_LABEL[f]} for ${a.label}`"
                    @click="fix(a, f, $event)"
                    >{{ FIX_LABEL[f] }}</WButton
                  >
                </span>
              </li>
            </ul>

            <ul
              v-if="problems(a, false).length"
              class="mt-2 flex flex-col gap-1.5"
              :aria-label="`Problems with ${a.label}`"
            >
              <!-- The warning wraps in its own column; its fix stays beside it. -->
              <li v-for="(p, k) in problems(a, false)" :key="k" class="flex items-center gap-x-3">
                <WTooltip
                  v-if="p.tooltip"
                  :text="p.tooltip"
                  :card="a.syncProblem && p.fixes.includes('retrySync') ? () => syncTip(a.syncProblem!) : undefined"
                  class="min-w-0 text-left text-13 font-medium wrap-anywhere text-attn"
                  >{{ p.text }}</WTooltip
                >
                <span v-else class="min-w-0 text-13 font-medium text-attn">{{ p.text }}</span>
                <span v-if="p.fixes.length" class="flex shrink-0 gap-2">
                  <WButton
                    v-for="f in p.fixes"
                    :key="f"
                    :aria-label="`${FIX_LABEL[f]} for ${a.label}`"
                    :icon="f === 'retrySync' ? RotateCw : undefined"
                    :busy="f === 'retrySync' && retrying === a.id"
                    @click="fix(a, f, $event)"
                    >{{ FIX_LABEL[f] }}</WButton
                  >
                </span>
              </li>
            </ul>
          </div>
        </div>

        <!-- Main's cell covers its routing and status hooks together; its tooltip says so. -->
        <span role="cell" class="flex min-w-0 flex-wrap items-center gap-x-2 gap-y-1.5" data-hooks>
          <component
            :is="a.id === 'main' ? WTooltip : 'span'"
            v-bind="a.id === 'main' ? { text: 'The routing hook and the status hook' } : {}"
            :class="[
              'inline-flex items-center gap-1.5 text-left text-13',
              hooks(a).tone === 'ok'
                ? 'text-secondary'
                : hooks(a).tone === 'attn'
                  ? 'font-medium text-attn'
                  : 'text-tertiary',
            ]"
          >
            <Check v-if="hooks(a).tone === 'ok'" class="size-4 shrink-0 text-act-working" aria-hidden="true" />{{
              hooks(a).text
            }}
          </component>
          <WButton
            v-if="hooks(a).repair"
            :aria-label="`Repair the hooks of ${a.label}`"
            @click="run(() => api.repairHooks(a.id))"
            >Repair</WButton
          >
        </span>

        <span role="cell" class="flex justify-center">
          <WSwitch
            v-if="a.id !== 'main'"
            :model-value="a.enabled"
            :label="a.enabled ? `Stop using ${a.label}` : `Use ${a.label}`"
            @update:model-value="setUse(a, $event)"
          />
        </span>

        <span role="cell" class="flex justify-end gap-1">
          <WIconButton
            size="row"
            :icon="Pencil"
            :label="`Edit ${a.label}`"
            tip="Edit"
            data-edit
            @click="edit(a, 'edit')"
          />
          <WIconButton
            v-if="a.id !== 'main'"
            size="row"
            danger
            :icon="Trash2"
            :label="`Remove ${a.label}`"
            tip="Remove"
            data-remove
            @click="edit(a, 'remove')"
          />
        </span>
      </WTableRow>
    </WTable>

    <section v-if="store.state?.main" aria-labelledby="main-reserve-heading" class="mt-2 flex flex-col gap-2.5">
      <h3 id="main-reserve-heading" class="text-14 font-semibold">{{ store.state.main.label }}'s reserve</h3>
      <SettingGroup>
        <SettingRow title="Keep for my own work" label-id="reserve-label" even>
          <template #help>The share of {{ store.state.main.label }}'s week kept for your own work.</template>
          <WSlider
            v-model="reserve"
            labelledby="reserve-label"
            :min="0"
            :max="50"
            :step="5"
            :value-text="`${reserve}% of its week`"
            @commit="saveReserve"
          />
          <span class="text-13 whitespace-nowrap text-secondary tabular-nums">{{ reserve }}% of its week</span>
          <template #below>
            <div class="flex flex-col gap-1 rounded-lg bg-row-hover p-3 tabular-nums" data-reserve-explanation>
              <p class="text-13 text-secondary" data-hand-off>{{ reserveLines?.point }}</p>
              <p class="text-12 text-tertiary" data-reserve-why>{{ reserveLines?.why }}</p>
            </div>
          </template>
        </SettingRow>
        <SettingRow title="My work hours" for="work-hours">
          <template #help
            >{{ store.state.main.label }}'s reserve shrinks only during these hours, so evenings and weekends keep
            it.</template
          >
          <WSwitch
            id="work-hours"
            :model-value="workHours !== null"
            label="My work hours"
            @update:model-value="saveWorkHours($event ? FIRST : null)"
          />
          <template v-if="workHours" #below>
            <div class="grid grid-cols-work-hours items-center gap-x-3 gap-y-3">
              <span class="text-12 text-tertiary">Days</span>
              <div role="group" aria-label="Work days" class="flex flex-wrap gap-2">
                <template v-for="(name, k) in WEEKDAYS" :key="name">
                  <WTooltip v-if="days.length === 1 && days.includes(k + 1)" text="At least one day" as-child>
                    <ToggleChip :pressed="true" aria-disabled="true">{{ name }}</ToggleChip>
                  </WTooltip>
                  <ToggleChip v-else :pressed="days.includes(k + 1)" @click="toggleDay(k + 1)">{{ name }}</ToggleChip>
                </template>
              </div>
              <span class="text-12 text-tertiary">Hours</span>
              <span class="flex items-center gap-3">
                <WSlider
                  :model-value="hours"
                  range
                  label="Work hours"
                  :thumb-labels="['Work hours start', 'Work hours end']"
                  :value-texts="[clock(hours[0] ?? 0), clock(hours[1] ?? 0)]"
                  :min="0"
                  :max="1440"
                  :step="30"
                  class="max-w-120"
                  @update:model-value="moveHours"
                  @commit="saveHours"
                />
                <span class="text-13 whitespace-nowrap text-secondary tabular-nums" data-work-hours>{{
                  workHoursText({ from: hours[0] ?? 0, to: hours[1] ?? 0 })
                }}</span>
              </span>
            </div>
          </template>
        </SettingRow>
      </SettingGroup>
    </section>
  </div>
  <AccountEditModal
    v-model:open="editOpen"
    :account="editing?.account ?? null"
    :mode="editing?.mode ?? 'edit'"
    @busy="removing"
  />
</template>
