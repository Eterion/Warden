// News from the server, as its page reads it: at once, and again each time a check starts or ends (the app's state says
// when), never while the window is hidden or minimized. Reading it tells the server that it was seen, so the sidebar's
// count goes; what was new at that moment stays marked while the page is open.

import { onScopeDispose, ref, shallowRef, watch, type Ref } from 'vue';
import { ApiError, api, type News } from './api';
import { act, store } from './store';

export interface NewsFeed {
  /** News as last read; null while it is read for the first time. */
  data: Ref<News | null>;
  /** Why it could not be read, while it could not. */
  error: Ref<string | null>;
  /** When News was opened the time before this one: what was added since is new. Null the first time ever: all is. */
  since: Ref<number | null>;
}

export function useNews(): NewsFeed {
  const data = shallowRef<News | null>(null);
  const error = ref<string | null>(null);
  const since = ref<number | null>(null);
  let latest = 0;
  let gone = false;
  onScopeDispose(() => (gone = true));

  async function read(): Promise<void> {
    const mine = ++latest;
    let news: News;
    try {
      news = await api.news();
    } catch (e) {
      if (gone || mine !== latest) return;
      error.value = e instanceof ApiError ? e.message : 'Warden could not be reached.';
      return;
    }
    if (gone || mine !== latest) return;
    const opened = !data.value;
    if (opened) since.value = news.seenAt;
    data.value = news;
    error.value = null;
    if (opened || store.state?.news.unseen) await act(api.newsSeen);
  }

  watch(
    // Each a source of its own: another part of the state changing reads nothing again.
    [
      () => store.away,
      () => store.connected,
      () => store.state?.news.checking,
      () => store.state?.news.checkedAt,
      () => store.state?.news.pickedAt,
    ],
    ([away]) => {
      if (!away) void read();
    },
    { immediate: true },
  );
  return { data, error, since };
}
