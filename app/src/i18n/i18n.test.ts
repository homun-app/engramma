// SPDX-License-Identifier: Apache-2.0

// The strings of the app: the two languages hold the same keys and the
// same `{name}` holes, `t` interpolates, and the language follows the
// system at the first start and the person's choice from then on.

import { afterEach, describe, expect, it, vi } from 'vitest';
import en from './en.json';
import italian from './it.json';
import {
  CONFIDENCES,
  confidenceName,
  dayInWords,
  momentInWords,
  numberInWords,
  SOURCES,
  sourceName,
  t,
  tCount,
  typeGroup,
  typeName,
} from './index';
import { LANG_KEY, lang, setLang } from './lang.svelte';
import type { Key } from './index';
import { followSystem, keptLang } from './lang.svelte';

/** The `{name}` holes of a string, each once, as it spells them. */
const holes = (template: string): string[] => [...new Set(template.match(/\{(\w+)\}/g) ?? [])];

/** The seven types the app knows: the keys of their names, in the order of the design. */
const TYPES = ['fact', 'person', 'place', 'project', 'event', 'preference', 'note'];

describe('the strings of the app', () => {
  afterEach(() => {
    setLang('en');
    localStorage.clear();
  });

  it('the name of a type is in two languages, one the singular and one the plural, and follows the language', () => {
    // the seven keys are there, each with its plural — and nothing else is a type
    for (const key of TYPES) {
      expect(Object.hasOwn(en, `type.${key}`), `en · type.${key}`).toBe(true);
      expect(Object.hasOwn(en, `type.${key}.many`), `en · type.${key}.many`).toBe(true);
      expect(Object.hasOwn(italian, `type.${key}`), `it · type.${key}`).toBe(true);
      expect(Object.hasOwn(italian, `type.${key}.many`), `it · type.${key}.many`).toBe(true);
    }
    expect(Object.keys(en).filter((key) => key.startsWith('type.'))).toHaveLength(14);

    // a label, capitalised: the word of the language — and the plural, the name of a group, says it right (people, not persons)
    expect(TYPES.map((key) => typeName(key))).toEqual(['Fact', 'Person', 'Place', 'Project', 'Event', 'Preference', 'Note']);
    expect(TYPES.map((key) => typeGroup(key))).toEqual(['Facts', 'People', 'Places', 'Projects', 'Events', 'Preferences', 'Notes']);

    setLang('it');

    expect(TYPES.map((key) => typeName(key))).toEqual(['Fatto', 'Persona', 'Luogo', 'Progetto', 'Evento', 'Preferenza', 'Nota']);
    expect(TYPES.map((key) => typeGroup(key))).toEqual(['Fatti', 'Persone', 'Luoghi', 'Progetti', 'Eventi', 'Preferenze', 'Note']);
  });

  it('a type the app does not know is given back as it came: a free string from the server, never looked up among what an object inherits', () => {
    expect(typeName('recipe')).toBe('recipe');
    expect(typeGroup('recipe')).toBe('recipe');
    expect(typeName('')).toBe('');
    // nothing is inherited: `constructor` is a word like any other
    expect(typeName('constructor')).toBe('constructor');
    expect(typeName('__proto__')).toBe('__proto__');
    expect(typeName('many')).toBe('many');
    expect(typeName('fact.many')).toBe('fact.many');
    // hostile text stays the string it is
    expect(typeName('<img src=x onerror=alert(1)>')).toBe('<img src=x onerror=alert(1)>');
  });

  it('the confidence of a note is in two languages: English keeps the word of the engine, Italian says what it means', () => {
    // the three words the engine spells, each with its name in both files — and nothing else is a confidence
    expect(CONFIDENCES).toEqual(['stated', 'inferred', 'external']);
    for (const word of CONFIDENCES) {
      expect(Object.hasOwn(en, `confidence.${word}`), `en · confidence.${word}`).toBe(true);
      expect(Object.hasOwn(italian, `confidence.${word}`), `it · confidence.${word}`).toBe(true);
    }
    expect(Object.keys(en).filter((key) => key.startsWith('confidence.'))).toEqual([
      'confidence.external',
      'confidence.inferred',
      'confidence.stated',
    ]);

    // said by the person, deduced by an assistant, from a third party: the engine's own words, in English
    expect(CONFIDENCES.map((word) => confidenceName(word))).toEqual(['stated', 'inferred', 'external']);

    setLang('it');

    // and in Italian what each of them MEANS — never «inferred» on a page that is not English
    expect(CONFIDENCES.map((word) => confidenceName(word))).toEqual(['dichiarata', 'dedotta', 'esterna']);
  });

  it('a confidence the app does not know is given back as it came: a free string from the server, never looked up among what an object inherits', () => {
    expect(confidenceName('guessed')).toBe('guessed');
    expect(confidenceName('')).toBe('');
    // the engine spells its words lowercase: another spelling is another word
    expect(confidenceName('Stated')).toBe('Stated');
    expect(confidenceName('stated.many')).toBe('stated.many');
    // nothing is inherited: `constructor` is a word like any other
    expect(confidenceName('constructor')).toBe('constructor');
    expect(confidenceName('__proto__')).toBe('__proto__');
    // hostile text stays the string it is — in both languages
    setLang('it');
    expect(confidenceName('<img src=x onerror=alert(1)>')).toBe('<img src=x onerror=alert(1)>');
    expect(confidenceName('dedotta')).toBe('dedotta');
  });

  it('the source of a note is in two languages: English keeps the word of the engine, Italian says what it means', () => {
    // the two words the engine names as kinds of author, each with its name in both files — and nothing else is a source
    expect(SOURCES).toEqual(['user', 'cli']);
    for (const word of SOURCES) {
      expect(Object.hasOwn(en, `source.${word}`), `en · source.${word}`).toBe(true);
      expect(Object.hasOwn(italian, `source.${word}`), `it · source.${word}`).toBe(true);
    }
    expect(Object.keys(en).filter((key) => key.startsWith('source.'))).toEqual(['source.cli', 'source.user']);

    // a person at a keyboard, the terminal: the engine's own words, in English
    expect(SOURCES.map((word) => sourceName(word))).toEqual(['user', 'cli']);

    setLang('it');

    // and in Italian what each of them MEANS — never «Fonte: user» on a page that is not English
    expect(SOURCES.map((word) => sourceName(word))).toEqual(['persona', 'terminale']);
  });

  it('a source the app does not know is given back as it came: an identity is a name, and nothing is looked up among what an object inherits', () => {
    // identities, each stamped by a surface: a label, a person at a surface, an import — a name is never translated
    for (const identity of ['mcp:prova', 'user@app', 'user@cli', 'import:web', 'import:obsidian/appunti.md']) {
      expect(sourceName(identity), identity).toBe(identity);
    }
    // a bare word the table does not have: another word
    expect(sourceName('test')).toBe('test');
    expect(sourceName('')).toBe('');
    // the engine spells its words lowercase: another spelling is another word
    expect(sourceName('User')).toBe('User');
    expect(sourceName('user.app')).toBe('user.app');
    // nothing is inherited: `constructor` is a word like any other
    expect(sourceName('constructor')).toBe('constructor');
    expect(sourceName('__proto__')).toBe('__proto__');
    // hostile text stays the string it is — in both languages
    setLang('it');
    expect(sourceName('<img src=x onerror=alert(1)>')).toBe('<img src=x onerror=alert(1)>');
    expect(sourceName('persona')).toBe('persona');
    expect(sourceName('mcp:prova')).toBe('mcp:prova');
  });

  it('i18n_keys_match', () => {
    expect(Object.keys(italian).sort()).toEqual(Object.keys(en).sort());
    for (const [key, value] of Object.entries(en)) {
      expect(value.trim(), `en · ${key}`).not.toBe('');
      // and the holes, key by key: `t` is untyped there, so a string that
      // loses its `{name}` in a language — or gains one — is red here
      expect(holes(italian[key as Key]), `it · ${key}: the {name} holes`).toEqual(
        holes(value),
      );
    }
    for (const [key, value] of Object.entries(italian)) {
      expect(value.trim(), `it · ${key}`).not.toBe('');
    }
  });

  it('t gives the string, and fills its {name} holes', () => {
    expect(t('nav.home')).toBe('Home');
    expect(t('nav.updates.waiting', { name: 'Updates' })).toBe('Updates, a version is out');
    expect(t('notFound.body', { path: '/nowhere' })).toBe(
      'No page of the app lives at /nowhere.',
    );
  });

  it('tCount gives a count its own words in each language, and the figures of that language', () => {
    expect(tCount(0, 'home.brief.notes')).toBe('0 notes');
    expect(tCount(1, 'home.brief.notes')).toBe('1 note');
    expect(tCount(2000, 'home.brief.notes')).toBe('2,000 notes');
    expect(tCount(3, 'home.proposals')).toBe('3 proposals wait for you');

    // the same count, in Italian: its plural is its own, and its figures
    // are too — the thousands are parted by a point, from five digits on
    setLang('it');

    expect(tCount(1, 'home.brief.notes')).toBe('1 nota');
    expect(tCount(2000, 'home.brief.notes')).toBe('2000 note');
    expect(tCount(12000, 'home.brief.notes')).toBe('12.000 note');
    expect(tCount(1, 'home.proposals')).toBe('1 proposta ti aspetta');
    expect(tCount(3, 'home.proposals')).toBe('3 proposte ti aspettano');

    // and a count may carry another: `{total}` is filled as `{n}` is, in the figures of the language
    setLang('en');
    expect(tCount(1, 'map.hint', { total: 2 })).toBe(
      '1 node to open of 2 drawn. Move with the arrow keys; Home and End go to the first and the last; Enter and Space open.',
    );
    expect(tCount(12000, 'map.hint', { total: 12000 })).toMatch(/^12,000 nodes to open of 12,000 drawn\./);

    // a key that counts is written twice, in both languages: `.one` beside `.other`
    for (const key of Object.keys(en)) {
      if (!key.endsWith('.one')) continue;
      const other = `${key.slice(0, -'.one'.length)}.other`;
      expect(Object.hasOwn(en, other), `en · ${other}`).toBe(true);
      expect(Object.hasOwn(italian, key), `it · ${key}`).toBe(true);
      expect(Object.hasOwn(italian, other), `it · ${other}`).toBe(true);
    }
  });

  it('momentInWords: a day stays a day, and an instant has its hour — in the language in use', () => {
    // a day is that very day, never an instant on another clock
    expect(momentInWords('2026-11-30')).toBe('November 30, 2026');
    expect(momentInWords('2026-11-30')).toBe(dayInWords('2026-11-30'));
    // an instant: the day and the time, in the words of the language — the hour is the clock's, and how the locale
    // joins it to the day is the locale's: neither is asserted
    expect(momentInWords('2026-12-04T12:12:00Z')).toMatch(/^December 4, 2026\b.*\d{2}:\d{2}/);
    expect(momentInWords('2026-12-04T12:12:00Z')).not.toContain('T');
    // a value that is no date is given back as it is
    expect(momentInWords('not a date')).toBe('not a date');

    setLang('it');

    expect(momentInWords('2026-11-30')).toBe('30 novembre 2026');
    expect(momentInWords('2026-12-04T12:12:00Z')).toMatch(/^4 dicembre 2026\b.*\d{2}:\d{2}/);
  });

  it('numberInWords: a number in the figures of the language in use, exact — a dot in English, a comma in Italian', () => {
    expect(numberInWords(0.8)).toBe('0.8');
    expect(numberInWords(20)).toBe('20');
    expect(numberInWords(0)).toBe('0');
    // exact: no digit is rounded away, as a count formatted for the eye would be
    expect(numberInWords(0.1234567890123)).toBe('0.1234567890123');
    expect(numberInWords(1e-7)).toBe('1e-7');

    setLang('it');

    // the engine writes a dot; the page writes it as Italian does
    expect(numberInWords(0.8)).toBe('0,8');
    expect(numberInWords(20)).toBe('20');
    expect(numberInWords(0.1234567890123)).toBe('0,1234567890123');
  });

  it('setLang changes every string at once, keeps the choice and tells the page', () => {
    expect(lang.current).toBe('en');
    expect(document.documentElement.lang).toBe('en');

    setLang('it');

    expect(lang.current).toBe('it');
    expect(t('nav.queue')).toBe('Decisioni');
    expect(t('nav.updates.waiting', { name: 'Aggiornamenti' })).toBe('Aggiornamenti, una versione è fuori');
    expect(document.documentElement.lang).toBe('it');
    expect(localStorage.getItem(LANG_KEY)).toBe('it');
  });

  it('a hole without its parameter is left as it is', () => {
    // and said on the console while the app runs in development — under
    // vitest it does: spied here, so the log stays clean and the words
    // are read once
    const warn = vi.spyOn(console, 'warn').mockImplementation(() => {});

    expect(t('nav.updates.waiting')).toBe('{name}, a version is out');
    expect(t('notFound.body', { name: 'a hole of another string' })).toBe(
      'No page of the app lives at {path}.',
    );
    // an inherited parameter is no parameter
    expect(t('nav.updates.waiting', Object.create({ name: 'inherited' }))).toBe(
      '{name}, a version is out',
    );
    // a filled hole says nothing: the three above, each once, in their order
    expect(warn.mock.calls.map(([said]) => said)).toEqual([
      't(nav.updates.waiting): no parameter for {name} — the string keeps it',
      't(notFound.body): no parameter for {path} — the string keeps it',
      't(nav.updates.waiting): no parameter for {name} — the string keeps it',
    ]);

    warn.mockRestore();
  });

  it('a kept value that is no language is no choice: the system decides', async () => {
    localStorage.setItem(LANG_KEY, 'xx');
    vi.resetModules();
    vi.stubGlobal('navigator', { language: 'it-IT' });

    const fresh = await import('./lang.svelte');

    expect(fresh.lang.current).toBe('it');
  });

  it('a storage that cannot keep the choice still lets the language change', () => {
    const setItem = vi.spyOn(Storage.prototype, 'setItem').mockImplementation(() => {
      throw new DOMException('QuotaExceededError');
    });

    expect(() => setLang('it')).not.toThrow();
    expect(lang.current).toBe('it');
    expect(document.documentElement.lang).toBe('it');

    setItem.mockRestore();
  });

  it("the language at the first start is the system's", async () => {
    // a fresh module: the language is read once, when the app starts
    vi.resetModules();
    vi.stubGlobal('navigator', { language: 'it-IT' });
    const started = await import('./lang.svelte');
    expect(started.lang.current).toBe('it');

    // a system in another language gets English
    vi.resetModules();
    vi.stubGlobal('navigator', { language: 'fr-FR' });
    const french = await import('./lang.svelte');
    expect(french.lang.current).toBe('en');

    // and the choice the person kept wins over the system
    localStorage.setItem(LANG_KEY, 'en');
    vi.resetModules();
    vi.stubGlobal('navigator', { language: 'it-IT' });
    const kept = await import('./lang.svelte');
    expect(kept.lang.current).toBe('en');
  });

  it('the language follows the system again when the person asks: the choice kept is forgotten', () => {
    // nothing kept: the language is the system's — and what is kept says which one was chosen
    localStorage.removeItem(LANG_KEY);
    expect(keptLang()).toBeNull();
    setLang('it');
    expect(keptLang()).toBe('it');

    // the person asks for the system again (Impostazioni, Aspetto)
    followSystem();

    expect(lang.current).toBe('en');
    expect(keptLang()).toBeNull();
    expect(localStorage.getItem(LANG_KEY)).toBeNull();
    expect(document.documentElement.lang).toBe('en');
    expect(t('nav.queue')).toBe('Decisions');
  });

  it('a storage that cannot be read still tells no choice: the system decides', () => {
    const getItem = vi.spyOn(Storage.prototype, 'getItem').mockImplementation(() => {
      throw new DOMException('SecurityError');
    });

    expect(keptLang()).toBeNull();

    getItem.mockRestore();
  });
});
