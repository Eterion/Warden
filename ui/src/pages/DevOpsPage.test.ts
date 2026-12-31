import { enableAutoUnmount, flushPromises, mount } from '@vue/test-utils';
import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest';
import type { DevOps, DevOpsItem, DevOpsSummary, OpenedItem, State } from '../api';
import { connectionMade } from '../devops';
import { go } from '../route';
import { apply, store } from '../store';
import { account, NOW, state } from '../test/state';
import { chat, event, openedItem, pull, step, time, workItem } from '../test/work';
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
const view = (over: Partial<DevOps> = {}): DevOps => ({
  readAt: NOW,
  problem: null,
  items,
  parents: [],
  tasks: [],
  older: 'ready',
  ...over,
});

const WAITS = { kind: 'waiting' as const, message: 'DevOps took too long to answer.' };

/** An item opened: a plan and a fix that are done, a test under way. */
const opened = (id: number, over: Partial<OpenedItem> = {}): DevOpsItem => ({
  readAt: NOW,
  problem: null,
  item: openedItem({
    id,
    title: items.find((i) => i.id === id && id === 11)?.title ?? `Item ${id}`,
    stage: 'test',
    state: 'Ready for test',
    assignee: 'Tess Lund',
    mine: false,
    steps: [
      step({ id: 20, name: 'Analysis', stage: 'plan', progress: 'done' }),
      step({ id: 21, name: 'Fix', progress: 'done' }),
      step({ id: 22, name: 'Test', stage: 'test', mine: false }),
    ],
    pullRequests: [
      pull({ id: 702, state: 'draft', title: 'Split the bill (Production)', target: 'Production' }),
      pull({ id: 701, title: 'Split the bill (Staging)', target: 'Staging' }),
      pull({ id: 700, state: 'merged' }),
    ],
    activity: [event({ state: 'Ready for test', handedTo: { name: 'Tess Lund', mine: false } })],
    ...over,
  }),
  countedSince: NOW - 24 * 60 * 60_000,
});

/** A server with these items, each opened as `open` says; any other request answers the state. */
function server(answer: () => DevOps | { status: number; error: string }, open: Partial<OpenedItem> = {}) {
  const calls: { method: string; path: string; body: unknown }[] = [];
  vi.stubGlobal('fetch', async (path: string, init: RequestInit = {}) => {
    calls.push({
      method: init.method ?? 'GET',
      path,
      body: typeof init.body === 'string' ? JSON.parse(init.body) : undefined,
    });
    const id = /items\/(\d+)$/.exec(path)?.[1];
    const a = id ? opened(Number(id), open) : path.endsWith('/open') ? store.state! : answer();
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
/** Shows what is under way by stage, kind or who, in place of the tree. */
const by = (p: Awaited<ReturnType<typeof page>>, view: 'Tree' | 'Stage' | 'Kind' | 'Who') =>
  p
    .findAll('[role=radio]')
    .find((r) => r.text() === view)!
    .trigger('click');
const shown = (p: Awaited<ReturnType<typeof page>>) => p.findAll('[data-item]').map((r) => r.attributes('data-item'));

beforeEach(() => {
  localStorage.clear();
  // Another connection each time, so no test starts with what the one before read.
  connectionMade();
});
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
    await by(p, 'Stage');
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
    ).toEqual(['Active2', 'Not started1', 'Waiting for release1', 'Gone quiet1', 'Chats0']);
  });

  it('shows what is under way as a tree, as deep as DevOps has it, tasks folded and the rest a link away', async () => {
    const release = workItem({ id: 90, kind: 'release', typeName: 'Release', title: 'January', mine: false });
    const deep = view({
      items: [
        workItem({ id: 10, title: 'The bill is wrong', parent: 20, tasks: 2 }),
        workItem({ id: 20, kind: 'feature', typeName: 'Feature', title: 'Deposits', parent: 90 }),
        workItem({ id: 12, title: 'Favourite table', parent: 20, stage: 'notStarted', state: 'New' }),
        workItem({ id: 15, title: 'On its own' }),
      ],
      parents: [release],
      tasks: [
        workItem({ id: 31, kind: 'task', typeName: 'Task', title: 'Card field', parent: 10 }),
        workItem({ id: 32, kind: 'task', typeName: 'Task', title: 'Try it', parent: 10 }),
      ],
    });
    const calls = server(() => deep);
    start();
    const p = await page();
    expect(shown(p)).toEqual(['90', '20', '10', '15']);
    expect(p.get('[data-item="90"] [data-under]').text()).toBe('2');
    expect(p.get('[data-alone]').text()).toContain('On their own');
    expect(p.get('[data-elsewhere="20"] a').attributes()).toMatchObject({
      href: '#/devops/not-started',
      'aria-label': '1 not started, under Deposits',
    });
    // The tasks unfold, and so does the whole branch fold.
    const fold = (of: string) => p.get(`[aria-label="What is under ${of}"]`);
    expect(fold('The bill is wrong').attributes('aria-expanded')).toBe('false');
    await fold('The bill is wrong').trigger('click');
    expect(shown(p)).toEqual(['90', '20', '10', '31', '32', '15']);
    await fold('January').trigger('click');
    expect(shown(p)).toEqual(['90', '15']);
    // A task opened from elsewhere comes out of what is folded, and says what it is in; its item has its time.
    go('devops/32');
    await flushPromises();
    expect(calls.at(-1)).toMatchObject({ path: '/api/devops/items/32' });
    expect(shown(p)).toEqual(['90', '20', '10', '31', '32', '15']);
    expect(p.get('[data-item="32"]').attributes('aria-current')).toBe('true');
    expect(p.get('[data-parent]').attributes('href')).toBe('#/devops/10');
    expect(p.get('[data-parent]').text()).toBe('The bill is wrong');
    // What a list leaves out is only named there: a parent of nobody's here opens too.
    go('devops/90');
    await flushPromises();
    expect(p.find('[data-parent]').exists()).toBe(false);
    // A search finds an item by its task or what it is in, with the way to it.
    await p.get('[data-find]').trigger('click');
    await flushPromises();
    const typed = async (text: string) => {
      await p.get('input[type=search]').setValue(text);
      return shown(p);
    };
    expect(await typed('try it')).toEqual(['90', '20', '10', '31', '32']);
    expect(await typed('january')).toEqual(['90', '20', '10']);
    expect(p.find('[data-elsewhere]').exists()).toBe(false);
    expect(await typed('own')).toEqual(['15']);
    // By stage there are no branches and none of the parents. Escape closes the item, then the search.
    for (let n = 0; n < 2; n++) {
      window.dispatchEvent(new KeyboardEvent('keydown', { key: 'Escape' }));
      await flushPromises();
    }
    await by(p, 'Stage');
    expect(shown(p)).toEqual(['10', '20', '15']);
  });

  it('finds a task in a task, and an item in a task, with the way to each unfolded', async () => {
    const task = (id: number, title: string, parent: number) =>
      workItem({ id, kind: 'task', typeName: 'Task', title, parent });
    server(() =>
      view({
        items: [workItem({ id: 10, title: 'Split bills', tasks: 3 }), workItem({ id: 11, title: 'Tips', tasks: 1 })],
        tasks: [
          task(31, 'Card field', 10),
          task(32, 'Rounding', 31),
          task(33, 'Coins', 32),
          task(34, 'Percentages', 11),
        ],
      }),
    );
    start();
    const p = await page();
    expect(shown(p)).toEqual(['10', '11']);
    await p.get('[data-find]').trigger('click');
    await flushPromises();
    await p.get('input[type=search]').setValue('coins');
    expect(shown(p)).toEqual(['10', '31', '32', '33']);
  });

  it('shows the tree when an item opens that no group has, or that the search left out, until a view is picked', async () => {
    const parent = workItem({ id: 20, kind: 'feature', typeName: 'Feature', title: 'Deposits', mine: false });
    server(() =>
      view({
        items: [workItem({ id: 10, title: 'Split bills', parent: 20, tasks: 1 }), workItem({ id: 11, title: 'Tips' })],
        parents: [parent],
        tasks: [workItem({ id: 31, kind: 'task', typeName: 'Task', title: 'Card field', parent: 10 })],
      }),
    );
    start();
    const p = await page();
    await by(p, 'Stage');
    expect(shown(p)).toEqual(['10', '11']);
    for (const id of ['31', '20']) {
      go(`devops/${id}`);
      await flushPromises();
      expect(p.get(`[data-item="${id}"]`).attributes('aria-current')).toBe('true');
      window.dispatchEvent(new KeyboardEvent('keydown', { key: 'Escape' }));
      await flushPromises();
      expect(document.activeElement).toBe(p.get(`[data-item="${id}"]`).element);
    }
    // The choice is kept for the next time.
    expect(localStorage.getItem('warden.devops.view')).toBe('stage');
    await by(p, 'Stage');
    expect(shown(p)).toEqual(['10', '11']);
    await p.get('[data-find]').trigger('click');
    await flushPromises();
    await p.get('input[type=search]').setValue('tips');
    expect(shown(p)).toEqual(['11']);
    go('devops/10');
    await flushPromises();
    expect(p.get('[data-item="10"]').attributes('aria-current')).toBe('true');
    expect(shown(p)).toEqual(['10', '11']);
  });

  it('gives the focus to the nearest row when the closed item has none', async () => {
    const parent = workItem({ id: 20, kind: 'feature', typeName: 'Feature', title: 'Deposits', mine: false });
    server(() =>
      view({
        items: [workItem({ id: 10, title: 'Split bills', tasks: 1 }), workItem({ id: 11, title: 'Tips', parent: 20 })],
        parents: [parent],
        tasks: [workItem({ id: 31, kind: 'task', typeName: 'Task', title: 'Card field', parent: 10 })],
      }),
    );
    start({}, { sessions: [chat({ state: 'waiting', workItems: [11] })] });
    const p = await page();
    const closed = async () => {
      window.dispatchEvent(new KeyboardEvent('keydown', { key: 'Escape' }));
      await flushPromises();
      expect(p.find('[data-panel]').exists()).toBe(false);
      return document.activeElement;
    };
    // Its only item here needs the user and stands above the trees, so the parent has no row.
    go('devops/20');
    await flushPromises();
    expect(p.find('[data-item="20"]').exists()).toBe(false);
    expect(await closed()).toBe(p.get('[data-item="11"]').element);
    // A view picked while a task is open stays.
    go('devops/31');
    await flushPromises();
    await by(p, 'Stage');
    expect(await closed()).toBe(p.get('[data-item="10"]').element);
    expect(p.find('[data-group=build]').exists()).toBe(true);
    // Nothing of it is left in a search: its field.
    go('devops/10');
    await flushPromises();
    await p.get('[data-find]').trigger('click');
    await flushPromises();
    await p.get('input[type=search]').setValue('nothing like it');
    expect(await closed()).toBe(p.get('input[type=search]').element);
  });

  it('keeps an item that needs the user out of the task it is in', async () => {
    server(() =>
      view({
        items: [workItem({ id: 10, tasks: 2 }), workItem({ id: 11, parent: 31, tasks: 1 })],
        tasks: [
          workItem({ id: 31, kind: 'task', typeName: 'Task', title: 'Card field', parent: 10 }),
          workItem({ id: 32, kind: 'task', typeName: 'Task', title: 'Its fix', parent: 11 }),
        ],
      }),
    );
    start();
    const p = await page();
    expect(shown(p)).toEqual(['10', '31', '11']);
    start({}, { sessions: [chat({ state: 'waiting', workItems: [11] })] });
    await flushPromises();
    expect(p.get('[data-group=needs-you]').findAll('[data-item]')[0]!.attributes('data-item')).toBe('11');
    expect(shown(p)).toEqual(['11', '10', '31']);
    expect(p.get('[data-elsewhere="10"] a').text()).toBe('1 needs you');
  });

  it('keeps what needs the user on top with its own tasks, and says so where it would be', async () => {
    server(() =>
      view({
        items: [workItem({ id: 10, parent: 20, tasks: 1 }), workItem({ id: 11, parent: 20 })],
        parents: [workItem({ id: 20, kind: 'feature', typeName: 'Feature', title: 'Deposits', mine: false })],
        tasks: [workItem({ id: 31, kind: 'task', typeName: 'Task', title: 'Card field', parent: 10 })],
      }),
    );
    start({}, { sessions: [chat({ state: 'waiting', workItems: [10] })] });
    const p = await page();
    expect(shown(p)).toEqual(['10', '20', '11']);
    expect(p.get('[data-group=needs-you]').findAll('[data-item]')).toHaveLength(1);
    expect(p.get('[data-elsewhere="20"] a').text()).toBe('1 needs you');
    expect(p.get('[data-elsewhere="20"] a').attributes('href')).toBe('#/devops/10');
    await p.get('[data-group=needs-you] [data-fold]').trigger('click');
    expect(shown(p)).toEqual(['10', '31', '20', '11']);
  });

  it('shares the width between the list and the item with the line between them, remembered', async () => {
    server(() => view());
    start();
    go('devops/10');
    const p = await page();
    const list = p.get('.work-list').element as HTMLElement;
    Object.defineProperty(list, 'offsetWidth', { value: 500, configurable: true });
    Object.defineProperty(list.parentElement!, 'clientWidth', { value: 1250, configurable: true });
    const line = p.get('[role=separator]');
    expect(line.attributes('aria-controls')).toBe('devops-pane');
    const width = async (key: string) => {
      await line.trigger('keydown', { key });
      return (list.parentElement!.getAttribute('style') ?? '').replace(/\s/g, '');
    };
    expect(await width('ArrowRight')).toContain('--work-list:41.92%');
    // Neither gets narrower than it can be read.
    expect(await width('Home')).toContain('--work-list:35.2%');
    expect(await width('End')).toContain('--work-list:62.24%');
    p.unmount();
    const again = await page();
    expect(again.html()).toContain('--work-list: 62.24%');
    await again.get('[role=separator]').trigger('dblclick');
    expect(again.html()).not.toContain('--work-list');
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
    await by(p, 'Who');
    expect(p.findAll('[data-group]').map((g) => g.attributes('data-group'))).toEqual(['you', 'who:Tess Lund']);
    await p.get('[data-group=you] [data-band]').trigger('click');
    expect(shown(p)).toEqual(['11']);
    p.unmount();
    expect((await page()).find('[data-group=you]').exists()).toBe(true);
  });

  it('puts an item with a chat that waits first, whatever list it would be in, and says how long it has waited', async () => {
    server(() => view());
    const waits = { state: 'waiting' as const, doing: 'Asks to run a command' };
    start({}, { sessions: [chat({ ...waits, workItems: [13] }), chat({ id: 'c2', workItems: [10] })] });
    const p = await page();
    await by(p, 'Stage');
    expect(p.findAll('[data-group]').map((g) => g.attributes('data-group'))).toEqual(['needs-you', 'build', 'test']);
    expect(shown(p)).toEqual(['13', '10', '11']);
    expect(p.get('[data-item="13"]').text()).toMatch(/You\s*12 min$/);
    expect(p.get('[data-item="10"]').text()).toMatch(/Claude\s*1 min$/);
    expect(p.get('nav[aria-label=Lists]').text()).toMatch(/Active3.*Waiting for release0/);
    // One group, also when the others are by who, and it stays folded.
    await p.get('[data-group=needs-you] [data-band]').trigger('click');
    await by(p, 'Who');
    expect(p.findAll('[data-group]').map((g) => g.attributes('data-group'))).toEqual([
      'needs-you',
      'claude',
      'who:Tess Lund',
    ]);
    expect(shown(p)).toEqual(['10', '11']);
    // Answered: it goes back to its own list.
    apply({ ...store.state!, revision: store.state!.revision + 1, sessions: [] });
    await flushPromises();
    expect(p.find('[data-group=needs-you]').exists()).toBe(false);
    expect(p.get('nav[aria-label=Lists]').text()).toMatch(/Active2.*Waiting for release1/);
  });

  it('shows an open item with its chats, and who has it because of them', async () => {
    server(() => view());
    const withTwo = state([account({ id: 'main', label: 'Main' }), account({ id: 'a2', label: 'Second' })]);
    start(
      {},
      {
        main: withTwo.main,
        accounts: withTwo.accounts,
        sessions: [
          chat({ state: 'waiting', doing: 'Asks to run a command', name: '11 hours', workItems: [11] }),
          chat({ id: 'c2', parentId: 'c1', accountId: 'a2', name: 'Check the calendar', workItems: [11] }),
          chat({ id: 'c3', name: '10 the bill', workItems: [10] }),
        ],
      },
    );
    go('devops/11');
    const p = await page();
    const who = p.get('[data-who]').text();
    for (const text of ['You', 'for 12 min', '“11 hours” asks to run a command. Assigned to Tess Lund.'])
      expect(who).toContain(text);
    const chats = p.get('[data-chats]');
    expect(chats.get('h3').text()).toBe('Chats');
    expect(chats.get('[data-note]').text()).toBe('1 needs you, 1 working');
    expect(chats.findAll('[data-item-chat]').map((r) => r.attributes('data-item-chat'))).toEqual(['c1', 'c2']);
    expect(chats.get('[data-item-chat=c2]').text()).toContain('Check the calendar. Started by 11 hours');
    // How long the one has waited, how long the other runs.
    expect(chats.findAll('[data-how-long]').map((r) => r.text())).toEqual(['Waits for you for 12m', 'Running for 30m']);
    go('devops/10');
    await flushPromises();
    expect(p.get('[data-who]').text()).toContain('Works on it in “10 the bill”. Assigned to Tess Lund.');
    go('devops/14');
    await flushPromises();
    expect(p.find('[data-chats]').exists()).toBe(false);
  });

  it('lists the chats that belong to no item apart, what waits first', async () => {
    server(() => view());
    start(
      {},
      {
        sessions: [
          chat({ id: 'c1' }),
          chat({ id: 'c2', name: 'Weekly report', project: 'reports', workItems: [] }),
          chat({ id: 'c3', name: 'Tidy the checks', state: 'waiting', workItems: [] }),
          chat({ id: 'c4', name: 'A delegated run', parentId: 'c2', workItems: [] }),
          chat({ id: 'c5', name: 'Long gone', state: 'done', endedAt: NOW - 11 * 60_000, workItems: [] }),
        ],
      },
    );
    go('devops/chats');
    const p = await page();
    const rows = () => p.findAll('[data-now-row]').map((r) => r.attributes('data-now-row'));
    expect(rows()).toEqual(['c3', 'c2', 'c4']);
    expect(p.findAll('[data-how-long]').map((r) => r.text())).toEqual(['12m', '30m', '30m']);
    expect(p.get('nav[aria-label=Lists] [aria-current=page]').text()).toBe('Chats2');
    expect(p.find('[role=radiogroup]').exists()).toBe(false);
    window.dispatchEvent(new KeyboardEvent('keydown', { key: 'f', ctrlKey: true }));
    await flushPromises();
    await p.get('input[type=search]').setValue('report');
    expect(rows()).toEqual(['c2']);
    window.dispatchEvent(new KeyboardEvent('keydown', { key: 'Escape' }));
    const none = async (sessions: State['sessions']) => {
      apply({ ...store.state!, revision: store.state!.revision + 1, sessions });
      await flushPromises();
      return p.get('[data-devops-none]').text();
    };
    expect(await none([chat()])).toBe('Every chat belongs to one of your work items.');
    expect(await none([])).toBe('No chats right now.');
  });

  it('opens a chat in the Claude app from the Chats list and from an item, and says when it could not', async () => {
    const calls = server(() => view());
    const answers = globalThis.fetch;
    vi.stubGlobal('fetch', async (path: string, init?: RequestInit) => {
      const answer = await answers(path, init);
      if (path !== '/api/sessions/open') return answer;
      return new Response(JSON.stringify({ error: 'The Claude app has no such chat.' }), { status: 404 });
    });
    start(
      {},
      {
        sessions: [
          chat({ id: 'c1', workItems: [11], inApp: true }),
          chat({ id: 'c2', name: 'Weekly report', workItems: [], inApp: true }),
        ],
      },
    );
    for (const [where, row, id] of [
      ['devops/chats', '[data-now-row="c2"]', 'c2'],
      ['devops/11', '[data-item-chat="c1"]', 'c1'],
    ] as const) {
      go(where);
      const p = await page();
      expect(p.find('[role=alert]').exists()).toBe(false);
      await p.get(`${row} [data-open-chat]`).trigger('click');
      await flushPromises();
      expect(calls.at(-1)).toEqual({ method: 'POST', path: '/api/sessions/open', body: { id } });
      expect(p.get('[role=alert]').text()).toBe('The Claude app has no such chat.');
      p.unmount();
    }
  });

  it('searches with Ctrl+F, in folded groups too, and closes with Escape', async () => {
    server(() => view());
    start();
    const p = await page();
    await by(p, 'Stage');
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

  it('fills the meter of a time under an hour, and marks where its estimate ended', async () => {
    server(() => view(), { stage: 'release', time: time(15, 30) });
    start();
    const p = await page();
    go('devops/11');
    await flushPromises();
    const grow = p.findAll('[data-meter] [data-part]').map((x) => Number(x.attributes('style')!.match(/[\d.]+/)![0]));
    expect(grow).toEqual([100]);
    expect(p.get('[data-end]').attributes('style')).toContain('left: 50%');
  });

  it('folds the quiet chats of an item once it has more than a few', async () => {
    server(() => view());
    const some = [
      chat({ id: 'c1', workItems: [11] }),
      chat({ id: 'c2', state: 'idle', workItems: [11] }),
      chat({ id: 'c3', state: 'done', workItems: [11] }),
    ];
    start({}, { sessions: some });
    go('devops/11');
    const p = await page();
    const ids = () => p.findAll('[data-item-chat]').map((r) => r.attributes('data-item-chat'));
    expect(ids()).toEqual(['c1', 'c2', 'c3']);
    expect(p.find('[data-quiet-chats]').exists()).toBe(false);
    start({}, { sessions: [...some, chat({ id: 'c4', state: 'waiting', workItems: [11] })] });
    await flushPromises();
    expect(ids()).toEqual(['c4', 'c1']);
    const fold = p.get('[data-quiet-chats]');
    expect(fold.text()).toBe('1 idle, 1 ended');
    expect(fold.attributes('aria-expanded')).toBe('false');
    await fold.trigger('click');
    expect(ids()).toEqual(['c4', 'c1', 'c2', 'c3']);
    expect(fold.attributes('aria-expanded')).toBe('true');
  });

  it('opens an item beside the list at its own address, with its steps, pull requests and activity', async () => {
    const calls = server(() => view());
    start();
    const p = await page();
    const row = p.get('[data-item="11"]');
    expect(row.attributes('href')).toBe('#/devops/11');
    go('devops/11');
    await flushPromises();
    expect(calls.at(-1)).toMatchObject({ method: 'GET', path: '/api/devops/items/11' });
    expect(row.attributes('aria-current')).toBe('true');
    const panel = p.get('[data-panel]');
    expect(panel.get('h2').text()).toBe('Opening hours');
    expect(panel.get('[data-who]').text()).toContain('Tess Lund');
    expect(panel.findAll('[data-steps-of] [data-step]').map((s) => s.attributes('data-step'))).toEqual([
      '20',
      '21',
      '22',
    ]);
    // A stage of one step is one line; what is ahead shares the last.
    expect(panel.get('[data-step="21"]').text()).toMatch(/^Done: Build\s*Fix$/);
    expect(panel.get('[data-step="22"]').text()).toMatch(/^Now: Test\s*Tess Lund$/);
    expect(panel.get('[data-stages-ahead]').text()).toMatch(/^Release\s*Nothing planned yet$/);
    expect(panel.get('#steps-heading + [data-note]').text()).toBe('2 of 3 done');
    // One change, with each branch it goes into.
    expect(panel.findAll('[data-change] > p').map((x) => x.text())).toEqual(['Split the bill']);
    expect(panel.findAll('[data-pull]').map((x) => x.text())).toEqual([
      expect.stringMatching(/^main\s*Merged/),
      expect.stringMatching(/^Staging\s*In review/),
      expect.stringMatching(/^Production\s*Draft/),
    ]);
    expect(panel.get('#pulls-heading + [data-note]').text()).toBe('2 open');
    expect(panel.get('[data-activity]').text()).toContain('Ready for test, to Tess Lund');
    // The same item under another list.
    go('devops/quiet/11');
    await flushPromises();
    expect(p.get('nav[aria-label=Lists] [aria-current=page]').text()).toContain('Gone quiet');
    expect(p.get('[data-panel] h2').text()).toBe('Opening hours');
  });

  it("sets an item's estimate beside the time Claude worked, and says nothing without either", async () => {
    const steps = [
      step({ id: 20, name: 'Analysis', stage: 'plan', progress: 'done', time: time(60, 42) }),
      step({ id: 21, name: 'Fix', progress: 'done', time: time(120, 171) }),
      step({ id: 22, name: 'Test', stage: 'test', time: time(60, 6) }),
      step({ id: 23, name: 'Try it', stage: 'test', progress: 'todo', time: time(30) }),
    ];
    server(() => view(), { steps, time: time(null, 9) });
    start();
    const p = await page();
    go('devops/11');
    await flushPromises();
    const hours = (id: number) => p.get(`[data-step="${id}"] [data-hours]`).text();
    expect(hours(20)).toContain('estimated 1 h, worked 0.7 h, 0.3 h under');
    expect(p.get('[data-step="21"] [data-off]').text()).toBe('+0.9 h');
    const figure = (id: number) => p.get(`[data-step="${id}"] [data-figure]`).text();
    expect([20, 21, 22, 23].map(figure)).toEqual(['0.7 h', '2.9 h', '0.1 of 1 h', '– of 0.5 h']);
    expect(p.findAll('[data-step="20"] [data-part]').map((x) => x.attributes('data-part'))).toEqual([
      'actual',
      'under',
    ]);
    // The two tests in a line of their own, with what they took together.
    expect(p.get('[data-steps-of=test]').text()).toMatch(/^Now: Test\s*0 of 2/);
    expect(p.findAll('[data-steps-of=test] [data-figure]').map((x) => x.text())).toEqual([
      '0.1 h',
      '0.1 of 1 h',
      '– of 0.5 h',
    ]);
    const box = p.get('[data-time]').text();
    // 42 + 171 + 6 minutes on its steps and 9 on itself, of 4.5 h.
    expect(box).toContain('4.5 h');
    expect(p.get('[data-actual]').text()).toBe('3.8 h');
    expect(p.findAll('[data-meter] [data-part]').map((x) => x.attributes('data-part'))).toEqual([
      'plan',
      'build',
      'test',
      'itself',
      'left',
    ]);
    expect(p.get('[data-time-parts]').text()).toMatch(/Outside its steps\s*0.2 h$/);
    expect(p.get('[data-left]').text()).toBe('0.7 h');
    expect(box).not.toContain('Counted since');
  });

  it('says since when the time is counted where some may be missing, and nothing of time where there is none', async () => {
    let over: Partial<OpenedItem> = { time: time(null, 84, true), steps: [] };
    vi.stubGlobal('fetch', async (path: string) => {
      const answer = /items\/\d+$/.test(path) ? opened(11, over) : view();
      return new Response(JSON.stringify(answer), { status: 200 });
    });
    start();
    const p = await page();
    go('devops/11');
    await flushPromises();
    expect(p.get('[data-time]').text()).toContain('1.4 h');
    expect(p.get('[data-since]').text()).toMatch(/^Counted since \d+ \w+/);
    expect(p.find('[data-meter]').exists()).toBe(false);
    over = {};
    go('devops/12');
    await flushPromises();
    expect(p.find('[data-time]').exists()).toBe(false);
  });

  it('opens the item, a step and a pull request in the browser from the desktop app only', async () => {
    const calls = server(() => view());
    start();
    go('devops/11');
    const p = await page();
    const opened = async (what: string) => {
      await p.get(what).trigger('click');
      await flushPromises();
      return calls.at(-1);
    };
    const sent = (body: object) => ({ method: 'POST', path: '/api/devops/open', body });
    expect(await opened('[data-open-item]')).toEqual(sent({ item: 11 }));
    expect(await opened('[data-step="21"]')).toEqual(sent({ item: 21 }));
    expect(await opened('[data-pull="701"]')).toEqual(sent({ pullRequest: 701 }));
    start({}, { desktop: null });
    await flushPromises();
    expect(p.find('[data-open-item]').exists()).toBe(false);
    // Its close button is left, and the lines of its activity, whose tooltips say them in full.
    const buttons = p.findAll('[data-panel] button').filter((b) => !b.element.closest('[data-activity]'));
    expect(buttons).toHaveLength(1);
  });

  it('closes the item with Escape or its button, focus back on its row', async () => {
    server(() => view());
    start();
    go('devops/release/13');
    const p = await page();
    window.dispatchEvent(new KeyboardEvent('keydown', { key: 'Escape' }));
    await flushPromises();
    expect(location.hash).toBe('#/devops/release');
    expect(p.find('[data-panel]').exists()).toBe(false);
    expect(document.activeElement).toBe(p.get('[data-item="13"]').element);
    go('devops/release/13');
    await flushPromises();
    await p.get('[data-close]').trigger('click');
    await flushPromises();
    expect(p.find('[data-panel]').exists()).toBe(false);
  });

  it('closes the item before the search, which stays, and unfolds the group its row is in', async () => {
    server(() => view());
    start();
    const p = await page();
    await by(p, 'Stage');
    const escape = async () => {
      window.dispatchEvent(new KeyboardEvent('keydown', { key: 'Escape' }));
      await flushPromises();
    };
    await p.get('[data-find]').trigger('click');
    await flushPromises();
    await p.get('input[type=search]').setValue('tess');
    go('devops/11');
    await flushPromises();
    await escape();
    expect(location.hash).toBe('#/devops');
    expect(p.get<HTMLInputElement>('input[type=search]').element.value).toBe('tess');
    expect(document.activeElement).toBe(p.get('[data-item="11"]').element);
    await escape();
    expect(p.find('input[type=search]').exists()).toBe(false);
    go('devops/11');
    await flushPromises();
    await p.get('[data-group=test] [data-band]').trigger('click');
    expect(p.find('[data-item="11"]').exists()).toBe(false);
    await escape();
    expect(document.activeElement).toBe(p.get('[data-item="11"]').element);
  });

  it('reads no item once the window is away, and again when it is back', async () => {
    let answer: (r: Response) => void = () => {};
    const paths: string[] = [];
    vi.stubGlobal('fetch', (path: string) => {
      paths.push(path);
      return path === '/api/devops'
        ? new Promise<Response>((r) => (answer = r))
        : Promise.resolve(new Response(JSON.stringify(opened(11))));
    });
    start();
    go('devops/11');
    await page();
    store.away = true;
    answer(new Response(JSON.stringify(view())));
    await flushPromises();
    expect(paths).toEqual(['/api/devops']);
    store.away = false;
    await flushPromises();
    answer(new Response(JSON.stringify(view())));
    await flushPromises();
    expect(paths).toEqual(['/api/devops', '/api/devops', '/api/devops/items/11']);
  });

  it("gives an item in the list's place the focus, and brings the list back to search or group it", async () => {
    server(() => view());
    start();
    const p = await page();
    (p.get('.work-list').element as HTMLElement).style.display = 'none';
    go('devops/10');
    await flushPromises();
    expect(document.activeElement).toBe(p.get('[data-panel-body]').element);
    await p.get('[data-find]').trigger('click');
    await flushPromises();
    expect(location.hash).toBe('#/devops');
    expect(document.activeElement).toBe(p.get('input[type=search]').element);
    window.dispatchEvent(new KeyboardEvent('keydown', { key: 'Escape' }));
    go('devops/10');
    await flushPromises();
    await by(p, 'Kind');
    await flushPromises();
    expect(location.hash).toBe('#/devops');
  });

  it('shows what the list knows until the item is read, and drops an answer for another item', async () => {
    const waiting: Record<string, (r: Response) => void> = {};
    vi.stubGlobal('fetch', (path: string) =>
      path.startsWith('/api/devops/items/')
        ? new Promise<Response>((r) => (waiting[path] = r))
        : Promise.resolve(new Response(JSON.stringify(view()))),
    );
    start();
    go('devops/10');
    const p = await page();
    expect(p.get('[data-panel] h2').text()).toBe('The bill is wrong');
    expect(p.get('[data-reading]').text()).toContain('Reading its steps');
    go('devops/11');
    await flushPromises();
    waiting['/api/devops/items/10']!(new Response(JSON.stringify(opened(10))));
    await flushPromises();
    expect(p.get('[data-panel] h2').text()).toBe('Opening hours');
    expect(p.find('[data-reading]').exists()).toBe(true);
    waiting['/api/devops/items/11']!(new Response(JSON.stringify({ ...opened(11), item: null, problem: WAITS })));
    await flushPromises();
    expect(p.get('[data-item-problem]').text()).toBe(WAITS.message);
    expect(p.get('[data-reading]').text()).toBe('Not read yet.');
  });

  it('keeps the item open when it leaves the list, and says when it has no tasks', async () => {
    let answer = view();
    const calls = server(() => answer, { steps: [], pullRequestsRefused: true, pullRequests: [] });
    start();
    go('devops/10');
    const p = await page();
    expect(p.get('[data-no-steps]').text()).toBe('It has no tasks in DevOps.');
    expect(p.get('[data-side]').text()).toContain('The token may not read pull requests.');
    answer = view({ items: [], readAt: NOW + 1 });
    await p.get('[data-devops-read]').trigger('click');
    await flushPromises();
    expect(shown(p)).toEqual([]);
    expect(p.get('[data-panel] h2').text()).toBe('Item 10');
    // Read again with the list.
    expect(calls.filter((c) => c.path === '/api/devops/items/10')).toHaveLength(2);
  });

  it("shows an item's row when it is opened from elsewhere", async () => {
    server(() => view());
    start();
    const seen: string[] = [];
    vi.spyOn(HTMLElement.prototype, 'scrollIntoView').mockImplementation(function (this: HTMLElement) {
      seen.push(this.dataset.item ?? '');
    });
    go('devops/11');
    await page();
    expect(seen).toEqual(['11']);
    vi.restoreAllMocks();
  });

  it("keeps a closed item while the user's pull request waits", async () => {
    const closed = workItem({ id: 16, title: 'The login page', state: 'Closed', stage: 'release', pullsWaiting: 2 });
    server(() => view({ items: [closed] }));
    start();
    go('devops/release/16');
    const p = await page();
    expect(p.get('[data-item="16"]').text()).toContain('2 pull requests wait');
    expect(p.get('[data-who]').text()).toContain('It is closed, but 2 pull requests wait.');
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
