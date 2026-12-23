import { mount } from '@vue/test-utils';
import { afterEach, describe, expect, it } from 'vitest';
import { store } from '../store';
import { state } from '../test/state';
import SkillsCard from './SkillsCard.vue';

afterEach(() => {
  store.state = null;
});

describe('SkillsCard', () => {
  it("lists the user's own skills by slash name with their line", () => {
    store.state = state([]);
    store.state.skills = [
      { name: 'take', line: 'Take a work item', description: 'Take a work item from start to end.' },
      { name: 'bare', line: '', description: '' },
    ];
    const card = mount(SkillsCard);
    expect(card.get('h2').text()).toBe('Skills 2');
    expect(card.findAll('li').map((l) => l.text())).toEqual(['/takeTake a work item', '/bare']);
  });

  it('is not there without skills', () => {
    store.state = state([]);
    expect(mount(SkillsCard).find('section').exists()).toBe(false);
  });
});
