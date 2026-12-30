<script setup lang="ts">
// DevOps: the user's open work items from Azure DevOps, one quiet list. The tabs are links (#/devops, #/devops/release…),
// so back and forward work, and so are the rows: an item opens beside the list, or in its place in a narrow window
// (#/devops/57595), and the line between the two drags. Each list is a tree, as deep as DevOps has it (tree.ts), and
// what is under way can be grouped by stage, kind or who has it instead; before it comes what needs the user: the items
// with a chat that waits, wherever they stand. The last list is the chats that belong to no item. Amber only says what the
// user must do: answer a chat, give Warden another token, or other names.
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
import WSplitter from '../components/WSplitter.vue';
import WTextField from '../components/WTextField.vue';
import { useDevOps, useOpenItem } from '../devops';
import { resetTime } from '../format';
import { remember } from '../recent';
import { go, openSettings, route, WORK_TABS, workPath, type WorkTab } from '../route';
import { chatsOpen, sessionTree, stillShown } from '../sessions';
import { offerCommands } from '../shell/commands';
import { accountLabel, store } from '../store';
import { above, branchOf, pathTo, startsFolded, treesOf, wayTo, type Known, type WorkLine } from '../tree';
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
import WorkTreeRows from './WorkTreeRows.vue';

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
/** Everything the page has: the items, what they are in, and the user's tasks in them. */
const known = computed<Known>(() => data.value ?? { items: [], parents: [], tasks: [] });
const byId = computed(
  () => new Map([...known.value.items, ...known.value.parents, ...known.value.tasks].map((i) => [i.id, i])),
);
const parentOf = (i: WorkItem | null): WorkItem | null => byId.value.get(i?.parent ?? -1) ?? null;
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
  asked.value = false;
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
const row = computed(() => byId.value.get(opened.value ?? -1) ?? null);
const isTask = (id: number): boolean => known.value.tasks.some((t) => t.id === id);
watch(opened, (id) => id !== null && remember(id), { immediate: true });
const list = useTemplateRef<HTMLElement>('list');
const panel = useTemplateRef<InstanceType<typeof WorkPanel>>('panel');

/** The list's part of the page beside an open item, in percent, once the user dragged it. */
const share = useLocalStorage<number>('warden.devops.list', 0, { writeDefaults: false });
const pageWidth = (): number => list.value?.parentElement?.clientWidth ?? 0;
/** What both need at least (work-split in tokens.css). */
const bounds = () => ({ now: list.value?.offsetWidth ?? 0, min: 440, max: pageWidth() - 472 });
const resize = (width: number): void => {
  share.value = Number(((width / Math.max(1, pageWidth())) * 100).toFixed(2));
};

/** The item is in the list's place, in a narrow window. */
const covers = (): boolean => !!list.value && getComputedStyle(list.value).display === 'none';
/** Searching or grouping the list brings it back. */
function uncover(): void {
  if (covers()) go(workPath(tab.value));
}
async function close(): Promise<void> {
  const id = opened.value === null ? null : nearest(opened.value);
  go(workPath(tab.value));
  // It may have been folded away since.
  if (id !== null) unfold(id);
  await nextTick();
  const back = page.value?.querySelector<HTMLElement>(`[data-item="${id}"]`);
  (back ?? page.value?.querySelector<HTMLElement>('nav [aria-current=page], input[type=search]'))?.focus();
}

// ---- The list ----

type View = 'tree' | GroupBy;
const VIEWS: { value: View; label: string }[] = [
  { value: 'tree', label: 'Tree' },
  { value: 'stage', label: 'Stage' },
  { value: 'kind', label: 'Kind' },
  { value: 'who', label: 'Who' },
];
/** Remembered in the window's own storage. */
const kept = useLocalStorage<string>('warden.devops.view', 'tree', { writeDefaults: false });
/** The tree in place of the groups, for now: an item was opened that only the tree has. */
const asked = ref(false);
const viewBy = computed<View>({
  get: () => (asked.value ? 'tree' : (VIEWS.find((g) => g.value === kept.value)?.value ?? 'tree')),
  set: (v) => {
    asked.value = false;
    kept.value = v;
    uncover();
  },
});
/** Only what is under way has the other views. */
const asTree = computed(() => tab.value !== 'active' || viewBy.value === 'tree');
const finds = (i: WorkItem): boolean => matches(q.value, saidOf(i, has(i)));
/** The items whose tasks a search finds, and the tasks on the way to those. */
const byTask = computed(
  () => new Set(q.value ? known.value.tasks.filter(finds).flatMap((t) => wayTo(known.value, t).map((i) => i.id)) : []),
);
/** A tree also shows an item's tasks and what it is in, so a search looks there too. */
const listed = computed(() =>
  lists.value[tab.value].filter(
    (i) =>
      !q.value ||
      finds(i) ||
      (asTree.value &&
        (byTask.value.has(i.id) || above(known.value, i).some((p) => !lists.value[tab.value].includes(p) && finds(p)))),
  ),
);
const groups = computed(() =>
  tab.value === 'active' ? groupsOf(listed.value, viewBy.value === 'tree' ? null : viewBy.value, has) : [],
);

const where = (i: WorkItem): WorkTab | typeof NEEDS => (has(i).waits !== null ? NEEDS : listOf(i, false, store.now));
/** What needs the user is a group of its own above the trees, each item with only its tasks. */
const trees = computed(() => {
  if (!asTree.value) return [];
  const rest = tab.value === 'active' ? listed.value.filter((i) => has(i).waits === null) : listed.value;
  // While searching, what a parent has elsewhere is what the search left out.
  return treesOf(sorted(rest, tab.value), known.value, q.value ? null : where);
});
const alone = computed(() => trees.value.filter((t) => t.alone));
const needs = computed(() =>
  asTree.value ? groups.value.flatMap((g) => g.items.flatMap((i) => branchOf(i, known.value))) : [],
);

/** How deep the list goes: the narrowest list indents a deep one less, so that its titles keep room. */
const deepest = computed(() =>
  [...trees.value.flatMap((t) => t.lines), ...needs.value].reduce((most, l) => Math.max(most, l.depth), 1),
);
const aloneGroup = computed(() => alone.value.length < trees.value.length + groups.value.length);
/** What every row of the trees is given. */
const rowsHave = computed(() => ({ tab: tab.value, opened: opened.value, has, parentOf }));

/** What the user folded or unfolded: groups by their name, and the lines of the trees by their item, against how each starts. */
const turned = ref(new Set<string | number>());
/** The same while searching, where nothing that matches starts folded, and nothing of it stays. */
const turnedInSearch = ref(new Set<string | number>());
watch(q, () => turnedInSearch.value.clear());
const turns = computed(() => (q.value ? turnedInSearch.value : turned.value));
function turn(key: string | number): void {
  if (!turns.value.delete(key)) turns.value.add(key);
}
const ALONE = 'alone';
/** What needs the user is one group, whatever the others are by. */
const foldKey = (g: WorkGroup): string => (g.key === NEEDS ? NEEDS : `${viewBy.value}:${g.key}`);
const lineFolded = (l: WorkLine): boolean =>
  (q.value ? l.tasksOnly && !byTask.value.has(l.item.id) : startsFolded(l)) !== turns.value.has(l.item.id);

/** Brings an item's row out of what is folded. */
function unfold(id: number): void {
  const open = (key: string) => turns.value.delete(key);
  const lines = (l: WorkLine[]): boolean => {
    const path = pathTo(l, id);
    for (const over of path ?? []) if (lineFolded(over)) turn(over.item.id);
    return path !== null;
  };
  for (const g of groups.value) {
    const here = asTree.value ? lines(needs.value) : g.items.some((i) => i.id === id);
    if (here) open(foldKey(g));
  }
  for (const t of trees.value) if (lines(t.lines) && t.alone) open(ALONE);
}
/** Whether an item has a row here, be it folded away. */
const stands = (id: number): boolean =>
  asTree.value
    ? [needs.value, ...trees.value.map((t) => t.lines)].some((lines) => pathTo(lines, id))
    : groups.value.some((g) => g.items.some((i) => i.id === id));
/** The row to go back to from an item: its own, else that of what it is in, else of an item in it. A task has none by
 *  stage, kind or who, and neither has a parent with nothing else here than what needs the user. */
function nearest(id: number): number | null {
  const item = byId.value.get(id);
  if (!item) return null;
  const under = known.value.items.filter((i) => above(known.value, i).includes(item));
  return [item, ...above(known.value, item), ...under].find((i) => stands(i.id))?.id ?? null;
}
/** Opened from elsewhere, an item can be one that the search left out, or a task or a parent, which no group has. */
function makeRoom(id: number): void {
  if (stands(id) || !byId.value.has(id)) return;
  if (searching.value) {
    searching.value = false;
    query.value = '';
  }
  if (asTree.value || stands(id)) return;
  asked.value = true;
  // An item of another list has no row in this one's tree either.
  if (!stands(id)) asked.value = false;
}
/** An item in the list's place takes focus: its row is not there to keep it. Opened from elsewhere, its row may be far
 *  down the list, or folded away. */
watch(
  opened,
  async (id) => {
    if (id === null) return;
    makeRoom(id);
    unfold(id);
    await nextTick();
    if (covers()) panel.value?.focus();
    else page.value?.querySelector(`[data-item="${id}"]`)?.scrollIntoView({ block: 'nearest' });
  },
  { immediate: true },
);

offerCommands(() =>
  connected.value
    ? [
        ...(searching.value
          ? []
          : [
              {
                key: 'search',
                name: 'Search this list',
                icon: Search,
                keys: ['Ctrl', 'F'],
                run: () => void search(true),
              },
            ]),
        { key: 'read', name: 'Read DevOps again', icon: RefreshCw, run: () => void readNow() },
      ]
    : [],
);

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
          <SegmentedControl v-if="tab === 'active'" v-model="viewBy" label="Show as" class="-my-px" :options="VIEWS" />
          <WIconButton
            v-if="searching"
            size="sm"
            :icon="X"
            label="Close search"
            tip="Close search"
            keys="Esc"
            @click="search(false)"
          />
          <WIconButton
            v-else
            size="sm"
            :icon="Search"
            label="Search"
            tip="Search"
            keys="Ctrl+F"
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

    <div v-else class="flex min-h-0 flex-auto" :style="share ? { '--work-list': `${share}%` } : undefined">
      <section
        id="devops-pane"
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
        <div class="relative min-h-0 flex-auto overflow-y-auto" :style="{ '--deepest': deepest }" data-list>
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
          <template v-else>
            <ListBand
              v-for="g in groups"
              :key="foldKey(g)"
              :name="g.name"
              :count="g.items.length"
              :folded="turns.has(foldKey(g))"
              :undivided="asTree"
              :data-group="g.key"
              @update:folded="turn(foldKey(g))"
            >
              <template v-if="g.items[0]" #mark>
                <Hand v-if="g.key === NEEDS" class="size-4 text-attn-icon" aria-hidden="true" />
                <StageDot v-else-if="viewBy === 'stage'" :stage="g.items[0].stage" />
                <KindMark v-else-if="viewBy === 'kind'" :kind="g.items[0].kind" />
                <WhoMark v-else :name="g.items[0].assignee" :you="has(g.items[0]).you" :works="has(g.items[0]).works" />
              </template>
              <WorkTreeRows v-if="asTree" :lines="needs" :folded="lineFolded" v-bind="rowsHave" @fold="turn" />
              <template v-else>
                <WorkRow
                  v-for="i in g.items"
                  :key="i.id"
                  :item="i"
                  :has="has(i)"
                  :parent="parentOf(i)"
                  :href="`#/${workPath(tab, i.id)}`"
                  :open="i.id === opened"
                />
              </template>
            </ListBand>
            <template v-for="t in trees" :key="t.head">
              <ul v-if="!t.alone" class="border-t border-divider first:border-t-0" :data-tree="t.head">
                <WorkTreeRows :lines="t.lines" :folded="lineFolded" v-bind="rowsHave" @fold="turn" />
              </ul>
            </template>
            <!-- What is in nothing: a group only where there are trees or groups to tell it from. -->
            <component
              :is="aloneGroup ? ListBand : 'ul'"
              v-if="alone.length"
              v-bind="
                aloneGroup
                  ? { name: 'On their own', count: alone.length, folded: turns.has(ALONE), undivided: true }
                  : {}
              "
              data-alone
              @update:folded="turn(ALONE)"
            >
              <WorkTreeRows
                :lines="alone.flatMap((t) => t.lines)"
                :folded="lineFolded"
                v-bind="rowsHave"
                @fold="turn"
              />
            </component>
          </template>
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
      <WSplitter
        v-if="opened !== null"
        label="Width of the list"
        controls="devops-pane"
        :bounds="bounds"
        @move="resize"
        @reset="share = 0"
      />
      <WorkPanel
        v-if="opened !== null"
        :id="opened"
        ref="panel"
        :key="opened"
        :row="row"
        :is-step="isTask(opened)"
        :parent="parentOf(row)"
        :tab="tab"
        :chats="chatsOf(opened)"
        :view="view"
        :error="itemError"
        @close="close"
      />
    </div>
  </div>
</template>
