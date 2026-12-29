import { mount } from '@vue/test-utils';
import { MemoryStick } from '@lucide/vue';
import { describe, expect, it } from 'vitest';
import WardenIcon from './WardenIcon.vue';

describe('WardenIcon', () => {
  it("is drawn as Lucide's icons are: their grid and lines, no fill, in the text's colour", () => {
    const own = mount(WardenIcon, { props: { size: 16, strokeWidth: 1.5 } }).get('svg');
    const lucide = mount(MemoryStick, { props: { size: 16, strokeWidth: 1.5 } }).get('svg');
    for (const name of [
      'width',
      'height',
      'viewBox',
      'fill',
      'stroke',
      'stroke-width',
      'stroke-linecap',
      'stroke-linejoin',
    ])
      expect(own.attributes(name)).toBe(lucide.attributes(name));
    expect(own.findAll('[fill]')).toHaveLength(0);
  });
});
