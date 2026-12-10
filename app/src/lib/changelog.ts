// SPDX-License-Identifier: Apache-2.0

/**
 * What changed in one version, out of the whole changelog the server sends
 * (`CHANGELOG.md`, Keep a Changelog): its own `## [version]` section,
 * without the preamble and without the versions before. A build of the
 * repository between releases has its changes under `## [Unreleased]`:
 * when the version has no section of its own, that first section is what
 * is told. A text with no `## ` heading at all is told whole.
 */
export function changesOf(changelog: string, version: string): string {
  const lines = changelog.split('\n');
  const starts = lines.flatMap((line, at) => (line.startsWith('## ') ? [at] : []));
  if (starts.length === 0) return changelog.trim();
  const own = starts.find((at) => lines[at]!.includes(`[${version}]`));
  const from = own ?? starts[0]!;
  const until = starts.find((at) => at > from) ?? lines.length;
  return lines
    .slice(from + 1, until)
    .join('\n')
    .trim();
}
