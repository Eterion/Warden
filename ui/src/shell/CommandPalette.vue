<script setup lang="ts">
// Ctrl+K: one field that finds a work item, a chat, a page or an action, over any page. Before anything is typed it has
// what waits for the user, the items they opened last, and what they can do and where they can go. Enter does it, and
// Ctrl+Enter opens an item in Azure DevOps. It holds nothing that cannot be undone: no reset is used, no account removed
// and Warden not quit from here.
import {
  AppWindow,
  ChartNoAxesColumn,
  CornerDownLeft,
  ExternalLink,
  MemoryStick,
  Moon,
  Newspaper,
  Palette,
  PanelLeft,
  Plus,
  RefreshCw,
  Search,
  Settings,
  Sun,
  Users,
} from '@lucide/vue';
import { DialogContent, DialogOverlay, DialogPortal, DialogRoot, DialogTitle } from 'reka-ui';
import { computed, nextTick, ref, useTemplateRef, watch } from 'vue';
import { api, type Session, type WorkItem } from '../api';
import DevOpsIcon from '../components/DevOpsIcon.vue';
import KindMark from '../components/KindMark.vue';
import StagePill from '../components/StagePill.vue';
import StateIcon from '../components/StateIcon.vue';
import { useDevOps } from '../devops';
import { recent } from '../recent';
import { go, openAddAccount, openSettings, route, workPath } from '../route';
import { sessionName, shownState, stillShown, waitsSince } from '../sessions';
import { act, refreshUsage, store } from '../store';
import { useThemeSwitch } from '../theme';
import { listedFor } from '../tree';
import { howLong, listOf } from '../work';
import { commandsOpen, found, offered, useCommandsKey, wordsOf, type Command, type CommandGroup } from './commands';
import { collapsed, toggleSidebar } from './sidebar';

useCommandsKey();
const { activeTheme, switchTheme } = useThemeSwitch();
/** What the pages read last, and read again only while this is open. */
const { data, reading } = useDevOps({ wanted: () => commandsOpen.value, older: false });
const connected = computed(() => !!store.state?.devops);
const chats = computed(() => stillShown(store.state?.sessions ?? [], store.now));

// ---- What there is ----

function openItem(i: WorkItem): void {
  const at = (data.value && listedFor(data.value, i.id)) ?? i;
  const waits = chats.value.some((s) => s.workItems.includes(at.id) && waitsSince(s) !== null);
  go(workPath(listOf(at, waits, store.now), i.id));
}
const itemCommand = (i: WorkItem): Command => ({
  key: `item:${i.id}`,
  name: i.title,
  words: `${i.id} ${i.typeName} ${i.state} ${i.assignee ?? ''}`,
  item: i,
  does: 'Open',
  run: () => openItem(i),
  inDevOps: store.state?.desktop ? () => act(() => api.openDevOps({ item: i.id })) : undefined,
});
const items = computed(() =>
  connected.value && data.value ? [...data.value.items, ...data.value.tasks, ...data.value.parents] : [],
);

function chatCommand(s: Session): Command {
  const inApp = s.inApp && !!store.state?.desktop;
  return {
    key: `chat:${s.provider}:${s.id}`,
    name: sessionName(s),
    beside: s.doing,
    words: s.project ?? '',
    chat: s,
    does: inApp ? 'Open chat' : 'Show on the Overview',
    run: () => (inApp ? act(() => api.openSession(s.id)) : go('')),
  };
}

const pages = computed<Command[]>(() => [
  { key: 'go:overview', name: 'Overview', icon: ChartNoAxesColumn, run: () => go('') },
  ...(connected.value
    ? [
        { key: 'go:devops', name: 'DevOps', words: 'active work items', icon: DevOpsIcon, run: () => go('devops') },
        { key: 'go:not-started', name: 'DevOps: Not started', icon: DevOpsIcon, run: () => go('devops/not-started') },
        { key: 'go:release', name: 'DevOps: Waiting for release', icon: DevOpsIcon, run: () => go('devops/release') },
        { key: 'go:quiet', name: 'DevOps: Gone quiet', icon: DevOpsIcon, run: () => go('devops/quiet') },
        { key: 'go:chats', name: 'DevOps: Chats', icon: DevOpsIcon, run: () => go('devops/chats') },
      ]
    : []),
  { key: 'go:memory', name: 'Memory', icon: MemoryStick, run: () => go('memory') },
  { key: 'go:news', name: 'News', icon: Newspaper, run: () => go('news') },
]);
const settings: Command[] = [
  { key: 'set:app', name: 'Settings: App', icon: AppWindow, run: () => openSettings('app') },
  {
    key: 'set:appearance',
    name: 'Settings: Appearance',
    words: 'theme accent colour',
    icon: Palette,
    run: () => openSettings('appearance'),
  },
  {
    key: 'set:accounts',
    name: 'Settings: Accounts',
    words: 'reserve work hours',
    icon: Users,
    run: () => openSettings('accounts'),
  },
  { key: 'set:devops', name: 'Settings: DevOps', words: 'token', icon: DevOpsIcon, run: () => openSettings('devops') },
];
const actions = computed<Command[]>(() => [
  ...offered.value,
  { key: 'do:usage', name: 'Read usage again', icon: RefreshCw, run: () => void refreshUsage() },
  {
    key: 'do:theme',
    name: activeTheme.value === 'dark' ? 'Switch to the light theme' : 'Switch to the dark theme',
    icon: activeTheme.value === 'dark' ? Sun : Moon,
    run: switchTheme,
  },
  {
    key: 'do:sidebar',
    name: collapsed.value ? 'Expand the sidebar' : 'Collapse the sidebar',
    icon: PanelLeft,
    keys: ['Ctrl', 'B'],
    run: toggleSidebar,
  },
  { key: 'do:add', name: 'Add account', icon: Plus, run: openAddAccount },
]);

// ---- What shows ----

const query = ref('');
const words = computed(() => wordsOf(query.value));
const groups = computed<CommandGroup[]>(() => {
  if (!commandsOpen.value) return [];
  if (words.value.length)
    return found(
      [
        { name: 'Work items', commands: items.value.map(itemCommand), most: 6 },
        { name: 'Chats', commands: chats.value.map(chatCommand), most: 5 },
        { name: 'Actions', commands: actions.value, most: 4 },
        { name: 'Go to', commands: [...pages.value, ...settings], most: 5 },
      ],
      words.value,
    );
  const waiting = chats.value.filter((s) => waitsSince(s) !== null).sort((a, b) => waitsSince(a)! - waitsSince(b)!);
  const lately = recent.value.flatMap((id) => items.value.find((i) => i.id === id && id !== route.item.value) ?? []);
  const main = pages.value.filter((p) => !p.name.startsWith('DevOps:'));
  return [
    { name: 'Needs you', commands: waiting.slice(0, 3).map(chatCommand) },
    { name: 'Opened lately', commands: lately.slice(0, 3).map(itemCommand) },
    { name: 'Actions', commands: actions.value },
    {
      name: 'Go to',
      commands: [...main, { key: 'set', name: 'Settings', icon: Settings, run: () => openSettings() }],
    },
  ].filter((g) => g.commands.length);
});
const all = computed(() => groups.value.flatMap((g) => g.commands));
/** The one Enter takes: it stays the same while others come and go. */
const picked = ref<string | null>(null);
const now = computed(() => all.value.find((c) => c.key === picked.value) ?? all.value[0] ?? null);
const none = computed(() =>
  connected.value && !data.value?.readAt && reading.value
    ? 'Reading your work items…'
    : `Nothing matches “${query.value.trim()}”.`,
);

const list = useTemplateRef<HTMLElement>('list');
const field = useTemplateRef<HTMLInputElement>('field');
const problem = ref<string | null>(null);
watch(query, () => {
  picked.value = null;
  problem.value = null;
  if (list.value) list.value.scrollTop = 0;
});

// ---- Opening, closing and doing it ----

let opener: HTMLElement | null = null;
/** Focus went back already, before what was picked ran: that may have moved it on. */
let gaveBack = false;
watch(
  commandsOpen,
  (on) => {
    if (!on) return;
    opener = document.activeElement instanceof HTMLElement ? document.activeElement : null;
    gaveBack = false;
    query.value = '';
    picked.value = null;
    problem.value = null;
  },
  { flush: 'sync' },
);
function giveBack(): void {
  if (gaveBack) return;
  gaveBack = true;
  if (opener?.isConnected) opener.focus({ preventScroll: true });
}

async function run(c: Command | null, inDevOps = false): Promise<void> {
  if (!c) return;
  const outside = inDevOps ? c.inDevOps : c.chat?.inApp && store.state?.desktop ? c.run : null;
  if (outside) {
    // It opens another app: closed once that worked, else it says why not.
    problem.value = (await outside()) ?? null;
    if (!problem.value) commandsOpen.value = false;
    return;
  }
  commandsOpen.value = false;
  await nextTick();
  giveBack();
  void c.run();
}
function key(e: KeyboardEvent): void {
  const n = all.value.length;
  const at = now.value ? all.value.indexOf(now.value) : 0;
  const to = { ArrowDown: at + 1, ArrowUp: at + n - 1 }[e.key];
  if (to !== undefined && n) {
    picked.value = all.value[to % n]!.key;
    void nextTick(() => list.value?.querySelector('[aria-selected=true]')?.scrollIntoView({ block: 'nearest' }));
  } else if (e.key === 'Enter') void run(now.value, e.ctrlKey);
  else return;
  e.preventDefault();
}
/** What the line at the bottom says with its keys, for screen readers, the same whatever is picked. */
const help = computed(() =>
  [
    'Up and Down choose, Enter does it.',
    ...(connected.value && store.state?.desktop ? ['Ctrl+Enter opens a work item in Azure DevOps.'] : []),
    'Escape closes.',
  ].join(' '),
);
const idOf = (c: Command): string => `command-${c.key.replaceAll(':', '-')}`;
const waited = (s: Session): string => {
  const since = waitsSince(s);
  return since === null ? '' : `for ${howLong(since, store.now)}`;
};
const KEY =
  'inline-flex h-5 min-w-5 items-center font-sans justify-center rounded-md bg-row-press px-1.5 text-11 font-medium text-secondary';
</script>

<template>
  <DialogRoot v-model:open="commandsOpen">
    <DialogPortal>
      <DialogOverlay
        class="fixed inset-0 z-30 bg-overlay data-[state=closed]:animate-fade-out data-[state=open]:animate-fade-in"
      />
      <DialogContent
        :aria-describedby="undefined"
        class="fixed inset-0 z-40 flex items-start justify-center p-8 pt-24 text-text outline-none data-[state=closed]:animate-modal-out data-[state=open]:animate-modal-in"
        @click="$event.target === $event.currentTarget && (commandsOpen = false)"
        @open-auto-focus.prevent="field?.focus()"
        @close-auto-focus.prevent="giveBack"
      >
        <DialogTitle class="sr-only">Find or do anything</DialogTitle>
        <div
          class="flex max-h-full w-full max-w-160 flex-col overflow-hidden rounded-2xl bg-modal shadow-modal"
          data-palette
        >
          <div class="flex h-14 shrink-0 items-center gap-3 border-b border-divider-strong px-5">
            <Search class="size-4.5 shrink-0 text-icon" aria-hidden="true" />
            <input
              ref="field"
              v-model="query"
              type="text"
              role="combobox"
              aria-expanded="true"
              aria-controls="commands"
              aria-autocomplete="list"
              :aria-activedescendant="now ? idOf(now) : undefined"
              aria-label="Find a work item, a chat, a page or an action"
              aria-describedby="commands-help"
              placeholder="Find a work item, chat, page or action"
              autocomplete="off"
              spellcheck="false"
              class="min-w-0 flex-auto bg-transparent text-16 outline-none placeholder:text-tertiary"
              @keydown="key"
            />
          </div>
          <p id="commands-help" class="sr-only">{{ help }}</p>
          <p
            v-if="problem"
            role="alert"
            class="shrink-0 border-b border-divider-strong px-5 py-2.5 text-13 font-medium text-attn"
          >
            {{ problem }}
          </p>
          <p v-if="!all.length" role="status" class="px-5 py-8 text-13 text-tertiary" data-none>{{ none }}</p>
          <div
            id="commands"
            ref="list"
            role="listbox"
            aria-label="Results"
            :class="['max-h-96 min-h-0 flex-auto overflow-y-auto', all.length && 'p-2']"
          >
            <div v-for="g in groups" :key="g.name" role="group" :aria-label="g.name" class="pb-2 last:pb-0">
              <p aria-hidden="true" class="flex h-7 items-center px-3 text-12 text-tertiary">{{ g.name }}</p>
              <div
                v-for="c in g.commands"
                :id="idOf(c)"
                :key="c.key"
                role="option"
                :aria-selected="c === now"
                :class="[
                  'relative flex h-10 cursor-pointer items-center gap-3 rounded-lg px-3 text-13 press:bg-press',
                  c === now && 'bg-chip-off',
                ]"
                :data-command="c.key"
                @pointermove="picked = c.key"
                @click="run(c, $event.ctrlKey)"
              >
                <span
                  v-if="c === now"
                  class="absolute left-0 h-5 w-1 rounded-full bg-indicator"
                  aria-hidden="true"
                  data-picked
                ></span>
                <template v-if="c.item">
                  <KindMark :kind="c.item.kind" :name="c.item.typeName" />
                  <span class="shrink-0 text-secondary tabular-nums">{{ c.item.id }}</span>
                  <span class="min-w-0 flex-auto truncate font-medium">{{ c.name }}</span>
                  <span class="w-20 shrink-0"><StagePill short :stage="c.item.stage" :state="c.item.state" /></span>
                </template>
                <template v-else-if="c.chat">
                  <StateIcon :state="shownState(c.chat)" />
                  <span class="max-w-80 shrink-0 truncate font-medium">{{ c.name }}</span>
                  <span class="min-w-0 flex-auto truncate text-secondary">{{ c.beside }}</span>
                  <span class="shrink-0 text-secondary tabular-nums">{{ waited(c.chat) }}</span>
                  <ExternalLink
                    v-if="c.chat.inApp && store.state?.desktop"
                    class="size-3.5 shrink-0 text-icon"
                    aria-hidden="true"
                  />
                </template>
                <template v-else>
                  <component :is="c.icon" class="size-4 shrink-0 text-icon" aria-hidden="true" />
                  <span class="min-w-0 flex-auto truncate font-medium">{{ c.name }}</span>
                  <span v-if="c.keys" class="flex shrink-0 gap-1"
                    ><kbd v-for="k in c.keys" :key="k" :class="KEY">{{ k }}</kbd></span
                  >
                </template>
              </div>
            </div>
          </div>
          <div
            class="flex h-10 shrink-0 items-center gap-4 border-t border-divider-strong px-5 text-12 text-tertiary"
            aria-hidden="true"
          >
            <span v-if="all.length > 1" class="flex items-center gap-1.5"
              ><kbd :class="KEY">↑</kbd><kbd :class="KEY">↓</kbd>Move</span
            >
            <span v-if="now" class="flex items-center gap-1.5" data-does
              ><kbd :class="KEY"><CornerDownLeft class="size-3" /></kbd
              >{{ now.does ?? (pages.includes(now) || now.key.startsWith('set') ? 'Open' : 'Do it') }}</span
            >
            <span v-if="now?.inDevOps" class="flex items-center gap-1.5"
              ><kbd :class="KEY">Ctrl</kbd><kbd :class="KEY"><CornerDownLeft class="size-3" /></kbd>Open in DevOps</span
            >
            <span class="ml-auto flex items-center gap-1.5"><kbd :class="KEY">Esc</kbd>Close</span>
          </div>
        </div>
      </DialogContent>
    </DialogPortal>
  </DialogRoot>
</template>
