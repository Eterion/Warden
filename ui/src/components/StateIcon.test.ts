import { mount } from '@vue/test-utils';
import { afterEach, describe, expect, it, vi } from 'vitest';
import StateIcon from './StateIcon.vue';

afterEach(() => {
  vi.restoreAllMocks();
  delete (Element.prototype as Partial<Element>).getAnimations;
});

describe('StateIcon', () => {
  it('shows done as a dash in the muted colour, not a check or a flag', () => {
    const svg = mount(StateIcon, { props: { state: 'done' } }).get('svg');
    expect(svg.classes()).toContain('lucide-minus');
    expect(svg.classes()).not.toContain('lucide-flag');
    expect(svg.classes()).not.toContain('lucide-check');
    expect(svg.classes()).not.toContain('lucide-circle-check');
    expect(svg.classes()).toContain('text-icon-faded');
    expect(svg.classes()).toContain('size-4');
    expect(svg.attributes('aria-hidden')).toBe('true');
  });

  it('shows done at the small size too', () => {
    const svg = mount(StateIcon, { props: { state: 'done', size: 'sm' } }).get('svg');
    expect(svg.classes()).toContain('lucide-minus');
    expect(svg.classes()).toContain('text-icon-faded');
    expect(svg.classes()).toContain('size-3.25');
  });

  it('shows a state that is not known as a ghost in the muted colour, not a dashed circle', () => {
    const svg = mount(StateIcon, { props: { state: 'unknown' } }).get('svg');
    expect(svg.classes()).toContain('lucide-ghost');
    expect(svg.classes()).not.toContain('lucide-circle-dashed');
    expect(svg.classes()).toContain('text-icon-faded');
    expect(svg.classes()).not.toContain('text-icon');
    expect(svg.classes()).toContain('size-4');
    expect(svg.attributes('aria-hidden')).toBe('true');
  });

  it('shows a state that is not known at the small size too', () => {
    const svg = mount(StateIcon, { props: { state: 'unknown', size: 'sm' } }).get('svg');
    expect(svg.classes()).toContain('lucide-ghost');
    expect(svg.classes()).toContain('text-icon-faded');
    expect(svg.classes()).toContain('size-3.25');
  });

  it('draws working as a still thin ring with the darker arc turning on it, only the arc on the shared clock', () => {
    // Record which elements v-sync-spin puts on the shared clock.
    const synced: Element[] = [];
    Element.prototype.getAnimations = function (this: Element) {
      synced.push(this);
      return [];
    };
    const wrapper = mount(StateIcon, { props: { state: 'working', size: 'sm' } });
    const ring = wrapper.get('span');
    expect(ring.attributes('aria-hidden')).toBe('true');
    expect(ring.classes()).toContain('size-3.25');

    const [track, arc] = wrapper.findAll('svg');
    expect(track!.attributes('data-ring-track')).toBeDefined();
    expect(track!.classes()).toEqual(expect.arrayContaining(['lucide-circle', 'scale-90', 'text-track-win']));
    expect(track!.classes()).not.toContain('animate-spin-slow');
    expect(arc!.classes()).toEqual(expect.arrayContaining(['lucide-loader-circle', 'text-icon']));
    expect(arc!.classes()).not.toContain('animate-spin-slow');
    const spinner = wrapper.get('span.animate-spin-slow');
    expect(arc!.element.parentElement).toBe(spinner.element);
    // The track's line stays thinner than the arc's, even before its 90% scale.
    expect(Number(track!.attributes('stroke-width'))).toBeLessThan(Number(arc!.attributes('stroke-width')));

    expect(synced).toEqual([spinner.element]);
  });

  it('draws working still, the same ring and arc not turning, when asked to', () => {
    const wrapper = mount(StateIcon, { props: { state: 'working', size: 'sm', still: true } });
    expect(wrapper.findAll('svg').map((s) => s.classes().find((c) => c.startsWith('lucide-')))).toEqual([
      'lucide-circle',
      'lucide-loader-circle',
    ]);
    expect(wrapper.findAll('.animate-spin-slow')).toHaveLength(0);
  });
});
