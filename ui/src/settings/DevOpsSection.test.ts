import { enableAutoUnmount, flushPromises, mount } from '@vue/test-utils';
import { afterEach, describe, expect, it, vi } from 'vitest';
import type { DevOpsSummary, State } from '../api';
import { go } from '../route';
import { store } from '../store';
import { fakeServer } from '../test/api';
import { state } from '../test/state';
import DevOpsSection from './DevOpsSection.vue';

enableAutoUnmount(afterEach);
afterEach(() => {
  store.state = null;
  vi.unstubAllGlobals();
  go('');
});

const CONNECTED: DevOpsSummary = { organization: 'example', project: 'Example', problem: null };

function setup(devops: DevOpsSummary | null, answer?: () => State | { status: number; error: string }) {
  store.state = { ...state([]), desktop: { startWithWindows: true }, devops };
  const calls = fakeServer(answer ?? (() => store.state!));
  return { page: mount(DevOpsSection, { attachTo: document.body }), calls };
}
type Page = ReturnType<typeof setup>['page'];

async function fill(page: Page, values: Record<string, string>): Promise<void> {
  for (const [name, value] of Object.entries(values)) await page.get(`#devops-${name}`).setValue(value);
}

describe('DevOpsSection', () => {
  it('connects with the names and the token, which is hidden and gone afterwards', async () => {
    const { page, calls } = setup(null, () => ({ ...store.state!, devops: CONNECTED }));
    expect(page.get('#devops-token').attributes('type')).toBe('password');
    await fill(page, { organization: 'example', project: 'Example', token: ' made-up-token ' });
    await page.get('form').trigger('submit');
    await flushPromises();
    expect(calls).toEqual([
      {
        method: 'PUT',
        path: '/api/devops',
        body: { organization: 'example', project: 'Example', token: 'made-up-token' },
      },
    ]);
    expect(page.text()).toContain('Connected to example');
    expect(document.activeElement).toBe(page.get('[data-devops-open]').element);
    // The names come back to be changed; the token never does.
    await page.get('[data-devops-change]').trigger('click');
    expect(page.get<HTMLInputElement>('#devops-project').element.value).toBe('Example');
    expect(page.get<HTMLInputElement>('#devops-token').element.value).toBe('');
  });

  it('says why a connection was refused in amber, keeping what was typed', async () => {
    const { page } = setup(null, () => ({ status: 409, error: 'DevOps does not take the token.' }));
    await fill(page, { organization: 'example', project: 'Example', token: 'made-up-token' });
    await page.get('form').trigger('submit');
    await flushPromises();
    const error = page.get('[data-devops-error]');
    expect(error.text()).toBe('DevOps does not take the token.');
    expect(error.classes()).toContain('text-attn');
    expect(page.get<HTMLInputElement>('#devops-token').element.value).toBe('made-up-token');
  });

  it('opens the page where tokens are made once there is an organisation', async () => {
    const { page, calls } = setup(null);
    const make = page.get('[data-devops-tokens]');
    expect(make.attributes('aria-disabled')).toBe('true');
    await make.trigger('click');
    expect(calls).toEqual([]);
    await fill(page, { organization: 'example' });
    await make.trigger('click');
    await flushPromises();
    expect(calls).toEqual([{ method: 'POST', path: '/api/devops/open', body: { tokensOf: 'example' } }]);
  });

  it('changes the project with the token Warden has, or not at all', async () => {
    const { page, calls } = setup(CONNECTED);
    await page.get('[data-devops-change]').trigger('click');
    await fill(page, { project: 'Other' });
    await page
      .findAll('button')
      .find((b) => b.text() === 'Cancel')!
      .trigger('click');
    await flushPromises();
    expect(calls).toEqual([]);
    expect(document.activeElement).toBe(page.get('[data-devops-change]').element);
    await page.get('[data-devops-change]').trigger('click');
    await fill(page, { project: 'Other' });
    await page.get('form').trigger('submit');
    await flushPromises();
    expect(calls[0]!.body).toEqual({ organization: 'example', project: 'Other' });
  });

  it('says in amber that the token no longer works, and takes another', async () => {
    const { page } = setup({
      ...CONNECTED,
      problem: { kind: 'token', message: 'DevOps does not take the token.' },
    });
    expect(page.get('[data-devops-problem]').classes()).toContain('text-attn');
    const change = page.get('[data-devops-change]');
    expect(change.text()).toBe('Use another token');
    await change.trigger('click');
    await flushPromises();
    expect(document.activeElement).toBe(page.get('#devops-token').element);
  });

  it('says that another organisation starts the counted time over, and only another', async () => {
    const { page } = setup(CONNECTED);
    await page.get('[data-devops-change]').trigger('click');
    const said = async (organization: string) => {
      await fill(page, { organization });
      return page.get('[data-devops-another]').text();
    };
    expect(await said(' Example ')).toBe('');
    expect(await said('')).toBe('');
    expect(page.text()).toContain('Leave it empty');
    expect(await said('other')).toBe('Changing it starts the time counted on your items over.');
    // The token Warden has is the other one's.
    expect(page.text()).not.toContain('Leave it empty');
  });

  it('forgets a refusal once the change is cancelled', async () => {
    const { page } = setup(CONNECTED, () => ({ status: 409, error: 'DevOps does not take the token.' }));
    await page.get('[data-devops-change]').trigger('click');
    await page.get('form').trigger('submit');
    await flushPromises();
    expect(page.find('[data-devops-error]').exists()).toBe(true);
    await page
      .findAll('button')
      .find((b) => b.text() === 'Cancel')!
      .trigger('click');
    store.state!.devops = null;
    await flushPromises();
    expect(page.find('#devops-token').exists()).toBe(true);
    expect(page.find('[data-devops-error]').exists()).toBe(false);
  });

  it('asks before it disconnects', async () => {
    const { page, calls } = setup(CONNECTED, () => ({ ...store.state!, devops: null }));
    const dialog = () => document.querySelector<HTMLElement>('[role=dialog]');
    const press = async (label: string) => {
      [...dialog()!.querySelectorAll('button')].find((b) => b.textContent?.trim() === label)!.click();
      await flushPromises();
    };
    await page.get('[data-devops-leave]').trigger('click');
    await flushPromises();
    expect(dialog()!.textContent).toContain('the token and the time it counted on your items');
    await press('Cancel');
    expect(calls).toEqual([]);
    await page.get('[data-devops-leave]').trigger('click');
    await flushPromises();
    dialog()!
      .querySelector('form')!
      .dispatchEvent(new Event('submit', { cancelable: true }));
    await flushPromises();
    expect(calls).toEqual([{ method: 'DELETE', path: '/api/devops', body: undefined }]);
    expect(page.find('#devops-organization').exists()).toBe(true);
  });
});
