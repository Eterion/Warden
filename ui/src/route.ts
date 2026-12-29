// Which page shows and which modal is open, kept in the address: # or #/overview for the Overview (what Warden opens
// on), #/memory (today's; #/memory/2026-11-20 a past day's), #/devops (its list of what is under way; #/devops/release
// and so on another; #/devops/57595 or #/devops/release/57595 with an item open beside it), #/news; #/settings/app, #/settings/appearance, #/settings/accounts, #/settings/accounts/add,
// #/settings/devops, or #/add-account for Add account on its own, from the sidebar. So each
// state has its own link and the back button goes back to it. A modal opens over the page it was opened on, which stays
// underneath.

import { useEventListener } from '@vueuse/core';
import { computed, ref, shallowRef, watch } from 'vue';

export const SECTIONS = ['app', 'appearance', 'accounts', 'devops'] as const;
export type Section = (typeof SECTIONS)[number];
export type Page = 'overview' | 'devops' | 'memory' | 'news';
/** The DevOps page's lists. */
export const WORK_TABS = ['active', 'not-started', 'release', 'quiet', 'chats'] as const;
export type WorkTab = (typeof WORK_TABS)[number];

const hash = ref(typeof location === 'undefined' ? '' : location.hash);
if (typeof window !== 'undefined') useEventListener(window, 'hashchange', () => (hash.value = location.hash));

const parts = computed(() => hash.value.replace(/^#\/?/, '').split('/'));

/** A yyyy-MM-dd that names a real day (not 2026-02-30). */
function realDay(s: string): boolean {
  if (!/^\d{4}-\d{2}-\d{2}$/.test(s)) return false;
  const [y, m, d] = s.split('-').map(Number) as [number, number, number];
  const date = new Date(Date.UTC(y, m - 1, d));
  return date.getUTCFullYear() === y && date.getUTCMonth() === m - 1 && date.getUTCDate() === d;
}

interface PageAt {
  page: Page;
  /** The Memory page's day (yyyy-MM-dd); null: today. */
  day: string | null;
  /** The DevOps page's list, and the item open beside it. */
  tab: WorkTab;
  item: number | null;
  /** Its address, to go back to from a modal. */
  hash: string;
}

/** The addresses that open a modal over the page. */
const MODALS = ['settings', 'add-account'];
/** The page under a modal: the one shown when it opened. */
const lastPage = shallowRef<PageAt>({ page: 'overview', day: null, tab: 'active', item: null, hash: '' });
const pageNow = computed<PageAt>(() => {
  const [first, second = '', third = ''] = parts.value;
  if (MODALS.includes(first ?? '')) return lastPage.value;
  const at: PageAt = { page: 'overview', day: null, tab: 'active', item: null, hash: hash.value };
  if (first === 'memory') return { ...at, page: 'memory', day: realDay(second) ? second : null };
  if (first === 'devops') {
    const tab = WORK_TABS.find((t) => t === second);
    const item = tab ? third : second;
    return { ...at, page: 'devops', tab: tab ?? 'active', item: /^[1-9]\d{0,8}$/.test(item) ? Number(item) : null };
  }
  if (first === 'news') return { ...at, page: 'news' };
  return at;
});
// At once, so a modal opened right after a page change keeps that page under it.
watch(pageNow, (p) => (lastPage.value = p), { immediate: true, flush: 'sync' });

export const route = {
  settingsOpen: computed(() => parts.value[0] === 'settings'),
  section: computed<Section>(() => {
    const s = parts.value[1] as Section | undefined;
    // Settings with no section and old /settings/general links both open App.
    return s && SECTIONS.includes(s) ? s : 'app';
  }),
  /** Add account, over Settings or on its own. */
  addOpen: computed(
    () =>
      parts.value[0] === 'add-account' ||
      (parts.value[0] === 'settings' && parts.value[1] === 'accounts' && parts.value[2] === 'add'),
  ),
  /** Add account on its own, without Settings underneath. */
  addAlone: computed(() => parts.value[0] === 'add-account'),
  page: computed(() => pageNow.value.page),
  /** The day the Memory page shows (yyyy-MM-dd); null: today. */
  day: computed(() => pageNow.value.day),
  /** The list the DevOps page shows. */
  tab: computed(() => pageNow.value.tab),
  /** The item open beside it. */
  item: computed(() => pageNow.value.item),
};

/** A list of the DevOps page, alone or with an item open beside it. */
export const workPath = (tab: WorkTab, item?: number): string =>
  ['devops', tab === 'active' ? null : tab, item].filter(Boolean).join('/');

export function go(path: string): void {
  location.hash = path ? `#/${path}` : '';
  hash.value = location.hash;
}

/** Opens Add account on its own (the sidebar's Add account). */
export function openAddAccount(): void {
  go('add-account');
}

/** Opens Settings in a section. */
export function openSettings(section: Section = 'app'): void {
  go(`settings/${section}`);
}

/** Back to the page underneath, in place, with no step for the back button; the Overview's address stays clean. */
export function closeModal(): void {
  hash.value = lastPage.value.hash;
  history.replaceState(null, '', location.pathname + location.search + hash.value);
}
