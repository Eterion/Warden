// WCAG AA contrast check on the design tokens, in light and dark.
//
// ui/src/styles/contrast-pairs.json lists how tokens are used together: a foreground on a stack of backgrounds
// (bottom first; translucent layers are composited), and the minimum ratio: 4.5 for text, 3 for large text,
// icons, bars and control outlines. A pair may hold only for one theme with "themes": ["light"].
//
// The user picks the accent: the theme's own (blue), or a set that <html data-accent="..."> puts over it. Every pair
// that uses an accent token is checked for each accent too.

import { readFileSync } from 'node:fs';
import { join } from 'node:path';
import { contrast, over, parseColour, themeValues, type Rgba } from './lib/colour.ts';
import { ROOT } from './lib/repo.ts';

type Theme = 'light' | 'dark';

interface Pair {
  fg: string;
  bg: string[];
  min: number;
  use: string;
  themes?: Theme[];
}

type Tokens = Map<string, { light: string; dark: string }>;

export function readColourTokens(css: string): Tokens {
  const tokens: Tokens = new Map();
  for (const m of css.matchAll(/--color-([\w-]+):\s*([^;]+);/g)) {
    const [, name, value] = m;
    if (!name || !value || value.trim() === 'initial' || value.includes('currentColor')) continue;
    tokens.set(name, themeValues(value));
  }
  return tokens;
}

const ACCENT_BLOCK = /:root\[data-accent='([\w-]+)'\]\s*\{([^}]*)\}/g;

/** The theme's own tokens, without the accents' sets. */
export function readTheme(css: string): Tokens {
  return readColourTokens(css.replace(ACCENT_BLOCK, ''));
}

/** Each accent's own set of tokens, by its name. */
export function readAccents(css: string): Map<string, Tokens> {
  return new Map([...css.matchAll(ACCENT_BLOCK)].map((m) => [m[1] ?? '', readColourTokens(m[2] ?? '')]));
}

export function checkPairs(tokens: Tokens, pairs: Pair[]): { line: string; ok: boolean }[] {
  const colour = (name: string, theme: Theme): Rgba => {
    const t = tokens.get(name);
    if (!t) throw new Error(`contrast-pairs.json names an unknown token "${name}"`);
    return parseColour(t[theme]);
  };
  const results: { line: string; ok: boolean }[] = [];
  for (const pair of pairs) {
    for (const theme of pair.themes ?? (['light', 'dark'] as Theme[])) {
      // Everything sits on an opaque base: the bottom layer must be opaque.
      const bg = pair.bg.map((n) => colour(n, theme)).reduce((acc, layer) => over(layer, acc));
      if (bg.a < 1) throw new Error(`background stack ${pair.bg.join(' > ')} is not opaque in ${theme}`);
      const fg = over(colour(pair.fg, theme), bg);
      const ratio = contrast(fg, bg);
      const ok = ratio >= pair.min;
      results.push({
        ok,
        line: `${ok ? 'ok  ' : 'FAIL'} ${theme.padEnd(5)} ${ratio.toFixed(2).padStart(5)} (min ${pair.min})  ${pair.fg} on ${pair.bg.join(' > ')}: ${pair.use}`,
      });
    }
  }
  return results;
}

/** Every pair in the theme's own accent, then those that an accent changes in each of the others. */
export function checkTheme(css: string, pairs: Pair[]): { line: string; ok: boolean }[] {
  const theme = readTheme(css);
  const accents = readAccents(css);
  // What any accent sets, each must: a token left out would keep blue's value (a knob is white unless said).
  const needed = [...new Set([...accents.values()].flatMap((a) => [...a.keys()]))].filter((n) => n !== 'knob');
  const results = checkPairs(theme, pairs);
  for (const [name, own] of accents) {
    const missing = needed.filter((n) => !own.has(n));
    if (missing.length) throw new Error(`the accent "${name}" does not set ${missing.join(', ')}`);
    const changed = pairs.filter((p) => [p.fg, ...p.bg].some((n) => own.has(n)));
    for (const r of checkPairs(new Map([...theme, ...own]), changed))
      results.push({ ...r, line: `${r.line} [${name}]` });
  }
  return results;
}

function main(): void {
  const css = readFileSync(join(ROOT, 'ui/src/styles/tokens.css'), 'utf8');
  const pairs = JSON.parse(readFileSync(join(ROOT, 'ui/src/styles/contrast-pairs.json'), 'utf8')) as Pair[];
  const results = checkTheme(css, pairs);
  const failed = results.filter((r) => !r.ok);
  const verbose = process.argv.includes('--verbose');
  for (const r of verbose ? results : failed) console.log(r.line);
  console.log(
    `contrast: ${results.length - failed.length} of ${results.length} token pairs meet WCAG AA (${readAccents(css).size + 1} accents, light and dark)`,
  );
  if (failed.length) process.exitCode = 1;
}

if (import.meta.main) main();
