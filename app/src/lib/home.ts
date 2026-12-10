// SPDX-License-Identifier: Apache-2.0

/**
 * A path as the page shows it: the home folder said `~`, as a shell says
 * it. The folder of a home is named after a person — the page is filmed,
 * shared, shown on a screen —, and `~` says the same place to whoever
 * reads it. Every home of the three systems is shortened, wherever it
 * stands in the text (a command quotes its file): `/Users/<name>` on
 * macOS (never `/Users/Shared`, which is no one's), `/home/<name>` on Linux, `C:\Users\<name>` on Windows. Nothing
 * else is touched; the text is never parsed as markup.
 */
export function homeShort(text: string): string {
  return text
    .replace(/(^|[\s'"=(])\/(?:Users|home)\/(?!Shared(?:\/|$))[^/\s'"]+(?=\/|$|[\s'")])/g, '$1~')
    .replace(/(^|[\s'"=(])[A-Za-z]:\\Users\\[^\\\s'"]+(?=\\|$|[\s'")])/g, '$1~');
}
