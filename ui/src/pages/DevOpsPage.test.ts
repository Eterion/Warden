import { enableAutoUnmount, flushPromises, mount } from '@vue/test-utils';
import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest';
import type { DevOps, DevOpsSummary, State } from '../api';
import { connectionMade } from '../devops';
import { go } from '../route';
import { apply, store } from '../store';
import { NOW, state } from '../test/state';
import { workItem } from '../test/work';
import DevOpsPage from './DevOpsPage.vue';

const DAY = 24 * 60 * 60_000;
const REFUSED = { kind: 'token' as const, message: 'DevOps does not take the token.' };

const items = [
  workItem({ id: 10, title: 'The bill is wrong' }),
  workItem({ id: 11, title: 'Opening hours', stage: 'test', state: 'Ready for test', mine: false }),
  workItem({ id: 12, title: 'Favourite table', kind: 'story', stage: 'notStarted', state: 'New' }),
  workItem({ id: 13, title: 'The tip', stage: 'release', state: 'Tested' }),
  workItem({ id: 14, title: 'Old menu', changedAt: NOW - 40 * DAY }),
];
const view = (over: Partial<DevOps> = {}): DevOps => ({ readAt: NOW, problem: null, items, older: 'ready', ...over });

/** A server with these items; any other request answers the state. */
function server(answer: () => DevOps | { status: number; error: string }) {
  const calls: { method: string; path: string; body: unknown }[] = [];
  vi.stubGlobal('fetch', async (path: string, init: RequestInit = {}) => {
    calls.push({
      method: init.method ?? 'GET',
      path,
      body: typeof init.body === 'string' ? JSON.parse(init.body) : undefined,
    });
    const a = path.endsWith('/open') ? store.state! : answer();
    return new Response(JSON.stringify(a), { status: 'error' in a ? (a as { status: number }).status : 200 });
  });
  return calls;
}

function start(devops: Partial<DevOpsSummary> | null = {}, over: Partial<State> = {}): void {
  store.now = NOW;
  apply({
    ...state([]),
    desktop: { startWithWindows: true },
    devops: devops && { organization: 'example', project: 'Example', problem: null, ...devops },
    ...over,
  });
}

const page = async () => {
  const p = mount(DevOpsPage, { attachTo: document.body });
  await flushPromises();
  return p;
};
const shown = (p: Awaited<ReturnType<typeof page>>) => p.findAll('[data-item]').map((r) => r.attributes('data-item'));

beforeEach(() => localStorage.clear());
afterEach(() => {
  store.state = null;
  store.away = false;
  vi.useRealTimers();
  vi.unstubAllGlobals();
  go('');
});
// Registered last, so it runs first: a page left mounted would go on reading.
enableAutoUnmount(afterEach);

describe('DevOpsPage', () => {
  it('lists what is under way by stage, each with its state, who has it and for how long', async () => {
    server(() => view());
    start();
    const p = await page();
    expect(p.findAll('[data-group]').map((g) => g.attributes('data-group'))).toEqual(['build', 'test']);
    expect(shown(p)).toEqual(['10', '11']);
    const handed = p.get('[data-item="11"]').text();
    for (const text of ['Opening hours', 'Ready for test', 'Tess Lund', '1 min']) expect(handed).toContain(text);
    expect(p.get('[data-item="10"]').text()).toContain('You');
    expect(
      p
        .get('nav[aria-label=Lists]')
        .findAll('a')
        .map((a) => a.text()),
    ).toEqual(['Active2', 'Not started1', 'Waiting for release1', 'Gone quiet1']);
  });

  it('shows another list at its own address, without groups', async () => {
    server(() => view());
    start();
    go('devops/release');
    const p = await page();
    expect(p.get('nav[aria-label=Lists] [aria-current=page]').text()).toContain('Waiting for release');
    expect(shown(p)).toEqual(['13']);
    expect(p.find('[role=radiogroup]').exists()).toBe(false);
    go('devops/quiet');
    await flushPromises();
    expect(shown(p)).toEqual(['14']);
  });

  it('groups by kind or who, remembered, and folds a group', async () => {
    server(() => view());
    start();
    const p = await page();
    await p.findAll('[role=radio]')[2]!.trigger('click');
    expect(p.findAll('[data-group]').map((g) => g.attributes('data-group'))).toEqual(['you', 'who:Tess Lund']);
    await p.get('[data-group=you] [data-band]').trigger('click');
    expect(shown(p)).toEqual(['11']);
    p.unmount();
    expect((await page()).find('[data-group=you]').exists()).toBe(true);
  });

  it('searches with Ctrl+F, in folded groups too, and closes with Escape', async () => {
    server(() => view());
    start();
    const p = await page();
    await p.get('[data-group=test] [data-band]').trigger('click');
    expect(shown(p)).toEqual(['10']);
    window.dispatchEvent(new KeyboardEvent('keydown', { key: 'f' }));
    await flushPromises();
    expect(p.find('input[type=search]').exists()).toBe(false);
    window.dispatchEvent(new KeyboardEvent('keydown', { key: 'f', ctrlKey: true }));
    await flushPromises();
    const field = p.get<HTMLInputElement>('input[type=search]');
    expect(document.activeElement).toBe(field.element);
    await field.setValue('tess');
    expect(shown(p)).toEqual(['11']);
    await field.setValue('invoice');
    expect(p.get('[data-devops-none]').text()).toBe('Nothing here matches “invoice”.');
    window.dispatchEvent(new KeyboardEvent('keydown', { key: 'Escape' }));
    await flushPromises();
    // Folded again, as before the search.
    expect(shown(p)).toEqual(['10']);
    expect(document.activeElement).toBe(p.get('[data-find]').element);
  });

  it('opens an item in the browser from the desktop app only', async () => {
    const calls = server(() => view());
    start();
    const p = await page();
    await p.get('[data-item="11"]').trigger('click');
    await flushPromises();
    expect(calls.at(-1)).toEqual({ method: 'POST', path: '/api/devops/open', body: { item: 11 } });
    start({}, { desktop: null });
    await flushPromises();
    const before = calls.length;
    await p.get('[data-item="11"]').trigger('click');
    await flushPromises();
    expect(calls).toHaveLength(before);
  });

  it('reads every two minutes while the window shows, at once when asked or back, and never while away', async () => {
    vi.useFakeTimers();
    const calls = server(() => view());
    start();
    const p = mount(DevOpsPage);
    await vi.advanceTimersByTimeAsync(0);
    expect(calls.map((c) => c.path)).toEqual(['/api/devops']);
    await vi.advanceTimersByTimeAsync(2 * 60_000);
    expect(calls).toHaveLength(2);
    await p.get('[data-devops-read]').trigger('click');
    await vi.advanceTimersByTimeAsync(0);
    expect(calls.at(-1)).toMatchObject({ method: 'POST', path: '/api/devops/read' });
    store.away = true;
    await vi.advanceTimersByTimeAsync(10 * 60_000);
    expect(calls).toHaveLength(3);
    store.away = false;
    await vi.advanceTimersByTimeAsync(0);
    expect(calls).toHaveLength(4);
    p.unmount();
    await vi.advanceTimersByTimeAsync(10 * 60_000);
    expect(calls).toHaveLength(4);
  });

  it('says a refused token in amber with its fix, the last items still there', async () => {
    server(() => view({ problem: REFUSED, readAt: NOW - 2 * DAY }));
    start({ problem: REFUSED });
    const p = await page();
    const problem = p.get('[role=alert][data-devops-problem]');
    expect(problem.text()).toContain('DevOps does not take the token.');
    expect(problem.get('span').classes()).toContain('text-attn');
    expect(shown(p)).toEqual(['10', '11']);
    expect(p.get('[data-devops-read]').text()).toMatch(/^Read on /);
    await problem.get('button').trigger('click');
    expect(location.hash).toBe('#/settings/devops');
  });

  it('reads again at once when another token is given for the same project', async () => {
    let answer = view({ problem: REFUSED, items: [items[0]!] });
    server(() => answer);
    start({ problem: REFUSED });
    const p = await page();
    answer = view();
    start();
    connectionMade();
    await p.vm.$nextTick();
    expect(shown(p)).toEqual([]);
    await flushPromises();
    expect(p.find('[data-devops-problem]').exists()).toBe(false);
    expect(shown(p)).toEqual(['10', '11']);
  });

  it('shows the items at once and the older ones when they are found', async () => {
    let found: (r: Response) => void = () => {};
    let now = view({ older: 'wanted' });
    const paths: string[] = [];
    vi.stubGlobal('fetch', (path: string) => {
      paths.push(path);
      if (path === '/api/devops/older') return new Promise<Response>((r) => (found = r));
      return Promise.resolve(new Response(JSON.stringify(now)));
    });
    start();
    const p = await page();
    expect(shown(p)).toEqual(['10', '11']);
    expect(p.get('[data-devops-older]').text()).toBe('Still looking for older items you handed on…');
    // Read meanwhile: not asked for twice.
    await p.get('[data-devops-read]').trigger('click');
    await flushPromises();
    expect(paths.filter((x) => x === '/api/devops/older')).toHaveLength(1);
    const old = workItem({ id: 15, title: 'The clock', stage: 'test', mine: false });
    now = view({ items: [...items, old] });
    found(new Response(JSON.stringify(view())));
    await flushPromises();
    expect(shown(p)).toContain('15');
    expect(p.find('[data-devops-older]').exists()).toBe(false);
  });

  it('does not call a list empty while older items can still turn up in it, and reads no more once hidden', async () => {
    let found: (r: Response) => void = () => {};
    const paths: string[] = [];
    vi.stubGlobal('fetch', (path: string) => {
      paths.push(path);
      if (path === '/api/devops/older') return new Promise<Response>((r) => (found = r));
      return Promise.resolve(new Response(JSON.stringify(view({ items: [], older: 'wanted' }))));
    });
    start();
    const p = await page();
    expect(p.get('[data-devops-none]').text()).toBe('Nothing here so far.');
    store.away = true;
    await flushPromises();
    const before = paths.length;
    found(new Response(JSON.stringify(view({ items: [] }))));
    await flushPromises();
    expect(paths).toHaveLength(before);
  });

  it('says when the older items were not found, and drops an answer for another connection', async () => {
    let found: (r: Response) => void = () => {};
    let older: DevOps['older'] = 'wanted';
    vi.stubGlobal('fetch', (path: string) =>
      path === '/api/devops/older'
        ? new Promise<Response>((r) => (found = r))
        : Promise.resolve(new Response(JSON.stringify(view({ older })))),
    );
    start();
    const p = await page();
    older = 'failed';
    connectionMade();
    await flushPromises();
    found(new Response(JSON.stringify(view({ items: [], older: 'failed' }))));
    await flushPromises();
    expect(shown(p)).toEqual(['10', '11']);
    expect(p.get('[data-devops-older]').text()).toContain('tries again in an hour');
  });

  it('says in grey what needs nothing from the user', async () => {
    let answer: () => DevOps | { status: number; error: string } = () =>
      view({ problem: { kind: 'waiting', message: 'Warden could not read DevOps just now.' } });
    server(() => answer());
    start();
    const p = await page();
    const line = p.get('[data-devops-problem]');
    expect(line.text()).toBe('Warden could not read DevOps just now.');
    expect(line.attributes('role')).toBe('status');
    answer = () => ({ status: 500, error: 'Something failed.' });
    await p.get('[data-devops-read]').trigger('click');
    await flushPromises();
    expect(p.get('[data-devops-problem]').text()).toBe('Something failed.');
    expect(shown(p)).toEqual(['10', '11']);
  });

  it('forgets the items of the connection before', async () => {
    let answer = view();
    server(() => answer);
    start();
    const p = await page();
    answer = view({ items: [items[1]!] });
    start({ project: 'Other' });
    await p.vm.$nextTick();
    expect(shown(p)).toEqual([]);
    await flushPromises();
    expect(shown(p)).toEqual(['11']);
  });

  it('asks to connect first when it is not, reading nothing', async () => {
    const calls = server(() => view());
    start(null);
    const p = await page();
    expect(p.text()).toContain('Connect Warden to Azure DevOps to see your work items here.');
    expect(calls).toHaveLength(0);
    await p.get('main button, section button').trigger('click');
    expect(location.hash).toBe('#/settings/devops');
  });

  it('says when a list is empty', async () => {
    server(() => view({ items: [] }));
    start();
    const p = await page();
    expect(p.get('[data-devops-none]').text()).toBe('Nothing under way right now.');
  });
});
