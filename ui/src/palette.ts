// The accent colours the user picks from. Their values are tokens (styles/tokens.css); this is what each is called and
// which class draws it.
import type { Accent } from './api';

export const ACCENTS: { value: Accent; label: string; swatch: string }[] = [
  { value: 'blue', label: 'Blue', swatch: 'text-swatch-blue' },
  { value: 'teal', label: 'Teal', swatch: 'text-swatch-teal' },
  { value: 'orange', label: 'Orange', swatch: 'text-swatch-orange' },
  { value: 'rose', label: 'Rose', swatch: 'text-swatch-rose' },
  { value: 'graphite', label: 'Graphite', swatch: 'text-swatch-graphite' },
];
