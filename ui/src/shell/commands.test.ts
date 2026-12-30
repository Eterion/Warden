import { effectScope } from 'vue';
import { describe, expect, it } from 'vitest';
import { fit, found, offerCommands, offered, wordsOf, type Command } from './commands';

const command = (name: string, over: Partial<Command> = {}): Command => ({ key: name, name, run: () => {}, ...over });

describe('what Ctrl+K finds', () => {
  it('fits every word, the start of a name or number best, without case and accents', () => {
    const bill = command('The bill is wrong', { words: '4110 Bug Active Ada Berg' });
    const at = (text: string) => fit(bill, wordsOf(text));
    expect([at('the'), at('bill'), at('rong'), at('berg'), at('4110')]).toEqual([4, 3, 2, 1, 4]);
    expect(at('bill ada')).toBe(4);
    expect(at('bill tess')).toBe(0);
    expect(fit(command('Crème brûlée'), wordsOf('CREME BRULEE'))).toBeGreaterThan(0);
  });

  it('puts the group with the best first, and at most so many of each', () => {
    const groups = [
      { name: 'Work items', commands: [command('Show the news'), command('Old newspaper')], most: 1 },
      { name: 'Chats', commands: [command('Nothing')], most: 5 },
      { name: 'Go to', commands: [command('News')], most: 5 },
    ];
    expect(found(groups, ['news']).map((g) => [g.name, g.commands.map((c) => c.name)])).toEqual([
      ['Go to', ['News']],
      ['Work items', ['Show the news']],
    ]);
  });

  it("has a page's actions only while the page is there", () => {
    const page = effectScope();
    page.run(() => offerCommands(() => [command('Search this list')]));
    expect(offered.value.map((c) => c.name)).toEqual(['Search this list']);
    page.stop();
    expect(offered.value).toEqual([]);
  });
});
