import { flushPromises, mount } from '@vue/test-utils';
import { afterEach, describe, expect, it, vi } from 'vitest';
import { defineComponent } from 'vue';
import type { Theme } from '../api';
import { desktop } from '../desktop';
import { closeModal, go, route } from '../route';
import AppearanceSection from '../settings/AppearanceSection.vue';
import SettingsModal from '../settings/SettingsModal.vue';
import { apply, store } from '../store';
import { fakeServer } from '../test/api';
import { NOW, account, state } from '../test/state';
import { chat } from '../test/work';
import AppSidebar from './AppSidebar.vue';
import { collapsed, toggleSidebar, useSidebarKey } from './sidebar';
import TopStrip from './TopStrip.vue';

afterEach(() => {
  desktop.inApp = false;
  store.state = null;
  store.connected = true;
  closeModal();
  delete document.documentElement.dataset.theme;
  vi.restoreAllMocks();
  vi.unstubAllGlobals();
});

function systemTheme(initial: 'light' | 'dark') {
  const query = '(prefers-color-scheme: dark)';
  const matchMedia = window.matchMedia.bind(window);
  const media = matchMedia(query);
  let dark = initial === 'dark';
  Object.defineProperty(media, 'matches', { get: () => dark });
  vi.spyOn(window, 'matchMedia').mockImplementation((q) => (q === query ? media : matchMedia(q)));
  return (theme: 'light' | 'dark') => {
    dark = theme === 'dark';
    media.dispatchEvent(new MediaQueryListEvent('change', { media: query, matches: dark }));
  };
}

function themeServer(theme: Theme) {
  const initial = state([]);
  apply({ ...initial, settings: { ...initial.settings, theme } });
  const calls = fakeServer(() => ({
    ...initial,
    settings: { ...initial.settings, ...(calls.at(-1)?.body as { theme: Theme }) },
  }));
  return calls;
}

describe('AppSidebar', () => {
  const escape = async () => {
    document.activeElement!.dispatchEvent(new KeyboardEvent('keydown', { key: 'Escape', bubbles: true }));
    await flushPromises();
    // Reka gives focus back on the next tick.
    await new Promise((r) => setTimeout(r, 0));
  };

  it('opens Settings at App with focus inside; Escape gives it back to the button', async () => {
    store.state = state([account({ id: 'main', label: 'Main' })]);
    fakeServer(() => store.state!);
    const settings = mount(SettingsModal, { attachTo: document.body });
    const bar = mount(AppSidebar, { attachTo: document.body });
    const button = bar.findAll<HTMLButtonElement>('button').find((b) => b.text() === 'Settings')!;
    button.element.focus();
    await button.trigger('click');
    await flushPromises();
    expect(route.section.value).toBe('app');
    const dialog = document.querySelector('[role=dialog]');
    expect(dialog?.contains(document.activeElement)).toBe(true);
    await escape();
    expect(document.querySelector('[role=dialog]')).toBeNull();
    expect(document.activeElement).toBe(button.element);
    bar.unmount();
    settings.unmount();
  });

  describe('collapsed', () => {
    const press = (init: KeyboardEventInit) => {
      const e = new KeyboardEvent('keydown', { bubbles: true, cancelable: true, ...init });
      window.dispatchEvent(e);
      return e;
    };
    const Keys = defineComponent({ setup: () => (useSidebarKey(), () => null) });
    afterEach(() => {
      if (collapsed.value) toggleSidebar();
      localStorage.clear();
    });

    it('goes and comes back with the button at the start of the top strip, saying so, and is remembered', async () => {
      const strip = mount(TopStrip);
      const bar = mount(AppSidebar);
      const button = strip.get('[data-sidebar-toggle]');
      expect(strip.findAll('button')[0]!.element).toBe(button.element);
      expect(button.attributes('aria-controls')).toBe(bar.attributes('id'));
      expect(button.attributes('aria-expanded')).toBe('true');
      expect(button.attributes('aria-keyshortcuts')).toBe('Control+B');
      expect(button.attributes('aria-label')).toBe('Collapse the sidebar');
      await button.trigger('click');
      expect(button.attributes('aria-expanded')).toBe('false');
      expect(button.attributes('aria-label')).toBe('Expand the sidebar');
      expect(bar.attributes('data-collapsed')).toBeDefined();
      expect(localStorage.getItem('warden.sidebar')).toBe('collapsed');
      // A window opened later starts collapsed.
      vi.resetModules();
      expect((await import('./sidebar')).collapsed.value).toBe(true);
      await button.trigger('click');
      expect(bar.attributes('data-collapsed')).toBeUndefined();
      expect(localStorage.getItem('warden.sidebar')).toBe('open');
      strip.unmount();
      bar.unmount();
    });

    it('follows Ctrl+B, once per press, and not with other keys or under a dialog', () => {
      const keys = mount(Keys);
      expect(press({ key: 'b', ctrlKey: true }).defaultPrevented).toBe(true);
      expect(collapsed.value).toBe(true);
      press({ key: 'b', ctrlKey: true, repeat: true });
      press({ key: 'b' });
      press({ key: 'b', ctrlKey: true, shiftKey: true });
      expect(collapsed.value).toBe(true);
      const dialog = document.createElement('div');
      dialog.setAttribute('role', 'dialog');
      document.body.append(dialog);
      press({ key: 'b', ctrlKey: true });
      expect(collapsed.value).toBe(true);
      dialog.remove();
      press({ key: 'B', ctrlKey: true });
      expect(collapsed.value).toBe(false);
      keys.unmount();
    });

    it('keeps every page, account and button by name, each account with its week and whether it works', async () => {
      const st = state([account({ id: 'main', label: 'Main' }), account({ id: 's', label: 'Second' })]);
      st.main!.usage = {
        readAt: NOW,
        fiveHour: null,
        weekly: { usedPercent: 85, resetsAt: NOW + 3_600_000 },
        perModelWeekly: [],
        extra: null,
      };
      st.sessions = [
        {
          id: 'w',
          parentId: null,
          accountId: 'main',
          provider: 'claude',
          state: 'working',
          doing: 'Editing files',
          project: null,
          name: 'Fix the login page',
          startedAt: NOW,
          lastEventAt: NOW,
          endedAt: null,
          subagents: [],
          signedInAs: null,
          source: 'hook',
          waitingSince: null,
          workItems: [],
          inApp: false,
        },
      ];
      st.news.unseen = 3;
      store.now = NOW;
      store.state = st;
      toggleSidebar();
      const bar = mount(AppSidebar, { attachTo: document.body });
      expect(bar.findAll('nav a').map((a) => a.text())).toEqual(['Overview', 'Memory', 'News 3 new']);
      expect(bar.get('[data-news-badge]').text()).toBe('3');
      const accounts = bar.findAll<HTMLButtonElement>('[data-collapsed-account]');
      expect(accounts.map((a) => a.attributes('aria-label'))).toEqual([
        'Main, Week 85% used, working',
        'Second, Weekly limit not read yet',
      ]);
      expect(accounts.map((a) => a.find('[data-busy-dot]').exists())).toEqual([true, false]);
      expect(bar.findAll('button').some((b) => b.text() === 'Settings')).toBe(true);
      // The name in the shared tooltip, from the keyboard too.
      accounts[0]!.element.focus();
      await flushPromises();
      expect(document.getElementById(accounts[0]!.attributes('aria-describedby') ?? '')?.textContent).toBe(
        'Main, Week 85% used, working',
      );
      bar.unmount();
    });
  });

  it('counts the work items with a chat that waits, on the icon too once collapsed', async () => {
    const st = state([account({ id: 'main', label: 'Main' })]);
    st.devops = { organization: 'example', project: 'Example', problem: null };
    st.sessions = [
      chat({ state: 'waiting', workItems: [1, 2] }),
      chat({ id: 'c2', state: 'waiting', workItems: [2] }),
      chat({ id: 'c3', state: 'working', workItems: [3] }),
      chat({ id: 'c4', state: 'waiting', workItems: [] }),
    ];
    store.now = NOW;
    store.state = st;
    const bar = mount(AppSidebar);
    expect(bar.get('[data-devops-count]').text()).toBe('2 items need you');
    expect(bar.find('[data-devops-badge]').exists()).toBe(false);
    toggleSidebar();
    await flushPromises();
    expect(bar.get('[data-devops-badge]').text()).toBe('2');
    toggleSidebar();
    st.sessions = [chat()];
    store.state = { ...st };
    await flushPromises();
    expect(bar.find('[data-devops-count]').exists()).toBe(false);
    bar.unmount();
  });

  it('opens Add account on its own from the button beside Accounts; closing it any way goes back to the page', async () => {
    store.state = state([account({ id: 'main', label: 'Main' })]);
    const calls = fakeServer(() => store.state!);
    const settings = mount(SettingsModal, { attachTo: document.body });
    const bar = mount(AppSidebar, { attachTo: document.body });
    const add = bar.get<HTMLButtonElement>('button[aria-label="Add account"]');

    for (const how of ['Cancel', 'Escape', 'a click beside it', 'an account added'] as const) {
      add.element.focus();
      await add.trigger('click');
      await flushPromises();
      expect(route.addAlone.value).toBe(true);
      expect(route.settingsOpen.value).toBe(false);
      const dialogs = [...document.querySelectorAll('[role=dialog]')];
      expect(dialogs.map((d) => d.querySelector('h2')?.textContent)).toEqual(['Add account']);
      const dialog = dialogs[0]!;
      expect(dialog.contains(document.activeElement)).toBe(true);

      if (how === 'Cancel') {
        [...dialog.querySelectorAll('button')].find((b) => b.textContent!.trim() === 'Cancel')!.click();
      } else if (how === 'Escape') {
        document.activeElement!.dispatchEvent(new KeyboardEvent('keydown', { key: 'Escape', bubbles: true }));
      } else if (how === 'a click beside it') {
        // Reka listens for a press outside once the modal has opened (a timer turn later).
        await new Promise((r) => setTimeout(r, 0));
        const beside = bar.get('h2').element;
        beside.dispatchEvent(new PointerEvent('pointerdown', { bubbles: true }));
        beside.dispatchEvent(new PointerEvent('pointerup', { bubbles: true }));
        beside.dispatchEvent(new MouseEvent('click', { bubbles: true }));
      } else {
        dialog.querySelector('form')!.dispatchEvent(new Event('submit', { cancelable: true }));
      }
      await flushPromises();
      await new Promise((r) => setTimeout(r, 0));
      expect(route.addOpen.value, how).toBe(false);
      expect(route.settingsOpen.value, how).toBe(false);
      expect(location.hash, how).toBe('');
      expect(document.querySelector('[role=dialog]'), how).toBeNull();
      expect(document.activeElement, how).toBe(add.element);
    }
    expect(calls.filter((c) => c.method === 'POST')).toHaveLength(1);
    bar.unmount();
    settings.unmount();
  });

  it('still opens Add account over Settings › Accounts from there, and closing it goes back to Accounts', async () => {
    store.state = state([account({ id: 'main', label: 'Main' })]);
    fakeServer(() => store.state!);
    const settings = mount(SettingsModal, { attachTo: document.body });
    go('settings/accounts/add');
    await flushPromises();
    expect(route.addAlone.value).toBe(false);
    expect(route.settingsOpen.value).toBe(true);
    expect(document.querySelectorAll('[role=dialog]')).toHaveLength(2);

    const add = [...document.querySelectorAll('[role=dialog]')].find(
      (d) => d.querySelector('h2')?.textContent === 'Add account',
    )!;
    [...add.querySelectorAll('button')].find((b) => b.textContent!.trim() === 'Cancel')!.click();
    await flushPromises();
    expect(route.addOpen.value).toBe(false);
    expect(route.settingsOpen.value).toBe(true);
    expect(route.section.value).toBe('accounts');
    settings.unmount();
  });

  it('names Warden beside its mark, with no menu', () => {
    const bar = mount(AppSidebar);
    expect(bar.find('[aria-haspopup]').exists()).toBe(false);
    expect(bar.text()).toContain('Warden');
    expect(bar.find('img').attributes('alt')).toBe('');
    bar.unmount();
  });

  it.each([
    { system: 'light', setting: 'system', active: 'light', next: 'dark' },
    { system: 'dark', setting: 'system', active: 'dark', next: 'light' },
    { system: 'light', setting: 'light', active: 'light', next: 'dark' },
    { system: 'dark', setting: 'dark', active: 'dark', next: 'light' },
    { system: 'light', setting: 'dark', active: 'dark', next: 'system' },
    { system: 'dark', setting: 'light', active: 'light', next: 'system' },
  ] as const)(
    'switches $setting on a $system system to $next and saves it',
    async ({ system, setting, active, next }) => {
      systemTheme(system);
      const calls = themeServer(setting);
      const bar = mount(AppSidebar);
      const target = active === 'light' ? 'dark' : 'light';
      const button = bar.get(`button[aria-label="Switch to ${target} theme"]`);
      expect(button.get('svg').classes()).toContain(active === 'light' ? 'lucide-sun' : 'lucide-moon');

      await button.trigger('click');
      await flushPromises();
      expect(calls).toEqual([{ method: 'PUT', path: '/api/settings', body: { theme: next } }]);
      expect(store.state?.settings.theme).toBe(next);
      expect(document.documentElement.dataset.theme).toBe(next === 'system' ? undefined : next);
      expect(button.attributes('aria-label')).toBe(`Switch to ${active} theme`);
      expect(button.get('svg').classes()).toContain(target === 'light' ? 'lucide-sun' : 'lucide-moon');
      bar.unmount();
    },
  );

  it('follows system changes while open and stays in sync with Appearance in the desktop app', async () => {
    const changeSystem = systemTheme('light');
    desktop.inApp = true;
    const calls = themeServer('system');
    const bar = mount(AppSidebar);
    const appearance = mount(AppearanceSection);
    const button = bar.get('button[aria-label="Switch to dark theme"]');
    const radios = appearance.get('[role=radiogroup][aria-label=Theme]');

    changeSystem('dark');
    await flushPromises();
    expect(button.attributes('aria-label')).toBe('Switch to light theme');
    expect(button.get('svg').classes()).toContain('lucide-moon');
    expect(calls).toEqual([]);

    await button.trigger('click');
    await flushPromises();
    expect(radios.get('[aria-checked=true]').text()).toBe('Light');
    changeSystem('light');
    await flushPromises();
    expect(button.attributes('aria-label')).toBe('Switch to dark theme');

    await radios.findAll('[role=radio]')[2]!.trigger('click');
    await flushPromises();
    expect(button.attributes('aria-label')).toBe('Switch to light theme');
    expect(button.get('svg').classes()).toContain('lucide-moon');
    expect(calls.map((call) => call.body)).toEqual([{ theme: 'light' }, { theme: 'dark' }]);
    appearance.unmount();
    bar.unmount();
  });

  it.each([
    ['light', 'Switch to dark theme'],
    ['dark', 'Switch to light theme'],
  ] as const)('shows the tooltip on keyboard focus on a %s system', async (system, label) => {
    systemTheme(system);
    const bar = mount(AppSidebar, { attachTo: document.body });
    const button = bar.get<HTMLButtonElement>(`button[aria-label="${label}"]`);
    button.element.focus();
    await flushPromises();
    const tooltip = bar.get('[role=tooltip]');
    expect(tooltip.text()).toBe(label);
    expect(button.attributes('aria-describedby')).toBe(tooltip.attributes('id'));
    bar.unmount();
  });

  it('clears the theme error when Appearance saves a different theme', async () => {
    systemTheme('light');
    const initial = state([]);
    apply(initial);
    let refused = true;
    fakeServer(() =>
      refused
        ? { status: 409, error: 'Could not save the theme.' }
        : { ...initial, settings: { ...initial.settings, theme: 'dark' } },
    );
    const bar = mount(AppSidebar);
    await bar.get('[aria-label="Switch to dark theme"]').trigger('click');
    await flushPromises();
    expect(bar.get('[role=alert]').text()).toBe('Could not save the theme.');

    refused = false;
    const appearance = mount(AppearanceSection);
    await appearance.get('[aria-label=Theme]').findAll('[role=radio]')[2]!.trigger('click');
    await flushPromises();
    expect(store.state?.settings.theme).toBe('dark');
    expect(bar.find('[role=alert]').exists()).toBe(false);
    appearance.unmount();
    bar.unmount();
  });

  it('clears the theme error when Warden reconnects with the same theme', async () => {
    systemTheme('light');
    const initial = state([]);
    apply(initial);
    vi.stubGlobal('fetch', () => Promise.reject(new TypeError('Failed to fetch')));
    const bar = mount(AppSidebar);
    await bar.get('[aria-label="Switch to dark theme"]').trigger('click');
    await flushPromises();
    expect(store.connected).toBe(false);
    expect(bar.get('[role=alert]').text()).toBe('Warden could not be reached.');

    apply(initial);
    await flushPromises();
    expect(store.connected).toBe(true);
    expect(bar.find('[role=alert]').exists()).toBe(false);
    bar.unmount();
  });

  it('links Overview, Memory and News, marking the page shown, which stays marked under Settings', async () => {
    const bar = mount(AppSidebar);
    const current = () => bar.findAll('nav a[aria-current=page]').map((a) => a.text());
    expect(bar.findAll('nav a').map((a) => [a.text(), a.attributes('href')])).toEqual([
      ['Overview', '#/overview'],
      ['Memory', '#/memory'],
      ['News', '#/news'],
    ]);
    // DevOps right after the Overview, while Warden is connected to it.
    store.state = state([]);
    store.state.devops = { organization: 'example', project: 'Example', problem: null };
    await flushPromises();
    expect(bar.findAll('nav a').map((a) => a.attributes('href'))).toEqual([
      '#/overview',
      '#/devops',
      '#/memory',
      '#/news',
    ]);
    go('devops/release');
    await flushPromises();
    expect(current()).toEqual(['DevOps']);
    store.state.devops = null;
    // How many items are new, while some are.
    store.state.news.unseen = 2;
    await flushPromises();
    expect(bar.get('a[href="#/news"]').text()).toBe('News 2 new');
    store.state.news.unseen = 0;
    await flushPromises();
    expect(bar.get('a[href="#/news"]').text()).toBe('News');
    go('memory');
    await flushPromises();
    expect(current()).toEqual(['Memory']);
    await bar
      .findAll('button')
      .find((button) => button.text() === 'Settings')!
      .trigger('click');
    await flushPromises();
    expect(location.hash).toBe('#/settings/app');
    expect(current()).toEqual(['Memory']);
    closeModal();
    expect(location.hash).toBe('#/memory');
    go('news');
    await flushPromises();
    expect(current()).toEqual(['News']);
    go('settings/app');
    closeModal();
    expect(location.hash).toBe('#/news');
    go('overview');
    await flushPromises();
    expect(current()).toEqual(['Overview']);
    go('');
    await flushPromises();
    expect(current()).toEqual(['Overview']);
    bar.unmount();
  });
});
