<script setup lang="ts">
// DevOps: the user's open work items from Azure DevOps, one quiet list. The tabs are links (#/devops, #/devops/release…),
// so back and forward work, and so are the rows: an item opens beside the list, or in its place in a narrow window
// (#/devops/57595). What is under way is grouped by stage, kind or who has it, after what needs the user: the items with a
// chat that waits, wherever they stand. The last list is the chats that belong to no item. Amber only says what the user
// must do: answer a chat, give Warden another token, or other names.
import { Hand, RefreshCw, Search, X } from '@lucide/vue';
import { useEventListener, useLocalStorage } from '@vueuse/core';
import { computed, nextTick, ref, useTemplateRef, watch } from 'vue';
import type { WorkItem } from '../api';
import KindMark from '../components/KindMark.vue';
import ListBand from '../components/ListBand.vue';
import PageHeader from '../components/PageHeader.vue';
import SegmentedControl from '../components/SegmentedControl.vue';
import SessionRow from '../components/SessionRow.vue';
import StageDot from '../components/StageDot.vue';
import WButton from '../components/WButton.vue';
import WhoMark from '../components/WhoMark.vue';
import WIconButton from '../components/WIconButton.vue';
import WTextField from '../components/WTextField.vue';
import { useDevOps, useOpenItem } from '../devops';
import { resetTime } from '../format';
import { go, openSettings, route, WORK_TABS, workPath, type WorkTab } from '../route';
import { chatsOpen, sessionTree, stillShown } from '../sessions';
import { accountLabel, store } from '../store';
import {
  groupsOf,
  holderOf,
  listOf,
  matches,
  NEEDS,
  saidOf,
  sorted,
  type GroupBy,
  type Holder,
  type WorkGroup,
} from '../work';
import WorkPanel from './WorkPanel.vue';
import WorkRow from './WorkRow.vue';

const feed = useDevOps();
const { data, error, reading, readNow } = feed;

const connected = computed(() => !!store.state?.devops);
const tab = computed(() => route.tab.value);

const NAME: Record<WorkTab, string> = {
  active: 'Active',
  'not-started': 'Not started',
  release: 'Waiting for release',
  quiet: 'Gone quiet',
  chats: 'Chats',
};
const chats = computed(() => stillShown(store.state?.sessions ?? [], store.now));
const chatsOf = (id: number) => chats.value.filter((s) => s.workItems.includes(id));
const holders = computed(() => new Map(data.value?.items.map((i) => [i.id, holderOf(i, chatsOf(i.id))])));
const has = (i: WorkItem): Holder => holders.value.get(i.id) ?? holderOf(i, []);
/** The items by list; what needs the user is always among those under way. */
const lists = computed(() => {
  const all: Record<WorkTab, WorkItem[]> = { active: [], 'not-started': [], release: [], quiet: [], chats: [] };
  for (const item of data.value?.items ?? []) all[listOf(item, has(item).waits !== null, store.now)].push(item);
  return all;
});
/** The chats that belong to no item, each under the one that started it. */
const apart = computed(() => chats.value.filter((s) => !s.workItems.length));
const chatRows = computed(() =>
  sessionTree(
    apart.value.filter(
      (s) =>
        !q.value ||
        matches(q.value, [s.name, s.project, s.doing, s.signedInAs ?? accountLabel(store.state, s.accountId)]),
    ),
  ),
);
/** Why a chat could not be opened. */
const refused = ref<string | null>(null);
const count = (t: WorkTab): number =>
  t === 'chats' ? sessionTree(apart.value).filter((r) => r.depth === 0).length : lists.value[t].length;

// ---- Search ----

const query = ref('');
const searching = ref(false);
const page = useTemplateRef<HTMLElement>('page');
const q = computed(() => query.value.trim());

async function search(on: boolean): Promise<void> {
  if (on) uncover();
  searching.value = on;
  query.value = '';
  await nextTick();
  page.value?.querySelector<HTMLElement>(on ? 'input[type=search]' : '[data-find]')?.focus();
}
watch(tab, () => {
  refused.value = null;
  searching.value = false;
  query.value = '';
});
// Ctrl+F and no single letter: a page-wide key without a modifier gets in the way of speech input (WCAG 2.1.4).
useEventListener(window, 'keydown', (e: KeyboardEvent) => {
  if (e.defaultPrevented || !connected.value || document.querySelector('[role=dialog]')) return;
  if (e.key.toLowerCase() === 'f' && e.ctrlKey && !e.altKey && !e.shiftKey && !e.metaKey) {
    e.preventDefault();
    if (searching.value) page.value?.querySelector<HTMLInputElement>('input[type=search]')?.select();
    else void search(true);
  }
  if (e.key === 'Escape' && (searching.value || opened.value !== null)) {
    e.preventDefault();
    // The item first: a search is still there to pick the next from.
    void (opened.value !== null ? close() : search(false));
  }
});

// ---- The open item ----

const { view, error: itemError } = useOpenItem(route.item, feed);
/** The open item's number, once the list is here. */
const opened = computed(() => (connected.value && data.value?.readAt ? route.item.value : null));
const row = computed(() => data.value?.items.find((i) => i.id === opened.value) ?? null);
const list = useTemplateRef<HTMLElement>('list');
const panel = useTemplateRef<InstanceType<typeof WorkPanel>>('panel');

/** The item is in the list's place, in a narrow window. */
const covers = (): boolean => !!list.value && getComputedStyle(list.value).display === 'none';
/** It takes focus there: its row is not there to keep it. Opened from elsewhere, its row may be far down the list. */
watch(
  opened,
  async (id) => {
    if (id === null) return;
    await nextTick();
    if (covers()) panel.value?.focus();
    else page.value?.querySelector(`[data-item="${id}"]`)?.scrollIntoView({ block: 'nearest' });
  },
  { immediate: true },
);
/** Searching or grouping the list brings it back. */
function uncover(): void {
  if (covers()) go(workPath(tab.value));
}
async function close(): Promise<void> {
  const id = opened.value;
  go(workPath(tab.value));
  // Its group may have been folded since.
  for (const g of groups.value) if (g.items.some((i) => i.id === id)) fold(foldKey(g), false);
  await nextTick();
  const back = page.value?.querySelector<HTMLElement>(`[data-item="${id}"]`);
  (back ?? page.value?.querySelector<HTMLElement>('nav [aria-current=page]'))?.focus();
}

// ---- The list ----

const GROUPS: { value: GroupBy; label: string }[] = [
  { value: 'stage', label: 'Stage' },
  { value: 'kind', label: 'Kind' },
  { value: 'who', label: 'Who' },
];
/** Remembered in the window's own storage. */
const kept = useLocalStorage<string>('warden.devops.group', 'stage');
const groupBy = computed<GroupBy>({
  get: () => GROUPS.find((g) => g.value === kept.value)?.value ?? 'stage',
  set: (v) => {
    kept.value = v;
    uncover();
  },
});
const listed = computed(() => lists.value[tab.value].filter((i) => !q.value || matches(q.value, saidOf(i, has(i)))));
const groups = computed(() => groupsOf(listed.value, groupBy.value, has));
/** What needs the user is one group, whatever the others are by. */
const foldKey = (g: WorkGroup): string => (g.key === NEEDS ? NEEDS : `${groupBy.value}:${g.key}`);

const folded = ref(new Set<string>());
/** What is folded while searching: nothing at first, so a match never hides, and nothing of it stays. */
const foldedInSearch = ref(new Set<string>());
watch(q, () => foldedInSearch.value.clear());
const folds = computed(() => (q.value ? foldedInSearch.value : folded.value));
function fold(key: string, on: boolean): void {
  if (on) folds.value.add(key);
  else folds.value.delete(key);
}

const EMPTY: Record<WorkTab, string> = {
  active: 'Nothing under way right now.',
  'not-started': 'Nothing waits to be started.',
  release: 'Nothing waits for a release.',
  quiet: 'Nothing has gone quiet: everything under way changed in the last 30 days.',
  chats: 'Every chat belongs to one of your work items.',
};
const none = computed(() => {
  if (!data.value?.readAt) return reading.value ? 'Reading your work items…' : 'Your work items could not be read.';
  if (tab.value === 'chats' && !q.value && !chats.value.length) return 'No chats right now.';
  // An older item may still turn up here.
  if (data.value.older !== 'ready' && tab.value !== 'chats')
    return q.value ? `Nothing here matches “${q.value}” so far.` : 'Nothing here so far.';
  return q.value ? `Nothing here matches “${q.value}”.` : EMPTY[tab.value];
});

// ---- What the user can do ----

const problem = computed(() => data.value?.problem ?? null);
const readText = computed(() => {
  if (reading.value) return 'Reading…';
  const at = data.value?.readAt;
  if (!at) return 'Not read yet';
  const today = new Date(at).toDateString() === new Date(store.now).toDateString();
  return `Read ${today ? 'at' : 'on'} ${resetTime(at, store.now)}`;
});
/** Said below the list until the items the user handed on long ago are among the others. */
const olderText = computed(() => {
  if (!data.value?.readAt) return null;
  if (data.value.older === 'wanted') return 'Still looking for older items you handed on…';
  if (data.value.older === 'failed')
    return 'Warden could not check older items you handed on. It tries again in an hour.';
  return null;
});
</script>

<template>
  <div ref="page" class="work-page absolute inset-0 flex flex-col">
    <PageHeader class="shrink-0 flex-wrap gap-y-2">
      <h1 class="text-20 font-semibold">DevOps</h1>
      <template v-if="connected">
        <WTextField
          v-if="searching"
          v-model="query"
          kind="search"
          :label="`Search ${NAME[tab]}`"
          :placeholder="`Search ${NAME[tab].toLowerCase()}`"
          autocomplete="off"
          spellcheck="false"
          class="work-tabs min-w-0 flex-auto"
        />
        <nav v-else aria-label="Lists" class="work-tabs flex min-w-0 flex-auto gap-0.5">
          <a
            v-for="t in WORK_TABS"
            :key="t"
            :href="`#/${workPath(t)}`"
            :aria-current="tab === t ? 'page' : undefined"
            :class="[
              'flex h-8 items-center gap-1.5 rounded-lg px-2.5 text-13 font-medium whitespace-nowrap focus-visible:outline-2 focus-visible:-outline-offset-1 focus-visible:outline-indicator',
              tab === t
                ? 'bg-active text-text shadow-active hov:bg-active-hover press:bg-press'
                : 'text-secondary hov:bg-chip-off hov:text-text press:bg-press press:text-text',
            ]"
            >{{ NAME[t]
            }}<span
              v-if="data?.readAt"
              :class="['font-normal tabular-nums', tab === t ? 'text-secondary' : 'text-tertiary']"
              >{{ count(t) }}</span
            ></a
          >
        </nav>
        <div class="flex shrink-0 items-center gap-2">
          <WButton
            variant="quiet"
            size="sm"
            :icon="RefreshCw"
            :busy="reading"
            :aria-label="reading ? undefined : `${readText}. Read now`"
            data-devops-read
            @click="!reading && readNow()"
            >{{ readText }}</WButton
          >
          <SegmentedControl
            v-if="tab === 'active'"
            v-model="groupBy"
            label="Group by"
            class="-my-px"
            :options="GROUPS"
          />
          <WIconButton
            v-if="searching"
            size="sm"
            :icon="X"
            label="Close search"
            tip="Close search (Esc)"
            @click="search(false)"
          />
          <WIconButton
            v-else
            size="sm"
            :icon="Search"
            label="Search"
            tip="Search (Ctrl+F)"
            aria-keyshortcuts="Control+F"
            data-find
            @click="search(true)"
          />
        </div>
      </template>
    </PageHeader>

    <section v-if="!connected" class="card flex flex-col items-start gap-3 p-4" aria-label="Not connected">
      <p class="text-13 text-secondary">Connect Warden to Azure DevOps to see your work items here.</p>
      <WButton variant="primary" @click="openSettings('devops')">Connect</WButton>
    </section>

    <div v-else class="flex min-h-0 flex-auto gap-4">
      <section
        ref="list"
        aria-labelledby="devops-list"
        :class="[
          'work-list card min-w-0 flex-col overflow-hidden',
          opened === null ? 'flex max-h-full flex-auto self-start' : 'work-split',
        ]"
      >
        <h2 id="devops-list" class="sr-only">{{ NAME[tab] }}</h2>
        <div
          v-if="problem && problem.kind !== 'waiting'"
          role="alert"
          class="flex flex-wrap items-center gap-x-3 gap-y-2 border-b border-divider px-4 py-2.5"
          data-devops-problem
        >
          <span class="min-w-0 flex-1 basis-80 text-13 font-medium text-attn">{{ problem.message }}</span>
          <WButton size="sm" @click="openSettings('devops')">{{
            problem.kind === 'token' ? 'Use another token' : 'Change it in Settings'
          }}</WButton>
        </div>
        <!-- Nothing here needs the user: Warden reads again on its own. -->
        <p
          v-else-if="problem || error"
          role="status"
          class="border-b border-divider px-4 py-2.5 text-13 text-secondary"
          data-devops-problem
        >
          {{ error ?? problem?.message }}
        </p>
        <div class="relative min-h-0 flex-auto overflow-y-auto" data-list>
          <p
            v-if="tab === 'chats' ? !data?.readAt || !chatRows.length : !listed.length"
            role="status"
            class="px-4 py-6 text-13 text-tertiary"
            data-devops-none
          >
            {{ none }}
          </p>
          <template v-else-if="tab === 'chats'">
            <p v-if="refused" role="alert" class="border-b border-divider px-4 py-2.5 text-13 font-medium text-attn">
              {{ refused }}
            </p>
            <ul class="now-list divide-y divide-divider">
              <SessionRow
                v-for="r in chatRows"
                :key="`${r.session.provider}:${r.session.id}`"
                :row="r"
                waits
                :opens="chatsOpen(chatRows, store.state)"
                @refused="refused = $event"
              />
            </ul>
            <p class="border-t border-divider px-4 py-3 text-12 text-tertiary">
              A chat shows with its work item when its name, branch or folder has the item’s number, or the chat that
              started it belongs there.
            </p>
          </template>
          <template v-else-if="tab === 'active'">
            <ListBand
              v-for="g in groups"
              :key="foldKey(g)"
              :name="g.name"
              :count="g.items.length"
              :folded="folds.has(foldKey(g))"
              :data-group="g.key"
              @update:folded="fold(foldKey(g), $event)"
            >
              <template v-if="g.items[0]" #mark>
                <Hand v-if="g.key === NEEDS" class="size-4 text-attn-icon" aria-hidden="true" />
                <StageDot v-else-if="groupBy === 'stage'" :stage="g.items[0].stage" />
                <KindMark v-else-if="groupBy === 'kind'" :kind="g.items[0].kind" />
                <WhoMark v-else :name="g.items[0].assignee" :you="has(g.items[0]).you" :works="has(g.items[0]).works" />
              </template>
              <WorkRow
                v-for="i in g.items"
                :key="i.id"
                :item="i"
                :has="has(i)"
                :href="`#/${workPath(tab, i.id)}`"
                :open="i.id === opened"
              />
            </ListBand>
          </template>
          <ul v-else class="divide-y divide-divider">
            <WorkRow
              v-for="i in sorted(listed, tab)"
              :key="i.id"
              :item="i"
              :has="has(i)"
              :href="`#/${workPath(tab, i.id)}`"
              :open="i.id === opened"
            />
          </ul>
          <p
            v-if="olderText && tab !== 'chats'"
            role="status"
            class="border-t border-divider px-4 py-3 text-12 text-tertiary"
            data-devops-older
          >
            {{ olderText }}
          </p>
        </div>
      </section>
      <WorkPanel
        v-if="opened !== null"
        :id="opened"
        ref="panel"
        :key="opened"
        :row="row"
        :chats="chatsOf(opened)"
        :view="view"
        :error="itemError"
        @close="close"
      />
    </div>
  </div>
</template>
