// The Now list with the work items its sessions are for: what a line says of them, where it leads, and when Azure DevOps
// is asked. The list itself is tested with the page (OverviewPage.test.ts).
import { enableAutoUnmount, flushPromises, mount } from '@vue/test-utils';
import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest';
import type { DevOps, Session } from '../api';
import { connectionMade } from '../devops';
import { apply, store } from '../store';
import { NOW, state } from '../test/state';
import { chat, workItem } from '../test/work';
import NowCard from './NowCard.vue';

const DAY = 24 * 3_600_000;
const items = [
  workItem({ id: 4110, title: 'The bill is wrong' }),
  workItem({ id: 4120, title: 'Opening hours', kind: 'feature', typeName: 'Feature', stage: 'release', state: 'Done' }),
  workItem({ id: 4130, title: 'Old menu', changedAt: NOW - 40 * DAY }),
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

/** What was asked of the server, which answers each with `answer`. */
function server(answer: () => DevOps | Promise<Response>): string[] {
  const asked: string[] = [];
  vi.stubGlobal('fetch', async (path: string) => {
    asked.push(path);
    const a = answer();
    return a instanceof Promise ? a : new Response(JSON.stringify(a));
  });
  return asked;
}
function start(sessions: Session[], connected = true): void {
  store.now = NOW;
  apply({
    ...state([]),
    sessions,
    devops: connected ? { organization: 'example', project: 'Example', problem: null } : null,
  });
}
const card = async (chosen: string[] = []) => {
  const c = mount(NowCard, {
    props: { sessions: store.state!.sessions, accounts: new Map(), chosen },
    attachTo: document.body,
  });
  await flushPromises();
  return c;
};
type Card = Awaited<ReturnType<typeof card>>;
const row = (c: Card, id: string) => c.get(`[data-now-row="${id}"]`);
const itemsIn = (c: Card, id: string) =>
  row(c, id)
    .findAll('[data-session-item]')
    .map((i) => i.attributes('data-session-item'));

// Another connection each time, so no test starts with what the one before read.
beforeEach(connectionMade);
afterEach(() => {
  store.state = null;
  store.away = false;
  vi.useRealTimers();
  vi.unstubAllGlobals();
});
enableAutoUnmount(afterEach);

describe('NowCard with chats of the Claude app', () => {
  it('opens one from its line, only in the desktop app, and says when it could not', async () => {
    let status = 200;
    const calls: [string, unknown][] = [];
    vi.stubGlobal('fetch', async (path: string, init?: RequestInit) => {
      if (path !== '/api/sessions/open') return new Response(JSON.stringify(view()));
      calls.push([path, JSON.parse(init!.body as string)]);
      return new Response(JSON.stringify(status === 200 ? store.state : { error: 'Warden could not open it.' }), {
        status,
      });
    });
    const chats = [
      chat({ id: 'a', name: '4110 split the bill', workItems: [4110], inApp: true }),
      chat({ id: 'b', parentId: 'a', accountId: 'a2', name: 'fix the hours', workItems: [] }),
    ];
    start(chats);
    let c = await card();
    // The demo in the browser can open none, so nothing stands there.
    expect(c.find('[data-open-chat]').exists()).toBe(false);
    expect(row(c, 'a').classes()).not.toContain('now-opens');
    c.unmount();

    apply({ ...store.state!, desktop: { startWithWindows: false } });
    c = await card();
    const button = row(c, 'a').get('[data-open-chat]');
    expect(button.attributes('aria-label')).toBe('Open chat 4110 split the bill');
    // The line beside it keeps the same columns without one, and the line itself still opens its item.
    expect(row(c, 'b').find('[data-open-chat]').exists()).toBe(false);
    expect(row(c, 'b').classes()).toContain('now-opens');
    expect(row(c, 'a').get('a[data-session-name]').attributes('href')).toBe('#/devops/4110');
    await button.trigger('click');
    await flushPromises();
    expect(calls).toEqual([['/api/sessions/open', { id: 'a' }]]);
    expect(c.find('[role=alert]').exists()).toBe(false);
    status = 500;
    await button.trigger('click');
    await flushPromises();
    expect(c.get('[role=alert]').text()).toBe('Warden could not open it.');
    status = 200;
    await button.trigger('click');
    await flushPromises();
    expect(c.find('[role=alert]').exists()).toBe(false);
  });
});

describe('NowCard with work items', () => {
  it("says a session's item under its own name, with its stage, and the line opens it", async () => {
    server(() => view());
    start([
      chat({ id: 'a', name: '4110 split the bill', workItems: [4110] }),
      chat({ id: 'b', name: 'fix the hours', workItems: [4120] }),
      chat({ id: 'c', name: 'Tidy up', workItems: [] }),
      chat({ id: 'd', name: 'order 14110', workItems: [4110] }),
    ]);
    const c = await card();
    const link = row(c, 'a').get('a[data-session-name]');
    expect(link.text()).toBe('4110 split the bill. Opens Bug 4110, Active: The bill is wrong');
    expect(link.attributes('href')).toBe('#/devops/4110');
    // Its number is in the name already; the other's is not, and that one opens in its own list.
    expect(row(c, 'a').get('[data-session-item]').text()).toBe('The bill is wrong');
    expect(row(c, 'b').get('[data-session-item]').text()).toBe('4120Opening hours');
    expect(row(c, 'b').get('a').attributes('href')).toBe('#/devops/release/4120');
    expect(row(c, 'b').get('[data-stage]').attributes('data-stage')).toBe('release');
    // Part of a longer number is not its number.
    expect(row(c, 'd').get('[data-session-item]').text()).toBe('4110The bill is wrong');
    // One without an item is as it always was.
    expect(row(c, 'c').find('a').exists()).toBe(false);
    expect(row(c, 'c').find('button[data-session-name]').exists()).toBe(true);
    expect(row(c, 'c').find('[data-stage]').exists()).toBe(false);
  });

  it('opens an item among those under way while a chat of it waits, as the DevOps page lists it', async () => {
    server(() => view());
    start([
      chat({ id: 'a', workItems: [4120] }),
      chat({ id: 'b', workItems: [4120], state: 'waiting' }),
      chat({ id: 'c', workItems: [4130] }),
    ]);
    const c = await card();
    expect(row(c, 'a').get('a').attributes('href')).toBe('#/devops/4120');
    expect(row(c, 'c').get('a').attributes('href')).toBe('#/devops/quiet/4130');
  });

  it('names each of several items, a link each, and an ended one without its stage', async () => {
    server(() => view());
    start([
      chat({ id: 'a', name: '4110 and 4120', workItems: [4110, 4120] }),
      chat({ id: 'b', state: 'done', endedAt: NOW - 1000, workItems: [4110] }),
      // DevOps did not say what 9999 is.
      chat({ id: 'c', workItems: [9999] }),
    ]);
    const c = await card();
    expect(itemsIn(c, 'a')).toEqual(['4110', '4120']);
    expect(
      row(c, 'a')
        .findAll('a')
        .map((a) => a.attributes('href')),
    ).toEqual(['#/devops/4110', '#/devops/release/4120']);
    expect(row(c, 'a').get('[data-session-name]').element.tagName).toBe('BUTTON');
    expect(itemsIn(c, 'b')).toEqual(['4110']);
    expect(itemsIn(c, 'c')).toEqual([]);
    // No line has a stage to say, so there is no column for it.
    expect(c.find('[data-stage]').exists()).toBe(false);
    expect(row(c, 'a').classes()).toContain('grid-cols-now');
  });

  it('has no column for the stage while the lines that say one are folded away', async () => {
    server(() => view());
    start([chat({ id: 'a', workItems: [4110] }), chat({ id: 'b', state: 'idle', workItems: [] })]);
    const c = await card();
    expect(row(c, 'b').classes()).toContain('grid-cols-now-stages');
    await c.get('[data-now=working] [data-band]').trigger('click');
    expect(row(c, 'b').classes()).toContain('grid-cols-now');
  });

  it('keeps the focus on a name that turns into a link when its item is read, and back', async () => {
    let answer: (r: Response) => void = () => {};
    server(() => new Promise<Response>((r) => (answer = r)));
    start([chat({ workItems: [4110] })]);
    const c = await card();
    row(c, 'c1').get<HTMLElement>('button[data-session-name]').element.focus();
    answer(new Response(JSON.stringify(view())));
    await flushPromises();
    expect(document.activeElement).toBe(row(c, 'c1').get('a[data-session-name]').element);
    apply({ ...store.state!, devops: null });
    await flushPromises();
    expect(document.activeElement).toBe(row(c, 'c1').get('button[data-session-name]').element);
  });

  it('looks as before while DevOps is not connected or cannot be read', async () => {
    const asked = server(() => view({ readAt: null, items: [] }));
    start([chat({ workItems: [4110] })], false);
    const c = await card();
    expect(asked).toEqual([]);
    expect(c.find('a').exists()).toBe(false);
    c.unmount();
    start([chat({ workItems: [4110] })]);
    const read = await card();
    expect(asked).toEqual(['/api/devops']);
    expect(read.find('a').exists()).toBe(false);
    expect(row(read, 'c1').classes()).toContain('min-h-11');
  });

  it('reads only while there is a session to show, every two minutes, and never asks for the old items', async () => {
    vi.useFakeTimers({ toFake: ['setInterval', 'clearInterval'] });
    const asked = server(() => view({ older: 'wanted' }));
    start([]);
    const c = await card();
    expect(asked).toEqual([]);
    await c.setProps({ sessions: [chat({ workItems: [4110] })] });
    await flushPromises();
    expect(asked).toEqual(['/api/devops']);
    vi.advanceTimersByTime(2 * 60_000);
    await flushPromises();
    expect(asked).toEqual(['/api/devops', '/api/devops']);
    store.away = true;
    await flushPromises();
    vi.advanceTimersByTime(10 * 60_000);
    expect(asked).toHaveLength(2);
    store.away = false;
    await flushPromises();
    // The chosen accounts have none to show.
    await c.setProps({ chosen: ['other'] });
    vi.advanceTimersByTime(10 * 60_000);
    expect(asked).toHaveLength(3);
    await c.setProps({ chosen: [], sessions: [] });
    vi.advanceTimersByTime(10 * 60_000);
    expect(asked).toHaveLength(3);
  });

  it('starts with what was read last, but never with that of another connection', async () => {
    server(() => view());
    start([chat({ workItems: [4110] })]);
    (await card()).unmount();
    server(() => new Promise<Response>(() => {}));
    const again = await card();
    expect(itemsIn(again, 'c1')).toEqual(['4110']);
    apply({ ...store.state!, devops: { organization: 'example', project: 'Other', problem: null } });
    await flushPromises();
    expect(itemsIn(again, 'c1')).toEqual([]);
  });
});
