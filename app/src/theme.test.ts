// SPDX-License-Identifier: Apache-2.0

// The colours of the theme, COMPUTED from the file the page reads
// (`theme.css`, as text): the figures its comments quote are not a
// promise somebody kept by hand. The threads of the map and the strokes
// of its islands are seen on the wash — 3 : 1 at least, in both themes
// (WCAG 1.4.11, non-text contrast) — and the fills of the seven types
// are apart from the wash and from one another (the distance of OKLab:
// the one a screen shows).

import { expect, it } from 'vitest';
import css from './theme.css?raw';

type RGB = [number, number, number];

/** The variables written as a pair, light first — the way the theme writes every colour that changes with the scheme. A comment is not read: the figures it quotes are checked against the file, never taken from it. */
function pairs(sheet: string): Map<string, [string, string]> {
  const found = new Map<string, [string, string]>();
  for (const [, name, light, dark] of sheet.replace(/\/\*[\s\S]*?\*\//g, '').matchAll(
    /(--[\w-]+):\s*light-dark\(\s*(#[0-9a-fA-F]{6})\s*,\s*(#[0-9a-fA-F]{6})\s*\)/g,
  )) {
    found.set(name!, [light!, dark!]);
  }
  return found;
}

const channels = (hex: string): RGB => [1, 3, 5].map((at) => parseInt(hex.slice(at, at + 2), 16)) as RGB;

/** A channel decoded as the eye sees it: the transfer function of sRGB undone. */
const shown = (value: number): number => {
  const s = value / 255;
  return s <= 0.04045 ? s / 12.92 : ((s + 0.055) / 1.055) ** 2.4;
};

/** WCAG 2.x relative luminance. */
function luminance(hex: string): number {
  const [r, g, b] = channels(hex).map(shown) as RGB;
  return 0.2126 * r + 0.7152 * g + 0.0722 * b;
}

/** WCAG 2.x contrast ratio: 1 : 1 for two equal colours, 21 : 1 for black on white. */
function contrast(a: string, b: string): number {
  return (Math.max(luminance(a), luminance(b)) + 0.05) / (Math.min(luminance(a), luminance(b)) + 0.05);
}

/** OKLab: a colour where the distance between two is the one the eye reads. */
function lab(hex: string): RGB {
  const [r, g, b] = channels(hex).map(shown) as RGB;
  const l = Math.cbrt(0.4122214708 * r + 0.5363325363 * g + 0.0514459929 * b);
  const m = Math.cbrt(0.2119034982 * r + 0.6806995451 * g + 0.1073969566 * b);
  const s = Math.cbrt(0.0883024619 * r + 0.2817188376 * g + 0.6299787005 * b);
  return [
    0.2104542553 * l + 0.793617785 * m - 0.0040720468 * s,
    1.9779984951 * l - 2.428592205 * m + 0.4505937099 * s,
    0.0259040371 * l + 0.7827717662 * m - 0.808675766 * s,
  ];
}

/** How far apart two colours are, in OKLab. */
function apart(a: string, b: string): number {
  const one = lab(a);
  const other = lab(b);
  return Math.hypot(one[0] - other[0], one[1] - other[1], one[2] - other[2]);
}

const theme = pairs(css);
const TYPES = ['fact', 'person', 'place', 'project', 'event', 'preference', 'note'];
const THEMES = ['light', 'dark'] as const;
type Theme = (typeof THEMES)[number];
/** The value a pair has in a theme: the first is the light one. */
const inTheme = (pair: [string, string] | undefined, theme: Theme): string => (theme === 'light' ? pair![0] : pair![1]);
/** The least two fills are apart, in the distance of OKLab: the palette's closest pairs are 0.034 in light and 0.047 in dark. */
const LEAST: Record<Theme, number> = { light: 0.03, dark: 0.04 };

it('the pairs are read from the file, not written here: the wash and the brand are among them', () => {
  expect(css.length).toBeGreaterThan(1000);
  expect(theme.size).toBeGreaterThan(10);
  expect(theme.get('--wash')).toBeTruthy();
  expect(theme.get('--blue')).toBeTruthy();
  // the reading itself: spaces around the values are nothing, and a comment is not read
  expect(pairs('/* --x: light-dark(#000000, #ffffff); */\n--y: light-dark( #101917 , #e6eae8 );')).toEqual(
    new Map([['--y', ['#101917', '#e6eae8']]]),
  );
  // and the figures are the ones the definitions give
  expect(contrast('#000000', '#ffffff')).toBeCloseTo(21, 5);
  expect(contrast('#767676', '#ffffff')).toBeCloseTo(4.54, 2);
  expect(apart('#000000', '#000000')).toBe(0);
  expect(apart('#ffffff', '#000000')).toBeCloseTo(1, 3);
});

for (const name of THEMES) {
  it(`in ${name}, the threads are seen on the wash: 3 : 1 at least`, () => {
    const wash = inTheme(theme.get('--wash'), name);
    const thread = inTheme(theme.get('--thread'), name);
    expect(contrast(thread, wash)).toBeGreaterThanOrEqual(3);
    // the mockup's thread was under it: this is what the change was for
    expect(contrast(thread, wash)).toBeGreaterThan(contrast(name === 'light' ? '#b8c4f2' : '#3d4979', wash));
  });

  it(`in ${name}, the stroke of every type is seen on the wash: 3 : 1 at least`, () => {
    const wash = inTheme(theme.get('--wash'), name);
    for (const type of TYPES) {
      const stroke = inTheme(theme.get(`--type-${type}-stroke`), name);
      expect(contrast(stroke, wash), `${name} · ${type}: ${stroke}`).toBeGreaterThanOrEqual(3);
    }
    // the tag island wears the thread's colour for its stroke: the same figure
    expect(contrast(inTheme(theme.get('--thread'), name), wash)).toBeGreaterThanOrEqual(3);
  });

  it(`in ${name}, the light of every tag is seen on the wash: 4 : 1 at least`, () => {
    const wash = inTheme(theme.get('--wash'), name);
    for (const hue of [1, 2, 3, 4, 5, 6]) {
      const light = inTheme(theme.get(`--hue-${hue}`), name);
      expect(contrast(light, wash), `${name} · hue ${hue}: ${light}`).toBeGreaterThanOrEqual(4);
    }
  });

  it(`in ${name}, every fill is apart from the wash, and the seven from one another`, () => {
    const wash = inTheme(theme.get('--wash'), name);
    const fills = TYPES.map((type) => [type, inTheme(theme.get(`--type-${type}`), name)] as const);
    for (const [type, fill] of fills) {
      expect(apart(fill, wash), `${name} · ${type} on the wash`).toBeGreaterThanOrEqual(LEAST[name]);
    }
    for (const [atType, fill] of fills) {
      for (const [other, colour] of fills) {
        if (other <= atType) continue;
        expect(apart(fill, colour), `${name} · ${atType} / ${other}`).toBeGreaterThanOrEqual(LEAST[name]);
      }
    }
    // and the tag island's tint is a fill too: apart from every type — the person's blue the least, its own family
    const island = inTheme(theme.get('--island'), name);
    for (const [type, fill] of fills) {
      expect(apart(fill, island), `${name} · ${type} / the tag islands`).toBeGreaterThanOrEqual(0.02);
    }
  });
}

it('the stroke of a person is the blue of the brand, as the design gives it', () => {
  expect(theme.get('--type-person-stroke')).toEqual(theme.get('--blue'));
});

/** What stands between the braces of a rule of the stylesheet, its comments left out — the first rule of that selector. */
function declared(sheet: string, selector: string): string | undefined {
  const escaped = selector.replace(/[.*+?^${}()|[\]\\]/g, '\\$&');
  return sheet
    .replace(/\/\*[\s\S]*?\*\//g, '')
    .match(new RegExp(`${escaped}\\s*\\{([^}]*)\\}`))?.[1];
}

it('a select is as wide as its longest word, and never past its field: no value is cut', () => {
  // a select sizes to its longest option; a cap in pixels cut the one selected — «Proponi — ogni
  // proposta aspe», «Propose — every proposal wai» — in both languages
  const select = declared(css, '.field select');
  expect(select).toMatch(/\bwidth:\s*max-content\b/);
  expect(select).toMatch(/\bmax-width:\s*100%/);
  expect(select).not.toMatch(/\dpx/);
});

it('a tab shows where the focus is: a ring of the accent, drawn inside the control', () => {
  // the segmented control has a hairline of its own: the ring is drawn inside it, where nothing cuts it
  const focus = declared(css, '.tabs a:focus-visible');
  expect(focus).toMatch(/\boutline:\s*2px solid var\(--blue\)/);
  expect(focus).toMatch(/\boutline-offset:\s*-2px/);
});
