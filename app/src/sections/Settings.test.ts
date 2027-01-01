// SPDX-License-Identifier: Apache-2.0

// Impostazioni — the Settings —, as a person meets them, through the
// frame and the one fake server. Four parts, each read only when the
// server serves the page. The POLICY: a form on the six fields, signed
// user@app — said; Save sends only the fields that changed, `null` for one
// left empty; the way is closed while nothing changed, while the write is
// in flight and while the reading that follows it is on its way; the two
// number fields are text — a comma is the dot, and the field writes the
// reading in the figures of the language —, and a number that is no
// number is refused in the page's words, never the browser's; the
// server's warnings and refusals are shown under the form, its words in
// English; after a save the policy is read again. The REVIEWERS: name and
// kind, a sentence on what each kind is — and nothing more, for the API
// gives nothing more: a reviewer called «demo» is not guessed to be one.
// The MODELS: read-only, with the commands of the CLI. The APPEARANCE:
// the language and the theme, chosen among the system's and their own,
// kept in `localStorage`, the theme worn by <html>. A read that fails
// offers «Try again».

import { cleanup, fireEvent, render, screen, waitFor, within } from '@testing-library/svelte';
import { afterEach, describe, expect, it, vi } from 'vitest';
import App from '../App.svelte';
import { api } from '../api/client';
import { cellPath } from '../api/cell';
import { apiPath, paths } from '../api/paths';
import type { components } from '../api/schema';
import { setLang } from '../i18n';
import { HOSTILE, MODELS, POLICY, REVIEWERS } from '../lib/fixtures';
import { router } from '../router.svelte';
import { session } from '../session.svelte';
import { CAPABILITIES, comeIn, memory, REFUSALS, refusal, refused, stubServer } from '../test/server';
import { setTheme } from '../theme.svelte';

type PolicyShowOut = components['schemas']['PolicyShowOut'];
type PolicyPutOut = components['schemas']['PolicyPutOut'];

/** The addresses of the three reads of the page. */
const POLICY_PATH = (): string => cellPath(paths.policy);
const REVIEWERS_PATH = (): string => apiPath(paths.reviewers);
const MODELS_PATH = (): string => apiPath(paths.models);

/** How many times an address was asked, with a method when it is said. */
function times(server: ReturnType<typeof stubServer>, address: string, method?: string): number {
  return server.fetch.mock.calls.filter(([asked, init]) => asked === address && (method === undefined || init?.method === method)).length;
}

/** The body of the last write to an address — with a method when it is said —, read as the server reads it. */
function sent(server: ReturnType<typeof stubServer>, address: string, method?: string): unknown {
  const [, init] = server.fetch.mock.calls.filter(([asked, init]) => asked === address && (method === undefined || init?.method === method)).at(-1) ?? [];
  return typeof init?.body === 'string' ? JSON.parse(init.body) : undefined;
}

/** A part of the page, by the words of its heading. */
function part(name: string): ReturnType<typeof within> {
  return within(screen.getByRole('region', { name }));
}

/** A server that reads and writes the policy: GET answers `reading()`, PUT answers the body it was sent, with `warnings()`. */
function policyServer(reading: () => PolicyShowOut, warnings: () => string[] = () => []) {
  return stubServer([
    [
      POLICY_PATH(),
      (call: { method: string; body: unknown }): PolicyShowOut | PolicyPutOut =>
        call.method === 'PUT' ? { policy: call.body as PolicyPutOut['policy'], warnings: warnings() } : reading(),
    ],
    ...memory(),
  ]);
}

describe('Settings', () => {
  afterEach(() => {
    cleanup();
    session.state = 'loading';
    session.capabilities = null;
    session.error = null;
    router.go('/');
    setLang('en');
    setTheme('system');
    // nothing kept: the language and the theme follow the system again
    localStorage.clear();
    document.documentElement.removeAttribute('data-theme');
  });

  it('only checks OCR on request and offers repair without downloading on its own', async () => {
    comeIn();
    const path = apiPath(paths.ocr);
    const server = stubServer([
      [path, { mode: 'browser', core: true, ita: false, eng: true, managed: true,
        native_languages: false, tesseract: false, poppler: false, threads: 2, pressure: true }],
      ...memory(),
    ]);
    await api.start();
    router.go('/settings');
    render(App);
    const verify = await screen.findByRole('button', { name: 'Check components and resources' });
    expect(times(server, path)).toBe(0);
    await fireEvent.click(verify);
    expect(await screen.findByText(/Memory pressure detected/)).toBeTruthy();
    expect(screen.getByRole('button', { name: 'Repair and enable Fast' })).toBeTruthy();
    expect((screen.getByRole('button', { name: 'Download and enable Latin' }) as HTMLButtonElement).disabled).toBe(true);
    expect(sent(server, path)).toEqual({ action: 'verify' });
    expect(times(server, path)).toBe(1);
  });

  it('the memory is exported in two steps: the file is made, then saved through a link good once', async () => {
    comeIn();
    const path = apiPath(paths.transferExport);
    const server = stubServer([
      [path, { file: 'engramma-2027-01-01.engramma', bytes: 12_300_000, missing_originals: 1,
        cells: [{ name: 'studio', kind: 'memory', count: 3, place: null }, { name: 'docs', kind: 'documents', count: 1, place: null }] }],
      ...memory(),
    ]);
    await api.start();
    router.go('/settings');
    render(App);
    await fireEvent.click(await screen.findByRole('button', { name: 'Export the memory' }));
    const link = (await screen.findByRole('link', { name: 'Save the file (12.3 MB)' })) as HTMLAnchorElement;
    expect(link.getAttribute('href')).toBe(apiPath(paths.transferFile));
    expect(link.getAttribute('download')).toBe('engramma-2027-01-01.engramma');
    expect(part('Move the memory').getByText(/1 original file is not on this computer/)).toBeTruthy();
    expect(times(server, path, 'POST')).toBe(1);
    link.addEventListener('click', (event) => event.preventDefault());
    await fireEvent.click(link);
    expect(await screen.findByText(/The browser is saving the file/)).toBeTruthy();
    expect(screen.queryByRole('link', { name: /Save the file/ })).toBeNull();
  });

  it('an import says what the file holds and waits for a word; a memory in the way leaves nothing to press', async () => {
    comeIn();
    const look = apiPath(paths.transferImport);
    const apply = apiPath(paths.transferApply);
    let place = 'taken';
    const server = stubServer([
      [look, () => ({ made_at: '2027-01-01T10:00:00Z', device: 'Old Mac', ready: place === 'free',
        cells: [{ name: 'studio', kind: 'memory', count: 3, place }] })],
      [apply, { cells: [{ name: 'studio', kind: 'memory', count: 3, place: null }] }],
      ...memory(),
    ]);
    await api.start();
    router.go('/settings');
    render(App);
    const input = await screen.findByLabelText('Choose the file', { selector: 'input' });
    const file = new File(['x'], 'engramma.engramma');
    await fireEvent.change(input, { target: { files: [file] } });
    expect((await screen.findByText(/Not empty here: studio/)).getAttribute('role')).toBe('alert');
    expect(screen.queryByRole('button', { name: 'Import this memory' })).toBeNull();

    place = 'free';
    await fireEvent.change(input, { target: { files: [file] } });
    const word = await screen.findByRole('button', { name: 'Import this memory' });
    expect(screen.getByText(/From Old Mac/)).toBeTruthy();
    expect(times(server, apply)).toBe(0);
    await fireEvent.click(word);
    expect(await screen.findByText(/The memory is here/)).toBeTruthy();
    expect(times(server, apply, 'POST')).toBe(1);
    expect(screen.queryByRole('button', { name: 'Import this memory' })).toBeNull();
  });

  it('language_switch_persists', async () => {
    comeIn();
    stubServer(memory());
    router.go('/settings');
    const first = render(App);
    await screen.findByRole('heading', { name: 'Appearance' });
    expect(screen.getByRole('heading', { level: 1 }).textContent).toBe('Settings');

    // Italiano: every string changes at once, with no reload, and the choice is kept
    await fireEvent.change(screen.getByRole('combobox', { name: 'Language' }), { target: { value: 'it' } });
    expect(screen.getByRole('heading', { level: 1 }).textContent).toBe('Impostazioni');
    expect(screen.getByRole('heading', { name: 'Aspetto' })).toBeTruthy();
    expect(screen.getByRole('heading', { name: 'Politica' })).toBeTruthy();
    expect(document.documentElement.lang).toBe('it');
    expect(localStorage.getItem('engramma.lang')).toBe('it');
    first.unmount();

    // a new mount: still Italian — the choice was read again where it was kept
    render(App);
    expect(await screen.findByRole('heading', { level: 1 }).then((heading) => heading.textContent)).toBe('Impostazioni');
    expect((screen.getByRole('combobox', { name: 'Lingua' }) as HTMLSelectElement).value).toBe('it');

    // the system again: the choice kept is forgotten — and the system of the tests speaks English
    await fireEvent.change(screen.getByRole('combobox', { name: 'Lingua' }), { target: { value: 'system' } });
    expect(await screen.findByRole('heading', { level: 1 }).then((heading) => heading.textContent)).toBe('Settings');
    expect(localStorage.getItem('engramma.lang')).toBeNull();
    expect(document.documentElement.lang).toBe('en');
    expect((screen.getByRole('combobox', { name: 'Language' }) as HTMLSelectElement).value).toBe('system');
  });

  it('the theme choice is applied to <html> at once, and kept across a new mount', async () => {
    comeIn();
    stubServer(memory());
    router.go('/settings');
    const first = render(App);
    await screen.findByRole('heading', { name: 'Appearance' });

    // nothing chosen: no attribute on <html> — the system's preference decides
    const worn = (): string | null => document.documentElement.getAttribute('data-theme');
    expect(worn()).toBeNull();
    expect((screen.getByRole('combobox', { name: 'Theme' }) as HTMLSelectElement).value).toBe('system');

    await fireEvent.change(screen.getByRole('combobox', { name: 'Theme' }), { target: { value: 'dark' } });
    expect(worn()).toBe('dark');
    expect(localStorage.getItem('engramma.theme')).toBe('dark');
    first.unmount();

    // a new mount: the choice was kept, and worn again as the page loads
    render(App);
    expect(await screen.findByRole('combobox', { name: 'Theme' }).then((box) => (box as HTMLSelectElement).value)).toBe('dark');
    expect(worn()).toBe('dark');

    await fireEvent.change(screen.getByRole('combobox', { name: 'Theme' }), { target: { value: 'light' } });
    expect(worn()).toBe('light');
    expect(localStorage.getItem('engramma.theme')).toBe('light');

    // the system again: the attribute goes
    await fireEvent.change(screen.getByRole('combobox', { name: 'Theme' }), { target: { value: 'system' } });
    expect(worn()).toBeNull();
    expect(localStorage.getItem('engramma.theme')).toBe('system');
  });

  it('the policy form: Save sends only the changed fields, and null for a field left empty', async () => {
    let reading = POLICY;
    comeIn();
    const server = policyServer(() => reading);
    await api.start();
    router.go('/settings');
    render(App);
    await screen.findByRole('form', { name: 'Policy' });
    const policy = part('Policy');
    const save = policy.getByRole('button', { name: 'Save' }) as HTMLButtonElement;

    // the six fields, as the engine reads them — the two numbers as a text, in the figures of the page's language
    expect((policy.getByRole('combobox', { name: 'Proposals' }) as HTMLSelectElement).value).toBe('off');
    expect((policy.getByRole('textbox', { name: 'Reviewer of the automatic path' }) as HTMLInputElement).value).toBe('');
    expect((policy.getByRole('textbox', { name: 'Minimum confidence of the reviewer' }) as HTMLInputElement).value).toBe('0.8');
    expect((policy.getByRole('checkbox', { name: 'Fact' }) as HTMLInputElement).checked).toBe(false);
    expect((policy.getByRole('combobox', { name: 'An automatic correction may close' }) as HTMLSelectElement).value).toBe('none');
    expect((policy.getByRole('textbox', { name: 'Automatic decisions an hour at most' }) as HTMLInputElement).value).toBe('20');

    // nothing changed: the way is closed
    expect(save.disabled).toBe(true);

    // two fields changed: two go — and nothing else
    await fireEvent.change(policy.getByRole('combobox', { name: 'Proposals' }), { target: { value: 'auto' } });
    await fireEvent.input(policy.getByRole('textbox', { name: 'Reviewer of the automatic path' }), { target: { value: 'local' } });
    expect(save.disabled).toBe(false);
    // the reading the engine will give once they are written
    reading = { ...POLICY, set: true, policy: { ...POLICY.policy, write: 'auto', reviewer: 'local' } };
    await fireEvent.click(save);
    await waitFor(() => expect(times(server, POLICY_PATH(), 'PUT')).toBe(1));
    expect(server.fetch.mock.calls.find(([asked, init]) => asked === POLICY_PATH() && init?.method === 'PUT')?.[1]?.method).toBe('PUT');
    expect(sent(server, POLICY_PATH())).toEqual({ write: 'auto', reviewer: 'local' });

    // the policy is read again, and the form shows what the engine reads now: nothing is left to save
    await waitFor(() => expect(times(server, POLICY_PATH(), 'GET')).toBe(2));
    await waitFor(() =>
      expect((policy.getByRole('textbox', { name: 'Reviewer of the automatic path' }) as HTMLInputElement).value).toBe('local'),
    );
    await waitFor(() => expect(save.disabled).toBe(true));

    // a field left empty is null: it takes the field away, back to the default
    await fireEvent.input(policy.getByRole('textbox', { name: 'Reviewer of the automatic path' }), { target: { value: '' } });
    expect(save.disabled).toBe(false);
    await fireEvent.click(save);
    await waitFor(() => expect(times(server, POLICY_PATH(), 'PUT')).toBe(2));
    expect(sent(server, POLICY_PATH())).toEqual({ reviewer: null });
  });

  it('a number field is text: typed into and emptied, it sends null — the field goes away, back to the default', async () => {
    // the engine, as the saves move it: a field written null is one the reading does not hold
    let reading = POLICY;
    comeIn();
    const server = policyServer(() => reading);
    await api.start();
    router.go('/settings');
    render(App);
    await screen.findByRole('form', { name: 'Policy' });
    const policy = part('Policy');
    const save = policy.getByRole('button', { name: 'Save' }) as HTMLButtonElement;
    const confidence = policy.getByRole('textbox', { name: 'Minimum confidence of the reviewer' }) as HTMLInputElement;
    const breaker = policy.getByRole('textbox', { name: 'Automatic decisions an hour at most' }) as HTMLInputElement;

    // text, and no number input of the browser: the keyboard offered is the decimal's, and the digits'
    expect(confidence.getAttribute('inputmode')).toBe('decimal');
    expect(breaker.getAttribute('inputmode')).toBe('numeric');
    expect(within(policy.getByRole('form', { name: 'Policy' })).queryByRole('spinbutton')).toBeNull();

    // typed into, then emptied: where the reading held 0.8 the field shows nothing — a change
    await fireEvent.input(confidence, { target: { value: '0.9' } });
    await fireEvent.input(confidence, { target: { value: '' } });
    expect(save.disabled).toBe(false);
    reading = { ...POLICY, set: true, policy: { ...POLICY.policy, min_confidence: null } };
    await fireEvent.click(save);
    await waitFor(() => expect(times(server, POLICY_PATH(), 'PUT')).toBe(1));
    expect(sent(server, POLICY_PATH(), 'PUT')).toEqual({ min_confidence: null });

    // the policy is read again, and the form shows what the engine reads now: the field is empty, and nothing is left to save
    await waitFor(() => expect(times(server, POLICY_PATH(), 'GET')).toBe(2));
    await waitFor(() => expect(confidence.value).toBe(''));
    await waitFor(() => expect(save.disabled).toBe(true));

    // the breaker, the same way
    await fireEvent.input(breaker, { target: { value: '' } });
    expect(save.disabled).toBe(false);
    reading = { ...reading, policy: { ...reading.policy, max_auto_per_hour: null } };
    await fireEvent.click(save);
    await waitFor(() => expect(times(server, POLICY_PATH(), 'PUT')).toBe(2));
    expect(sent(server, POLICY_PATH(), 'PUT')).toEqual({ max_auto_per_hour: null });
    await waitFor(() => expect(save.disabled).toBe(true));
    expect(times(server, POLICY_PATH(), 'PUT')).toBe(2);
  });

  it('a comma is the dot: on the Italian page the field shows «0,8», and `0,5` typed goes up the wire as 0.5', async () => {
    comeIn();
    const server = policyServer(() => POLICY);
    await api.start();
    router.go('/settings');
    render(App);
    await screen.findByRole('form', { name: 'Policy' });

    // Italiano: the reading is written as Italian writes a number — with no edit of the person's to keep
    setLang('it');
    const policy = await screen.findByRole('region', { name: 'Politica' });
    const confidence = within(policy).getByRole('textbox', { name: 'Confidenza minima del revisore' }) as HTMLInputElement;
    const breaker = within(policy).getByRole('textbox', { name: 'Decisioni automatiche al massimo in un’ora' }) as HTMLInputElement;
    const save = within(policy).getByRole('button', { name: 'Salva' }) as HTMLButtonElement;
    await waitFor(() => expect(confidence.value).toBe('0,8'));
    expect(breaker.value).toBe('20');
    expect(save.disabled).toBe(true);

    // typed with the comma: on the wire it is the engine's dot — and it is compared with the reading as a number, however it is spelled
    await fireEvent.input(confidence, { target: { value: '0,5' } });
    expect(save.disabled).toBe(false);
    await fireEvent.click(save);
    await waitFor(() => expect(times(server, POLICY_PATH(), 'PUT')).toBe(1));
    expect(sent(server, POLICY_PATH(), 'PUT')).toEqual({ min_confidence: 0.5 });

    // the page's words for a number that is no number are Italian too: a comma in a count is no decimal
    await waitFor(() => expect(times(server, POLICY_PATH(), 'GET')).toBe(2));
    await fireEvent.input(breaker, { target: { value: '2,5' } });
    expect(within(policy).getByRole('alert').textContent).toBe('Un numero intero da 0 a 4 294 967 295, solo cifre.');
    expect(save.disabled).toBe(true);
    expect(times(server, POLICY_PATH(), 'PUT')).toBe(1);
  });

  it('a number that is no number is refused in the page’s words, beside its field — never the browser’s —, and the way stays closed: nothing is asked', async () => {
    comeIn();
    const server = policyServer(() => POLICY);
    await api.start();
    router.go('/settings');
    render(App);
    await screen.findByRole('form', { name: 'Policy' });
    const policy = part('Policy');
    const form = policy.getByRole('form', { name: 'Policy' });
    const save = policy.getByRole('button', { name: 'Save' }) as HTMLButtonElement;
    const confidence = policy.getByRole('textbox', { name: 'Minimum confidence of the reviewer' }) as HTMLInputElement;
    const breaker = policy.getByRole('textbox', { name: 'Automatic decisions an hour at most' }) as HTMLInputElement;
    expect(policy.queryByRole('alert')).toBeNull();

    // 2.5 in a field of whole numbers — what the bubble of a number input refused, in the language of the BROWSER
    await fireEvent.input(breaker, { target: { value: '2.5' } });
    const said = policy.getByRole('alert');
    expect(said.textContent).toBe('A whole number from 0 to 4 294 967 295, in digits alone.');
    // the field says it is invalid, and names the words — which stand under it
    expect(breaker.getAttribute('aria-invalid')).toBe('true');
    expect(breaker.getAttribute('aria-describedby')).toBe(said.id);
    expect(breaker.compareDocumentPosition(said) & Node.DOCUMENT_POSITION_FOLLOWING).toBeTruthy();

    // the way stays closed — and nothing is asked: not by its click, nor by the form's own submission
    const askedSoFar = (): number => server.fetch.mock.calls.length;
    const before = askedSoFar();
    expect(save.disabled).toBe(true);
    await fireEvent.click(save);
    await fireEvent.submit(form);
    expect(askedSoFar()).toBe(before);
    expect(times(server, POLICY_PATH(), 'PUT')).toBe(0);

    // mended: the words go, and the way is open — 25 is a change from 20
    await fireEvent.input(breaker, { target: { value: '25' } });
    expect(policy.queryByRole('alert')).toBeNull();
    expect(breaker.getAttribute('aria-invalid')).toBe('false');
    expect(breaker.hasAttribute('aria-describedby')).toBe(false);
    expect(save.disabled).toBe(false);

    // the confidence has a range of its own, and words of its own — said the same way: the field invalid, the words named
    await fireEvent.input(confidence, { target: { value: 'high' } });
    const notANumber = policy.getByRole('alert');
    expect(notANumber.textContent).toBe('A number between 0 and 1.');
    expect(confidence.getAttribute('aria-invalid')).toBe('true');
    expect(confidence.getAttribute('aria-describedby')).toBe(notANumber.id);
    expect(policy.getAllByRole('alert')).toEqual([notANumber]);
    expect(save.disabled).toBe(true);
    await fireEvent.input(confidence, { target: { value: '1.5' } });
    expect(policy.getByRole('alert').textContent).toBe('A number between 0 and 1.');
    expect(policy.getAllByRole('alert')).toHaveLength(1);
    // both ends of the range are taken: 1 is a number of it
    await fireEvent.input(confidence, { target: { value: '1' } });
    expect(policy.queryByRole('alert')).toBeNull();
    expect(confidence.getAttribute('aria-invalid')).toBe('false');
    expect(save.disabled).toBe(false);
    expect(times(server, POLICY_PATH(), 'PUT')).toBe(0);
  });

  it('the button is disabled while a field holds one of the page’s refusals — though another field changed, and nothing goes', async () => {
    comeIn();
    const server = policyServer(() => POLICY);
    await api.start();
    router.go('/settings');
    render(App);
    await screen.findByRole('form', { name: 'Policy' });
    const policy = part('Policy');
    const form = policy.getByRole('form', { name: 'Policy' });
    const save = policy.getByRole('button', { name: 'Save' }) as HTMLButtonElement;
    const confidence = policy.getByRole('textbox', { name: 'Minimum confidence of the reviewer' }) as HTMLInputElement;

    // a field refused, and another changed: the way stays closed for all
    await fireEvent.input(confidence, { target: { value: '1.5' } });
    expect(policy.getByRole('alert').textContent).toBe('A number between 0 and 1.');
    await fireEvent.change(policy.getByRole('combobox', { name: 'Proposals' }), { target: { value: 'confirm' } });
    expect(save.disabled).toBe(true);
    expect(save.getAttribute('aria-busy')).toBe('false');
    await fireEvent.click(save);
    await fireEvent.submit(form);
    expect(times(server, POLICY_PATH(), 'PUT')).toBe(0);
    expect(sent(server, POLICY_PATH(), 'PUT')).toBeUndefined();

    // mended: both go — only what changed, and the number as a number
    await fireEvent.input(confidence, { target: { value: '0,75' } });
    expect(policy.queryByRole('alert')).toBeNull();
    expect(save.disabled).toBe(false);
    await fireEvent.click(save);
    await waitFor(() => expect(times(server, POLICY_PATH(), 'PUT')).toBe(1));
    expect(sent(server, POLICY_PATH(), 'PUT')).toEqual({ write: 'confirm', min_confidence: 0.75 });
  });

  it('the types are chosen among the seven the app knows, by their names — and a type the reading holds that the app does not know is offered too', async () => {
    comeIn();
    const server = policyServer(() => ({ ...POLICY, policy: { ...POLICY.policy, kinds: ['recipe'] } }));
    await api.start();
    router.go('/settings');
    render(App);
    await screen.findByRole('form', { name: 'Policy' });
    const policy = part('Policy');
    const save = policy.getByRole('button', { name: 'Save' }) as HTMLButtonElement;

    // the seven, named as the page names a type of one note
    for (const name of ['Fact', 'Person', 'Place', 'Project', 'Event', 'Preference', 'Note']) {
      expect(policy.getByRole('checkbox', { name })).toBeTruthy();
    }
    expect(policy.getAllByRole('checkbox')).toHaveLength(8);
    // the one the reading holds, as it came: checked, for the person to take away knowingly
    expect((policy.getByRole('checkbox', { name: 'recipe' }) as HTMLInputElement).checked).toBe(true);
    expect(policy.getByText('None chosen: every type.')).toBeTruthy();

    await fireEvent.click(policy.getByRole('checkbox', { name: 'Fact' }));
    await fireEvent.click(policy.getByRole('checkbox', { name: 'recipe' }));
    await fireEvent.click(save);
    await waitFor(() => expect(times(server, POLICY_PATH(), 'PUT')).toBe(1));
    expect(sent(server, POLICY_PATH())).toEqual({ kinds: ['fact'] });
  });

  it('the button is disabled while nothing changed, while the write is in flight, and while the reading that follows it is on its way', async () => {
    let release!: () => void;
    let releaseRead!: () => void;
    const inFlight = new Promise<void>((resolve) => {
      release = resolve;
    });
    // the reading that follows the save waits for a release of its own, as the write does
    const onItsWay = new Promise<void>((resolve) => {
      releaseRead = resolve;
    });
    let readings = 0;
    comeIn();
    const server = stubServer([
      [
        POLICY_PATH(),
        async (call: { method: string; body: unknown }) => {
          if (call.method !== 'PUT') {
            // the first reading is the page's own; the one that follows the save is held
            if (++readings > 1) await onItsWay;
            return POLICY;
          }
          await inFlight;
          return { policy: call.body as PolicyPutOut['policy'], warnings: [] };
        },
      ],
      ...memory(),
    ]);
    await api.start();
    router.go('/settings');
    render(App);
    await screen.findByRole('form', { name: 'Policy' });
    const policy = part('Policy');
    const save = policy.getByRole('button', { name: 'Save' }) as HTMLButtonElement;
    expect(save.disabled).toBe(true);

    await fireEvent.change(policy.getByRole('combobox', { name: 'An automatic correction may close' }), { target: { value: 'any' } });
    expect(save.disabled).toBe(false);
    save.focus();
    await fireEvent.click(save);

    // in flight: the way waits — a second click would send a second write
    expect(save.disabled).toBe(true);
    expect(save.getAttribute('aria-busy')).toBe('true');
    await fireEvent.click(save);
    expect(times(server, POLICY_PATH(), 'PUT')).toBe(1);

    // the write is answered, and the policy is read again: THAT reading is awaited too — while it is on its way
    // the way still waits, and a click sends no second write
    release();
    await waitFor(() => expect(times(server, POLICY_PATH(), 'GET')).toBe(2));
    expect(save.disabled).toBe(true);
    expect(save.getAttribute('aria-busy')).toBe('true');
    expect(times(server, POLICY_PATH(), 'PUT')).toBe(1);
    await fireEvent.click(save);
    expect(times(server, POLICY_PATH(), 'PUT')).toBe(1);

    // the reading lands: the form shows it — and the focus, whose button closed, goes to the heading
    releaseRead();
    await waitFor(() => expect(save.getAttribute('aria-busy')).toBe('false'));
    await waitFor(() => expect(document.activeElement).toBe(policy.getByRole('heading', { level: 2 })));
    expect(times(server, POLICY_PATH(), 'PUT')).toBe(1);
  });

  it('policy_form_shows_server_warnings', async () => {
    const warning = 'reviewer `local` is not configured in reviewers.yaml';
    comeIn();
    const server = policyServer(() => POLICY, () => [warning]);
    await api.start();
    router.go('/settings');
    render(App);
    await screen.findByRole('form', { name: 'Policy' });
    const policy = part('Policy');
    // the status is under the form, in the page before it has anything to say
    const status = policy.getByRole('status');
    expect(status.textContent).toBe('');
    expect(
      policy.getByRole('form', { name: 'Policy' }).compareDocumentPosition(status) & Node.DOCUMENT_POSITION_FOLLOWING,
    ).toBeTruthy();

    await fireEvent.input(policy.getByRole('textbox', { name: 'Reviewer of the automatic path' }), { target: { value: 'local' } });
    await fireEvent.click(policy.getByRole('button', { name: 'Save' }));

    // what the server warns is shown under the form — its English, on its own side —, after what the page says
    await waitFor(() => expect(policy.getByRole('status')).toBe(status));
    await waitFor(() => expect(status.textContent).toContain('The policy is saved.'));
    expect(within(status).getByText(warning).closest('[lang="en"]')).toBeTruthy();
    expect(within(status).queryByRole('button')).toBeNull();
    // one save: the write, and the reading that follows it
    expect(times(server, POLICY_PATH(), 'PUT')).toBe(1);
    await waitFor(() => expect(times(server, POLICY_PATH(), 'GET')).toBe(2));
  });

  it('a refusal of the policy is under the form with the engine’s words, and the form stays with what was chosen', async () => {
    comeIn();
    const server = stubServer([
      [POLICY_PATH(), (call: { method: string }) => (call.method === 'PUT' ? refusal('autoWithoutReviewer') : POLICY)],
      ...memory(),
    ]);
    await api.start();
    router.go('/settings');
    render(App);
    await screen.findByRole('form', { name: 'Policy' });
    const policy = part('Policy');
    const proposals = policy.getByRole('combobox', { name: 'Proposals' }) as HTMLSelectElement;
    const save = policy.getByRole('button', { name: 'Save' }) as HTMLButtonElement;

    // Auto with no reviewer to decide through: the engine refuses it. (What the page can refuse itself never comes here: a number that is no number of its field is refused in the page's words, and the way stays closed.)
    await fireEvent.change(proposals, { target: { value: 'auto' } });
    save.focus();
    await fireEvent.click(save);
    await waitFor(() => expect(times(server, POLICY_PATH(), 'PUT')).toBe(1));
    expect(sent(server, POLICY_PATH(), 'PUT')).toEqual({ write: 'auto' });

    // the engine's words, as they are: an alert, under the form — which stays, with what was chosen
    const said = await policy.findByRole('alert');
    expect(said.textContent).toContain('The policy could not be saved.');
    expect(within(said).getByText(REFUSALS.autoWithoutReviewer.message).closest('[lang="en"]')).toBeTruthy();
    expect(policy.getByRole('form', { name: 'Policy' }).compareDocumentPosition(said) & Node.DOCUMENT_POSITION_FOLLOWING).toBeTruthy();
    expect(proposals.value).toBe('auto');
    // its way is back once the policy has been read again — waited for the landing, not the call —, and still holds the focus
    await waitFor(() => expect(save.disabled).toBe(false));
    expect(times(server, POLICY_PATH(), 'GET')).toBe(2);
    expect(document.activeElement).toBe(save);
    expect(policy.getByRole('status').textContent).toBe('');
  });

  it('no policy was ever written: the form says the fields are the defaults — and that a save is the person’s own act', async () => {
    comeIn();
    stubServer(memory({ policy: POLICY }));
    router.go('/settings');
    const first = render(App);
    const policy = part('Policy');
    await policy.findByText('No policy was written yet: the fields show the defaults.');
    expect(policy.getByText('Saved as user@app: your own act — never a tool’s.')).toBeTruthy();
    first.unmount();

    // once one was: nothing of defaults is said
    stubServer(memory({ policy: { ...POLICY, set: true } }));
    render(App);
    await screen.findByRole('form', { name: 'Policy' });
    expect(screen.queryByText(/No policy was written yet/)).toBeNull();
  });

  it('each part is read only when the server serves it — else the part says so, and nothing is asked', async () => {
    comeIn({ ...CAPABILITIES, sections: ['memory', 'grants', 'devices', 'updates'] });
    const server = stubServer(memory());
    router.go('/settings');
    render(App);
    await screen.findByRole('heading', { name: 'Appearance' });

    // the three parts that read say they are not served; the appearance reads nothing, and is there
    expect(screen.getAllByText('This server does not answer for this part: it is not read.')).toHaveLength(3);
    for (const name of ['Policy', 'Reviewers', 'Embedding model']) {
      expect(part(name).queryByRole('form')).toBeNull();
      expect(part(name).queryByRole('list')).toBeNull();
    }
    expect(screen.queryByRole('form')).toBeNull();
    expect(screen.queryByRole('alert')).toBeNull();
    expect(server.asked).toEqual([]);
  });

  it('the reviewers: whether the file is there, each by name and kind, and a sentence on what each kind is — read-only', async () => {
    comeIn();
    stubServer(memory());
    router.go('/settings');
    render(App);
    const reviewers = part('Reviewers');
    await reviewers.findByText('The app lists them and does not change them: they are written in reviewers.yaml.');

    // one of each kind, named, and each kind said in a sentence — never a command, an address, a key
    const rows = reviewers.getAllByRole('listitem');
    expect(rows.map((row: HTMLElement) => row.querySelector('b')?.textContent)).toEqual(['local', 'cloud']);
    expect(within(rows[0]!).getByText('command').closest('[lang="en"]')).toBeTruthy();
    expect(within(rows[0]!).getByText('Command: a program of this computer reads each proposal and says whether to accept it.')).toBeTruthy();
    expect(within(rows[1]!).getByText('openai').closest('[lang="en"]')).toBeTruthy();
    expect(within(rows[1]!).getByText('OpenAI: a model reads each proposal, through the API, and says whether to accept it.')).toBeTruthy();
    expect(reviewers.queryByRole('button')).toBeNull();
    expect(reviewers.queryByRole('textbox')).toBeNull();
  });

  it('the demo reviewer is not explained: the API gives a name and a kind, and the page guesses nothing from a name', async () => {
    comeIn();
    stubServer(memory({ reviewers: { file: true, reviewers: [{ name: 'demo', kind: 'command' }, { name: 'constructor', kind: 'nobody-knows' }] } }));
    router.go('/settings');
    render(App);
    const reviewers = part('Reviewers');
    await reviewers.findByText('demo');

    // named «demo», it gets what every command reviewer gets — and no note of a demo
    const [demo, other] = reviewers.getAllByRole('listitem');
    expect(within(demo!).getByText(/Command: a program of this computer/)).toBeTruthy();
    expect(screen.queryByText(/accepts everything|recordings only|for recordings/i)).toBeNull();
    expect(reviewers.getAllByRole('listitem')).toHaveLength(2);
    // a kind the page does not know is shown as it came, and gets no sentence
    expect(within(other!).getByText('nobody-knows').closest('[lang="en"]')).toBeTruthy();
    expect(within(other!).queryByText(/: a /)).toBeNull();
  });

  it('no reviewers.yaml says so — and a file that names no reviewer says so', async () => {
    comeIn();
    stubServer(memory({ reviewers: { file: false, reviewers: [] } }));
    router.go('/settings');
    const first = render(App);
    expect(await part('Reviewers').findByText('There is no reviewers.yaml in this root: no reviewer is configured.')).toBeTruthy();
    first.unmount();

    stubServer(memory({ reviewers: { file: true, reviewers: [] } }));
    render(App);
    expect(await part('Reviewers').findByText('The file is there, but names no reviewer.')).toBeTruthy();
  });

  it('a reviewers file the engine cannot read is a failed read: the alert, the other parts whole — and «Try again» reads each part again', async () => {
    let readings = 0;
    comeIn();
    const server = stubServer([
      [
        REVIEWERS_PATH(),
        () =>
          ++readings === 1
            ? refused(400, 'BAD_REQUEST', 'reviewers.yaml: mapping values are not allowed in this context')
            : REVIEWERS,
      ],
      ...memory(),
    ]);
    router.go('/settings');
    render(App);

    // the alert — the page's words, the engine's in English —, and the policy and the models all the same
    const said = await screen.findByRole('alert');
    expect(said.textContent).toContain('Some of the settings could not be read.');
    expect(within(said).getByText('reviewers.yaml: mapping values are not allowed in this context').closest('[lang="en"]')).toBeTruthy();
    expect(screen.getByRole('form', { name: 'Policy' })).toBeTruthy();
    expect(screen.getByRole('region', { name: 'Embedding model' }).textContent).toContain('Built-in models are checked');
    expect(part('Reviewers').queryByText('The app lists them and does not change them')).toBeNull();
    expect(times(server, POLICY_PATH())).toBe(1);
    expect(times(server, REVIEWERS_PATH())).toBe(1);
    expect(times(server, MODELS_PATH())).toBe(1);

    // the focus reaches the way out, and presses it: each part is read again, and the alert goes
    const again = within(said).getByRole('button', { name: 'Try again' }) as HTMLButtonElement;
    again.focus();
    await fireEvent.click(again);
    expect(await part('Reviewers').findByText('local')).toBeTruthy();
    await waitFor(() => expect(screen.queryByRole('alert')).toBeNull());
    expect(times(server, POLICY_PATH())).toBe(2);
    expect(times(server, REVIEWERS_PATH())).toBe(2);
    expect(times(server, MODELS_PATH())).toBe(2);
    expect(document.activeElement).toBe(screen.getByRole('heading', { level: 1 }));
  });

  it('a form with edits keeps them when the parts are read again for another reason', async () => {
    let readings = 0;
    comeIn();
    const server = stubServer([
      [
        REVIEWERS_PATH(),
        () => (++readings === 1 ? refused(500, 'ENGINE', 'the reviewers could not be read') : REVIEWERS),
      ],
      ...memory(),
    ]);
    router.go('/settings');
    render(App);
    await screen.findByRole('form', { name: 'Policy' });
    const policy = part('Policy');
    await policy.findByRole('form', { name: 'Policy' });
    const reviewer = policy.getByRole('textbox', { name: 'Reviewer of the automatic path' }) as HTMLInputElement;

    // the person is editing the policy when the reviewers are tried again
    await fireEvent.input(reviewer, { target: { value: 'local' } });
    const again = within(await screen.findByRole('alert')).getByRole('button', { name: 'Try again' });
    await fireEvent.click(again);
    await waitFor(() => expect(screen.queryByRole('alert')).toBeNull());
    expect(times(server, POLICY_PATH())).toBe(2);

    // the policy was read again with the rest — and what was typed is still there
    expect(reviewer.value).toBe('local');
    expect((policy.getByRole('button', { name: 'Save' }) as HTMLButtonElement).disabled).toBe(false);
  });

  it('the models: where they are kept, each with what the server says of it, and reviewed downloads', async () => {
    comeIn();
    stubServer(memory());
    router.go('/settings');
    render(App);
    const models = part('Embedding model');
    await models.findByText('granite-embedding-311m-multilingual-r2@44399559');

    expect(models.getByText('Built-in models are checked before use. Find terminal commands in the details.')).toBeTruthy();
    expect(models.getByText('The models are kept in')).toBeTruthy();
    expect(models.getByText(MODELS.model_root).tagName).toBe('CODE');

    // the small one: on this computer, serving the memory
    const [small, big] = models.getAllByRole('listitem');
    expect(within(small!).getByText('granite-embedding-97m-multilingual-r2', { selector: 'b' })).toBeTruthy();
    expect(within(small!).getByText('granite-embedding-97m-multilingual-r2@835ad140').tagName).toBe('CODE');
    expect(within(small!).getByText('384 dimensions')).toBeTruthy();
    expect(within(small!).getByText('420.64 MB')).toBeTruthy();
    expect(within(small!).getByText('Downloaded')).toBeTruthy();
    expect(within(small!).getByText('ready').closest('[lang="en"]')).toBeTruthy();
    // downloaded: the command to use it — not the one to download it
    expect(within(small!).getByText('engramma model use granite-embedding-97m-multilingual-r2').tagName).toBe('CODE');
    expect(within(small!).queryByText(/engramma model pull/)).toBeNull();

    // the big one: never downloaded, and the memory knows nothing of it — both commands
    expect(within(big!).getByText('1.28 GB')).toBeTruthy();
    expect(within(big!).getByText('Not downloaded')).toBeTruthy();
    expect(within(big!).getByText('the memory knows nothing of it')).toBeTruthy();
    expect(within(big!).getByText('engramma model pull granite-embedding-311m-multilingual-r2')).toBeTruthy();
    expect(within(big!).getByText('engramma model use granite-embedding-311m-multilingual-r2')).toBeTruthy();
    await fireEvent.click(models.getByRole('button', {name:'Download'}));
    expect(models.getByText('Confirm download')).toBeTruthy();
    await fireEvent.click(models.getByRole('button', {name:'Cancel'}));
    expect(models.queryByText('Confirm download')).toBeNull();
    await fireEvent.click(models.getByRole('button',{name:'Use and index'}));
    expect(models.getByText('Confirm model')).toBeTruthy();
    await fireEvent.click(models.getByRole('button',{name:'Cancel'}));
  });

  it('the warnings of a folder that cannot be read are said, in the server’s words — and a binary with no model says so', async () => {
    comeIn();
    stubServer(memory({ models: { ...MODELS, models: [], warnings: ['engramma: broken-folder: permission denied'] } }));
    router.go('/settings');
    render(App);
    const models = part('Embedding model');
    expect(await models.findByText('This binary knows no model.')).toBeTruthy();
    expect(models.getByText('A folder of the models could not be read:')).toBeTruthy();
    expect(models.getByText('engramma: broken-folder: permission denied').closest('[lang="en"]')).toBeTruthy();
    // the warning alone: no model is listed
    expect(models.getAllByRole('listitem')).toHaveLength(1);
  });

  it('the names of reviewers and models are text: nothing is born from them', async () => {
    comeIn();
    stubServer(
      memory({
        reviewers: { file: true, reviewers: [{ name: HOSTILE.tag, kind: 'command' }] },
        models: {
          ...MODELS,
          models: [{ ...MODELS.models[0]!, id: HOSTILE.braces, model_id: HOSTILE.rtl }],
          warnings: [HOSTILE.tag],
        },
      }),
    );
    router.go('/settings');
    const { container } = render(App);
    await screen.findByRole('form', { name: 'Policy' });
    const alert = vi.spyOn(window, 'alert').mockImplementation(() => '');

    expect(screen.getByText(HOSTILE.tag, { selector: 'b' }).textContent).toBe(HOSTILE.tag);
    expect(screen.getByText(HOSTILE.braces, { selector: 'b' })).toBeTruthy();
    expect(screen.getByText(HOSTILE.rtl).closest('[dir="auto"]')).toBeTruthy();
    expect(screen.getByText(HOSTILE.tag, { selector: 'li' }).closest('[lang="en"]')).toBeTruthy();
    expect(alert).not.toHaveBeenCalled();
    expect(container.querySelector('img, [onerror], [src]')).toBeNull();

    alert.mockRestore();
  });

  it('a failed read of the policy shows the alert alone over its part, and «Try again» the same address again', async () => {
    let readings = 0;
    comeIn();
    const server = stubServer([
      [POLICY_PATH(), () => (++readings === 1 ? refused(500, 'ENGINE', 'the policy could not be read') : POLICY)],
      ...memory(),
    ]);
    router.go('/settings');
    render(App);

    const said = await screen.findByRole('alert');
    expect(said.textContent).toContain('Some of the settings could not be read.');
    expect(within(said).getByText('the policy could not be read').closest('[lang="en"]')).toBeTruthy();
    expect(screen.getAllByRole('alert')).toEqual([said]);
    // the policy alone: no form, and nothing of defaults — the other parts are whole
    expect(screen.queryByRole('form', { name: 'Policy' })).toBeNull();
    expect(part('Policy').queryByText(/No policy was written yet/)).toBeNull();
    expect(part('Reviewers').getByText('local')).toBeTruthy();

    const again = within(said).getByRole('button', { name: 'Try again' }) as HTMLButtonElement;
    again.focus();
    await fireEvent.click(again);
    expect(await screen.findByRole('form', { name: 'Policy' })).toBeTruthy();
    await waitFor(() => expect(screen.queryByRole('alert')).toBeNull());
    expect(times(server, POLICY_PATH())).toBe(2);
    expect(document.activeElement).toBe(screen.getByRole('heading', { level: 1 }));
  });
});
