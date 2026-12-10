// SPDX-License-Identifier: Apache-2.0

// Updates, as a person meets them, through the frame and the one fake
// server: what is installed and its changelog — read through the reader
// of Markdown, a document of its own in English, its levels under the
// title of its part: one `h1` in the page —; what is out when a
// version is, with the notes of the release AS THEY ARE (they came from
// the network: Markdown and a tag are shown, never drawn), the command to
// copy, and the warning of the sync rules when the move changes them; why
// nothing is out, in the server's words, when the check is off or failed;
// and a sentence when the version is the latest. The rail's orange dot is
// on Updates when a version is out — fed by this page and by the Home —,
// and does not outlive the session. A read that fails offers «Try again».

import { cleanup, fireEvent, render, screen, waitFor, within } from '@testing-library/svelte';
import { tick } from 'svelte';
import { afterEach, describe, expect, it, vi } from 'vitest';
import App from '../App.svelte';
import { ApiError } from '../api/client';
import { apiPath, paths } from '../api/paths';
import { setLang } from '../i18n';
import { CHANGELOG, FAILED, NOTES, OFF, SYNC_CHANGE, UPDATE } from '../lib/fixtures';
import { router } from '../router.svelte';
import { session } from '../session.svelte';
import { comeIn, memory, refused, stubServer } from '../test/server';
import { waiting } from '../waiting.svelte';

/** The address of the updates — outside the memory. */
const ASKED = (): string => apiPath(paths.updates);

/** The dot: a span hidden from a reader, on an entry of the rail. */
const dot = (entry: HTMLElement): Element | null => entry.querySelector('span[aria-hidden="true"]');

describe('Updates', () => {
  afterEach(() => {
    cleanup();
    session.state = 'loading';
    session.capabilities = null;
    session.error = null;
    waiting.update = null;
    waiting.queue = null;
    router.go('/');
    setLang('en');
  });

  it('what changed in the installed version is drawn as text and structure — its own section of the changelog, a document of its own, in English, under the part’s title', async () => {
    comeIn();
    stubServer(memory({ updates: { ...SYNC_CHANGE, installed: { version: '0.7.0-beta.5', changelog: CHANGELOG } } }));
    router.go('/updates');
    render(App);
    const installed = within(await screen.findByRole('region', { name: 'What is installed' }));

    expect(screen.getByRole('heading', { level: 1 }).textContent).toBe('Updates');
    expect(installed.getByText('0.7.0-beta.5').tagName).toBe('B');
    // the changelog is an article of its own, named by the page — its title says what it is: no heading of the page's comes before it
    const changelog = installed.getByRole('article', { name: 'Its changelog' });
    expect(changelog.getAttribute('lang')).toBe('en');
    expect(installed.queryByRole('heading', { name: 'Its changelog' })).toBeNull();
    // ONE heading of the first level in the page: the title — the file's own title, its preamble and the other versions are not told
    expect(screen.getAllByRole('heading', { level: 1 }).map((heading) => heading.textContent)).toEqual(['Updates']);
    expect(changelog.textContent).not.toContain('Changelog');
    expect(changelog.textContent).not.toContain('All notable changes');
    expect(changelog.textContent).not.toContain('[Unreleased]');
    expect(changelog.textContent).not.toContain('revert --by');
    // the version's own section, drawn by the reader of Markdown
    expect(within(changelog).getAllByRole('list').length).toBeGreaterThan(1);
    expect(within(changelog).getByText('| | 0.6.20 | 0.6.21 | |---|---:|---:| | new notes | +15% | +12% |').tagName).toBe('P');
    expect(changelog.querySelector('pre code')?.textContent).toContain('$ engramma connect --status');
    expect(changelog.querySelector('hr')).toBeTruthy();
    // the text is all there: Claudio and Gaia, as the changelog writes them
    expect(changelog.textContent).toContain('reaches the assistants of Claudio and Gaia');
  });

  it('a build between releases tells what is not released yet: the version has no section, the first one is told — its levels under the part’s title', async () => {
    comeIn();
    stubServer(memory({ updates: SYNC_CHANGE }));
    router.go('/updates');
    render(App);
    const installed = within(await screen.findByRole('region', { name: 'What is installed' }));
    const changelog = installed.getByRole('article', { name: 'Its changelog' });
    expect(within(changelog).queryByRole('heading', { level: 1 })).toBeNull();
    expect(within(changelog).queryByRole('heading', { level: 2 })).toBeNull();
    expect(within(changelog).getAllByRole('heading').map((heading) => heading.textContent)).toEqual(['Added', 'Fixed']);
    expect(changelog.textContent).toContain('revert --by');
    expect(changelog.textContent).not.toContain('reaches the assistants of Claudio and Gaia');
  });

  it('release_notes_are_plain_text', async () => {
    comeIn();
    stubServer(memory({ updates: SYNC_CHANGE }));
    router.go('/updates');
    render(App);
    const out = within(await screen.findByRole('region', { name: 'What is out' }));

    // the version that is out, and the notes of the release as their author wrote them — not as Markdown
    expect(out.getByText('0.8.0 is available').tagName).toBe('P');
    const notes = out.getByText(/What's new in 0\.7\.1:/);
    expect(notes.textContent).toBe(NOTES);
    expect(notes.textContent).toContain('**the map of the memory**');
    expect(notes.textContent).toContain('<i>the sync of the devices</i>');
    // no strong, no italic, no element is born of them — in the part of what is out (the changelog of the installed version has its own)
    expect(out.queryByRole('strong')).toBeNull();
    expect(screen.getByRole('region', { name: 'What is out' }).querySelector('strong, em, i, b')).toBeNull();
    expect(out.queryByRole('list')).toBeNull();
    // the command to update is the server's
    expect(out.getByText('To update, run:')).toBeTruthy();
    expect(out.getByText('engramma self update').tagName).toBe('CODE');
  });

  it('sync_rules_warning', async () => {
    comeIn();
    stubServer(memory({ updates: SYNC_CHANGE }));
    router.go('/updates');
    const first = render(App);

    // the move changes the sync rules: every device updates together — said before the notes
    const warning = await screen.findByText(
      'This version changes the sync rules: update every device together. The others stop talking to this one until they are updated too.',
    );
    // the region of what is out: the version, the warning, the notes, the command — in this order
    const region = screen.getByRole('region', { name: 'What is out' });
    expect(Array.from(region.children).map((child) => child.tagName)).toEqual(['H2', 'P', 'P', 'H3', 'DIV', 'P']);
    expect(region.children[2]).toBe(warning);
    first.unmount();

    // a move that keeps the rules says nothing of them
    stubServer(memory({ updates: UPDATE }));
    render(App);
    expect(await screen.findByRole('region', { name: 'What is out' })).toBeTruthy();
    expect(screen.queryByText(/changes the sync rules/)).toBeNull();
  });

  it('why nothing is out: the check is off, the check failed, the version is the latest — in the server’s words, or in the page’s', async () => {
    comeIn();

    // off: by the environment — the server says by what
    stubServer(memory({ updates: OFF }));
    router.go('/updates');
    const off = render(App);
    const whyOff = within(await screen.findByRole('region', { name: 'Why nothing is out' }));
    expect(whyOff.getByText('The check for updates is off.')).toBeTruthy();
    expect(whyOff.getByText(OFF.reason!).closest('[lang="en"]')).toBeTruthy();
    expect(screen.queryByRole('region', { name: 'What is out' })).toBeNull();
    // what is installed is shown all the same
    expect(screen.getByRole('region', { name: 'What is installed' })).toBeTruthy();
    off.unmount();

    // failed: nothing was learned — the server says why
    stubServer(memory({ updates: FAILED }));
    const failed = render(App);
    const whyFailed = within(await screen.findByRole('region', { name: 'Why nothing is out' }));
    expect(whyFailed.getByText('Engramma could not learn whether a version is out.')).toBeTruthy();
    expect(whyFailed.getByText(FAILED.reason!).closest('[lang="en"]')).toBeTruthy();
    expect(screen.queryByRole('region', { name: 'What is out' })).toBeNull();
    expect(screen.queryByText('engramma self update')).toBeNull();
    failed.unmount();

    // current: the version is the latest
    stubServer(memory());
    render(App);
    const whyCurrent = within(await screen.findByRole('region', { name: 'Why nothing is out' }));
    expect(whyCurrent.getByText('0.7.0 is the latest version.')).toBeTruthy();
    expect(screen.queryByRole('region', { name: 'What is out' })).toBeNull();
  });

  it('a release with no notes says so', async () => {
    comeIn();
    stubServer(memory({ updates: { ...SYNC_CHANGE, latest: { ...SYNC_CHANGE.latest!, notes: null } } }));
    router.go('/updates');
    render(App);

    const out = within(await screen.findByRole('region', { name: 'What is out' }));
    expect(out.getByText('The release has no notes.')).toBeTruthy();
  });

  it('a hostile changelog is text: no script, no element is born from it', async () => {
    comeIn();
    stubServer(
      memory({
        updates: {
          ...SYNC_CHANGE,
          installed: { version: '0.7.0', changelog: '<script>window.alert(1)</script>\n\n# <b onclick="alert(1)">a title</b>' },
        },
      }),
    );
    router.go('/updates');
    render(App);
    await screen.findByRole('region', { name: 'What is installed' });
    const alert = vi.spyOn(window, 'alert').mockImplementation(() => '');

    // in the changelog — the document the source wrote — no script and no element is born
    const changelog = screen.getByRole('article');
    expect(changelog.querySelector('script, b, [onclick]')).toBeNull();
    expect(alert).not.toHaveBeenCalled();
    expect(within(changelog).getByText('<script>window.alert(1)</script>').tagName).toBe('P');
    expect(within(changelog).getByRole('heading', { level: 3, name: '<b onclick="alert(1)">a title</b>' })).toBeTruthy();

    alert.mockRestore();
  });

  it('the rail’s dot is on Updates when a version is out — fed by this page and by the Home —, and does not outlive the session', async () => {
    comeIn();
    stubServer(memory({ updates: SYNC_CHANGE }));
    router.go('/updates');
    render(App);

    // nothing read yet: the entry is called by its name alone, and no dot is drawn
    expect(dot(screen.getByRole('link', { name: 'Updates' }))).toBeNull();
    expect(waiting.update).toBeNull();

    // a version is out: the dot, and the entry's NAME says what waits — the dot itself is hidden from a reader
    await screen.findByRole('region', { name: 'What is out' });
    const updates = screen.getByRole('link', { name: 'Updates, a version is out' });
    expect(dot(updates)).not.toBeNull();
    expect(within(updates).queryByRole('img')).toBeNull();
    expect(screen.queryByRole('link', { name: 'Updates' })).toBeNull();
    expect(dot(screen.getByRole('link', { name: 'Home' }))).toBeNull();
    expect(waiting.update).toBe(true);

    // the Home reads the updates too: the same store, the same dot
    stubServer(memory({ updates: UPDATE }));
    router.go('/');
    expect(await screen.findByText('0.7.1 is available')).toBeTruthy();
    expect(screen.getByRole('link', { name: 'Updates, a version is out' })).toBe(updates);

    // nothing out: the dot is gone, and the name is the name alone
    stubServer(memory({ updates: FAILED }));
    router.go('/updates');
    await screen.findByText('Engramma could not learn whether a version is out.');
    expect(waiting.update).toBe(false);
    expect(dot(screen.getByRole('link', { name: 'Updates' }))).toBeNull();

    // the server falls silent: nothing it said is shown any more
    waiting.update = true;
    await tick();
    session.fail(new ApiError('TIMEOUT', 'the server did not answer within 15 seconds', 0));
    await tick();
    expect(waiting.update).toBeNull();
  });

  it('a failed read offers «Try again»: the same address again, and the focus goes to the title', async () => {
    let readings = 0;
    comeIn();
    const server = stubServer([
      [ASKED(), () => (++readings === 1 ? refused(500, 'ENGINE', 'the updates could not be read') : SYNC_CHANGE)],
      ...memory(),
    ]);
    router.go('/updates');
    render(App);

    const said = await screen.findByRole('alert');
    expect(said.textContent).toContain('The updates could not be read.');
    expect(within(said).getByText('the updates could not be read').closest('[lang="en"]')).toBeTruthy();
    expect(screen.getAllByRole('alert')).toEqual([said]);
    expect(screen.queryByRole('region', { name: 'What is installed' })).toBeNull();

    const again = within(said).getByRole('button', { name: 'Try again' }) as HTMLButtonElement;
    again.focus();
    await fireEvent.click(again);

    expect(await screen.findByRole('region', { name: 'What is installed' })).toBeTruthy();
    await waitFor(() => expect(screen.queryByRole('alert')).toBeNull());
    expect(server.asked).toEqual([ASKED(), ASKED()]);
    const heading = screen.getByRole('heading', { level: 1 });
    expect(heading.getAttribute('tabindex')).toBe('-1');
    expect(document.activeElement).toBe(heading);
  });

  it('in Italian the page speaks Italian, with no reload — the changelog and the notes stay as they are', async () => {
    comeIn();
    stubServer(memory({ updates: SYNC_CHANGE }));
    router.go('/updates');
    render(App);
    await screen.findByRole('region', { name: 'What is out' });

    setLang('it');
    expect(await screen.findByRole('region', { name: 'Cosa c’è di nuovo' })).toBeTruthy();
    expect(screen.getByRole('region', { name: 'Cos’è installato' })).toBeTruthy();
    expect(screen.getByRole('heading', { level: 1 }).textContent).toBe('Aggiornamenti');
    expect(screen.getByText('È disponibile la 0.8.0')).toBeTruthy();
    expect(screen.getByText(/What's new in 0\.7\.1:/).textContent).toBe(NOTES);
  });
});
