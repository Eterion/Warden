// The work items from the server, as the DevOps page reads them: at once, then every two minutes, never while the window
// is hidden or minimized (the server answers from its last reading while that is fresh). They are read again when the
// connection changes, and at once when the user asks.

import { useIntervalFn } from '@vueuse/core';
import { onScopeDispose, ref, shallowRef, watch, type Ref } from 'vue';
import { ApiError, api, type DevOps } from './api';
import { store } from './store';

const EVERY_MS = 2 * 60_000;

/** How many connections were made in Settings: another token for the same project can be another person's. */
const connections = ref(0);
/** Settings connected Warden to DevOps: an open page forgets the items it shows and reads again. */
export const connectionMade = (): void => void connections.value++;

export interface DevOpsFeed {
  /** The items as last read; null until there are any, and while DevOps is not connected. */
  data: Ref<DevOps | null>;
  /** Why Warden itself could not answer, while it could not. */
  error: Ref<string | null>;
  reading: Ref<boolean>;
  /** Reads DevOps now. */
  readNow: () => Promise<void>;
}

export function useDevOps(): DevOpsFeed {
  const data = shallowRef<DevOps | null>(null);
  const error = ref<string | null>(null);
  const reading = ref(false);
  let latest = 0;
  onScopeDispose(() => latest++);

  async function read(from: () => Promise<DevOps>): Promise<void> {
    const mine = ++latest;
    reading.value = true;
    try {
      const view = await from();
      if (mine !== latest) return;
      data.value = view;
      error.value = null;
    } catch (e) {
      if (mine !== latest) return;
      error.value = e instanceof ApiError ? e.message : 'Warden could not be reached.';
    }
    reading.value = false;
  }

  const every = useIntervalFn(() => void read(api.devops), EVERY_MS, { immediate: false });
  watch(
    [
      () => store.away,
      () => store.connected,
      () => store.state?.devops?.organization,
      () => store.state?.devops?.project,
      connections,
    ],
    ([away, , organization, project, count], [, , before, projectBefore, countBefore]) => {
      every.pause();
      if (organization !== before || project !== projectBefore || count !== countBefore) data.value = null;
      if (away || !organization) return;
      every.resume();
      void read(api.devops);
    },
    { immediate: true },
  );
  return { data, error, reading, readNow: () => read(api.readDevOps) };
}
