import { enableAutoUnmount, flushPromises, mount } from '@vue/test-utils';
import { afterEach, describe, expect, it, vi } from 'vitest';
import type { News, NewsItem } from '../api';
import { apply, store } from '../store';
import { NOW, state } from '../test/state';
import NewsPage from './NewsPage.vue';

const HOUR = 3_600_000;
const DAY = 24 * HOUR;

function item(i: Partial<NewsItem> & Pick<NewsItem, 'title'>): NewsItem {
  return {
    entry: 'claude/a',
    provider: 'claude',
    at: NOW - DAY,
    addedAt: NOW - 2 * HOUR,
    text: null,
    command: null,
    by: null,
    ...i,
  };
}

function news(n: Partial<News> = {}): News {
  return {
    checkedAt: NOW - 2 * HOUR,
    seenAt: NOW - DAY,
    problem: null,
    pickFailed: false,
    picks: [],
    also: [],
    tips: [],
    entries: [],
    versions: [],
    ...n,
  };
}

/** A server with this News; every other request answers the state, News no longer unseen. */
function server(answer: () => News) {
  const calls: { method: string; path: string; body: unknown }[] = [];
  vi.stubGlobal('fetch', async (path: string, init: RequestInit = {}) => {
    const method = init.method ?? 'GET';
    calls.push({ method, path, body: typeof init.body === 'string' ? JSON.parse(init.body) : undefined });
    return new Response(JSON.stringify(method === 'GET' ? answer() : store.state), { status: 200 });
  });
  return calls;
}

function start(desktop = true): void {
  store.now = NOW;
  const s = state([]);
  s.desktop = desktop ? { startWithWindows: true } : null;
  s.news = { unseen: 1, checking: false, checkedAt: NOW - 2 * HOUR, pickedAt: NOW - 2 * HOUR };
  apply(s);
}

afterEach(() => {
  store.state = null;
  store.away = false;
  vi.unstubAllGlobals();
});
// Registered last, so it runs first: a page left mounted would go on reading News.
enableAutoUnmount(afterEach);

const EVERYTHING = [
  { id: 'claude/a', provider: 'claude' as const, at: NOW - DAY, title: 'Entry A', summary: 'What A is.' },
  { id: 'codex/b', provider: 'codex' as const, at: NOW - DAY, title: 'Entry B', summary: null },
];

describe('NewsPage', () => {
  it('shows the picks with their date, what is new and a deadline, and says it was seen', async () => {
    start();
    const calls = server(() =>
      news({
        picks: [
          item({ title: 'Update it', text: 'Or it stops.', by: '2026-12-16' }),
          item({ title: 'An older one', provider: 'codex', entry: 'codex/b', addedAt: NOW - 3 * DAY }),
        ],
        entries: EVERYTHING,
      }),
    );
    const page = mount(NewsPage);
    await flushPromises();
    const rows = page.findAll('[aria-labelledby=picks-heading] li');
    expect(rows.map((r) => r.get('h3').text())).toEqual(['Update it', 'An older one']);
    expect(rows[0]!.text()).toContain('By 16 December');
    expect(rows[0]!.text()).toContain('New');
    expect(rows[0]!.text()).toContain('8 Nov');
    expect(rows[1]!.text()).not.toContain('New');
    expect(page.get('[data-news-check]').text()).toBe('Checked today at 08:00');
    expect(calls.map((c) => `${c.method} ${c.path}`)).toEqual(['GET /api/news', 'POST /api/news/seen']);
  });

  it('reads News again as a check ends, keeps what was new marked, and pauses out of sight', async () => {
    start();
    let answer = news({ picks: [item({ title: 'One' })] });
    const calls = server(() => answer);
    const page = mount(NewsPage);
    await flushPromises();
    // Seen by now, as the server says; a check then adds another.
    answer = news({ seenAt: NOW, picks: [item({ title: 'Two', addedAt: NOW + 1 }), item({ title: 'One' })] });
    store.away = true;
    store.state!.news = { unseen: 1, checking: false, checkedAt: NOW, pickedAt: NOW };
    await flushPromises();
    expect(calls.filter((c) => c.method === 'GET')).toHaveLength(1);
    store.away = false;
    await flushPromises();
    const rows = page.findAll('[aria-labelledby=picks-heading] li');
    expect(rows).toHaveLength(2);
    expect(rows.every((r) => r.text().includes('New'))).toBe(true);
    expect(calls.filter((c) => c.path === '/api/news/seen')).toHaveLength(2);
  });

  it('filters by provider, and shows every entry when asked', async () => {
    start();
    server(() =>
      news({
        picks: [item({ title: 'Claude pick' })],
        also: [item({ title: 'Codex too', provider: 'codex' })],
        entries: EVERYTHING,
      }),
    );
    const page = mount(NewsPage);
    await flushPromises();
    expect(page.get('#also-heading').text()).toBe('Also new');
    await page.get('[role=radio][value=codex]').trigger('click');
    expect(page.text()).not.toContain('Claude pick');
    expect(page.get('[data-news-none]').text()).toBe('Nothing about Codex right now.');
    await page.get('[data-news-everything]').trigger('click');
    expect(page.get('#also-heading').text()).toBe('Everything');
    expect(page.text()).toContain('Entry B');
    expect(page.text()).not.toContain('Entry A');
    await page.get('[data-news-everything]').trigger('click');
    expect(page.text()).toContain('Codex too');
    // Claude has a pick and nothing else.
    await page.get('[role=radio][value=claude]').trigger('click');
    expect(page.get('[data-news-no-more]').text()).toBe('Nothing else about Claude right now.');
  });

  it('marks everything new the first time it is opened', async () => {
    start();
    server(() => news({ seenAt: null, picks: [item({ title: 'One' })], also: [item({ title: 'Two' })] }));
    const page = mount(NewsPage);
    await flushPromises();
    const rows = page.findAll('[aria-labelledby=picks-heading] li, [aria-labelledby=also-heading] li');
    expect(rows.map((r) => r.text().includes('New'))).toEqual([true, true]);
  });

  it('is the plain changelog, and says why, while nothing could be picked', async () => {
    start();
    server(() => news({ problem: 'No Claude account besides main has room to pick now.', entries: EVERYTHING }));
    const page = mount(NewsPage);
    await flushPromises();
    expect(page.get('[data-news-none]').text()).toBe('No Claude account besides main has room to pick now.');
    expect(page.get('#also-heading').text()).toBe('Everything');
    expect(page.text()).toContain('What A is.');
    expect(page.find('[data-news-everything]').exists()).toBe(false);
  });

  it('shows every entry after a pick that failed, beside the picks from before', async () => {
    start();
    server(() =>
      news({
        problem: 'Today’s picks did not work out.',
        pickFailed: true,
        picks: [item({ title: 'From yesterday' })],
        entries: EVERYTHING,
      }),
    );
    const page = mount(NewsPage);
    await flushPromises();
    expect(page.text()).toContain('From yesterday');
    expect(page.get('[data-news-problem]').text()).toBe('Today’s picks did not work out.');
    expect(page.get('#also-heading').text()).toBe('Everything');
    await page.get('[data-news-everything]').trigger('click');
    expect(page.get('#also-heading').text()).toBe('Also new');
  });

  it('copies a tip that is the command itself', async () => {
    start();
    server(() => news({ tips: [item({ title: '/changelog', command: '/changelog' })] }));
    const page = mount(NewsPage);
    await flushPromises();
    expect(page.findAll('[aria-label="Copy /changelog"]')).toHaveLength(1);
  });

  it('checks when asked, once at a time, and opens an entry by its id in the desktop app only', async () => {
    start();
    const calls = server(() => news({ picks: [item({ title: 'One' })] }));
    const page = mount(NewsPage);
    await flushPromises();
    await page.get('[aria-label="Read more about: One"]').trigger('click');
    await page.get('[data-news-check]').trigger('click');
    await flushPromises();
    expect(calls.slice(2).map((c) => [c.method, c.path, c.body])).toEqual([
      ['POST', '/api/news/open', { entry: 'claude/a' }],
      ['POST', '/api/news/check', undefined],
    ]);
    store.state!.news.checking = true;
    await flushPromises();
    const button = page.get('[data-news-check]');
    expect(button.text()).toBe('Checking…');
    expect(button.attributes('aria-busy')).toBe('true');
    await button.trigger('click');
    expect(calls.filter((c) => c.path === '/api/news/check')).toHaveLength(1);
    page.unmount();

    start(false);
    const demo = mount(NewsPage);
    await flushPromises();
    expect(demo.find('[aria-label="Read more about: One"]').exists()).toBe(false);
  });

  it('gives the command that updates a CLI only when it is behind', async () => {
    start();
    server(() =>
      news({
        versions: [
          { provider: 'claude', installed: '2.1.9', lastRun: false, newest: '2.1.10' },
          { provider: 'codex', installed: '0.180.0', lastRun: true, newest: '0.180.0' },
        ],
      }),
    );
    const unknown = { provider: 'claude' as const, installed: null, lastRun: false, newest: '2.1.10' };
    const page = mount(NewsPage);
    await flushPromises();
    const [claude, codex] = ['claude', 'codex'].map((p) => page.get(`[data-version=${p}]`));
    expect(claude!.text()).toMatch(/2\.1\.9.*2\.1\.10/);
    expect(claude!.find('[aria-label="Copy claude update"]').exists()).toBe(true);
    expect(codex!.text()).toContain('0.180.0 at its last run, up to date');
    expect(codex!.find('button').exists()).toBe(false);
    page.unmount();

    // Not known: nothing says it is behind.
    server(() => news({ versions: [unknown] }));
    const other = mount(NewsPage);
    await flushPromises();
    expect(other.get('[data-version=claude]').text()).toContain('Version not known, the newest is 2.1.10');
    expect(other.get('[data-version=claude]').find('button').exists()).toBe(false);
  });

  it('copies a command and says so', async () => {
    start();
    server(() => news({ picks: [item({ title: 'One', command: 'claude update' })] }));
    const writeText = vi.fn().mockResolvedValueOnce(undefined).mockRejectedValueOnce(new Error('refused'));
    vi.stubGlobal('navigator', { ...navigator, clipboard: { writeText } });
    const page = mount(NewsPage);
    await flushPromises();
    const chip = page.get('[aria-label="Copy claude update"]');
    const said = () => page.get('li [role=status]').text();
    expect(said()).toBe('');
    await chip.trigger('click');
    await flushPromises();
    expect(writeText).toHaveBeenCalledWith('claude update');
    expect(said()).toBe('Copied');
    expect(page.get('li [role=status]').classes()).toContain('sr-only');
    await chip.trigger('click');
    await flushPromises();
    expect(said()).toBe('Could not be copied');
    // To be seen too, not only heard.
    expect(page.get('li [role=status]').classes()).not.toContain('sr-only');
  });
});
