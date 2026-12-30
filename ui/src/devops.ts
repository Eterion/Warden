// The work items from the server, as the DevOps page, the Overview's Now list and the command palette read them: at once,
// then every two minutes, never while the window is hidden or minimized (the server answers from its last reading while
// that is fresh). They are read again when the connection changes, and at once when the user asks. DevOps takes long to
// find old items the user handed on, so the DevOps page asks for them apart, once the others are here.

import { useIntervalFn } from '@vueuse/core';
import { onScopeDispose, ref, shallowRef, watch, type Ref } from 'vue';
import { ApiError, api, type DevOps, type DevOpsItem } from './api';
import { store } from './store';

const EVERY_MS = 2 * 60_000;

/** How many connections were made in Settings: another token for the same project can be another person's. */
const connections = ref(0);
/** Settings connected Warden to DevOps: an open page forgets the items it shows and reads again. */
export const connectionMade = (): void => void connections.value++;

/** What was read last and for which connection: the page opened next starts with it instead of with nothing. */
let last: { of: string; view: DevOps } | null = null;

export interface DevOpsFeed {
  /** The items as last read; null until there are any, and while DevOps is not connected. */
  data: Ref<DevOps | null>;
  /** Why Warden itself could not answer, while it could not. */
  error: Ref<string | null>;
  reading: Ref<boolean>;
  /** Reads DevOps now. */
  readNow: () => Promise<void>;
}

/** `wanted`: read only while it says so. `older`: ask for the old items the user handed on too. */
export function useDevOps({ wanted = (): boolean => true, older = true } = {}): DevOpsFeed {
  const data = shallowRef<DevOps | null>(null);
  const error = ref<string | null>(null);
  const reading = ref(false);
  let latest = 0;
  /** Goes up when the items shown are dropped, so an answer for the ones before is too. */
  let shown = 0;
  let finding = false;
  onScopeDispose(() => {
    latest++;
    shown++;
  });

  const connection = (): string =>
    JSON.stringify([store.state?.devops?.organization, store.state?.devops?.project, connections.value]);
  function show(view: DevOps): void {
    data.value = view;
    last = { of: connection(), view };
  }

  async function read(from: () => Promise<DevOps>): Promise<void> {
    const mine = ++latest;
    reading.value = true;
    try {
      const view = await from();
      if (mine !== latest) return;
      show(view);
      error.value = null;
      if (older && view.readAt && view.older === 'wanted') void findOlder();
    } catch (e) {
      if (mine !== latest) return;
      error.value = e instanceof ApiError ? e.message : 'Warden could not be reached.';
    }
    reading.value = false;
  }

  /** Asks for the older items. When that fails, the next reading says whether to ask again. */
  async function findOlder(): Promise<void> {
    if (finding || store.away) return;
    finding = true;
    const mine = shown;
    try {
      const view = await api.olderDevOps();
      finding = false;
      if (mine !== shown) return;
      // Found: the next reading has them, and only a page the user can see reads.
      if (view.older !== 'ready') show(view);
      else if (!store.away) await read(api.devops);
    } catch {
      // The items on the page are still right.
    }
    finding = false;
  }

  const every = useIntervalFn(() => void read(api.devops), EVERY_MS, { immediate: false });
  watch(
    [
      () => store.away,
      () => store.connected,
      () => store.state?.devops?.organization,
      () => store.state?.devops?.project,
      connections,
      wanted,
    ],
    ([away, , organization, project, count, asked], [, , before, projectBefore, countBefore]) => {
      every.pause();
      if (organization !== before || project !== projectBefore || count !== countBefore) {
        // What is still being asked for was for the connection before.
        latest++;
        shown++;
        reading.value = false;
        if (last?.of !== connection()) last = null;
        data.value = last?.view ?? null;
      }
      if (away || !organization || !asked) return;
      // Another part of the window may have read them since.
      if (last?.of === connection()) data.value = last.view;
      every.resume();
      void read(api.devops);
    },
    { immediate: true },
  );
  return { data, error, reading, readNow: () => read(api.readDevOps) };
}

export interface ItemFeed {
  /** The open item as last read; null until it is. */
  view: Ref<DevOpsItem | null>;
  /** Why Warden itself could not answer. */
  error: Ref<string | null>;
}

/** The item open beside the list: read when it is opened, and again with every reading of the list. */
export function useOpenItem(id: Ref<number | null>, list: DevOpsFeed): ItemFeed {
  const view = shallowRef<DevOpsItem | null>(null);
  const error = ref<string | null>(null);
  let latest = 0;
  onScopeDispose(() => latest++);
  watch(
    [id, list.data],
    async ([open, data], [before]) => {
      const mine = ++latest;
      if (open !== before || !data) {
        view.value = null;
        error.value = null;
      }
      // Nothing is read while the window is away: back, the list is read again and the item with it.
      if (open === null || !data?.readAt || store.away) return;
      try {
        const read = await api.devOpsItem(open);
        if (mine !== latest) return;
        view.value = read;
        error.value = null;
      } catch (e) {
        if (mine === latest) error.value = e instanceof ApiError ? e.message : 'Warden could not be reached.';
      }
    },
    { immediate: true },
  );
  return { view, error };
}
