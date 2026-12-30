import { mount } from '@vue/test-utils';
import { describe, expect, it, vi } from 'vitest';
import WSplitter from './WSplitter.vue';

const splitter = () => {
  const bounds = { now: 500, min: 380, max: 900 };
  const line = mount(WSplitter, { props: { label: 'Width of the list', controls: 'list', bounds: () => bounds } });
  const bar = line.get('[role=separator]');
  (bar.element as HTMLElement).setPointerCapture = vi.fn();
  return { bar, bounds, moved: () => line.emitted('move')?.map(([width]) => width) ?? [], line };
};

describe('WSplitter', () => {
  it('drags within its ends, only while it is held', async () => {
    const { bar, moved } = splitter();
    await bar.trigger('pointermove', { clientX: 900 });
    await bar.trigger('pointerdown', { button: 0, clientX: 600 });
    await bar.trigger('pointermove', { clientX: 640 });
    await bar.trigger('pointermove', { clientX: 100 });
    await bar.trigger('pointermove', { clientX: 5000 });
    await bar.trigger('lostpointercapture');
    await bar.trigger('pointermove', { clientX: 700 });
    expect(moved()).toEqual([540, 380, 900]);
  });

  it('moves with the arrows, goes to its ends, and leaves other keys alone', async () => {
    const { bar, moved, line } = splitter();
    for (const key of ['ArrowLeft', 'ArrowRight', 'Home', 'End', 'a']) await bar.trigger('keydown', { key });
    await bar.trigger('keydown', { key: 'ArrowRight', ctrlKey: true });
    expect(moved()).toEqual([476, 524, 380, 900]);
    expect(line.emitted('reset')).toBeUndefined();
    await bar.trigger('dblclick');
    await bar.trigger('keydown', { key: 'Enter' });
    expect(line.emitted('reset')).toHaveLength(2);
  });

  it('says where it stands', async () => {
    const { bar } = splitter();
    await bar.trigger('focus');
    expect(bar.attributes('aria-valuenow')).toBe('23');
  });
});
