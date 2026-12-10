// SPDX-License-Identifier: Apache-2.0

import { describe, expect, it } from 'vitest';
import { changesOf } from './changelog';

const LOG = `# Changelog

All notable changes.

## [Unreleased]

### Added
- the app

## [0.7.0] - 2026-12-06

### Fixed
- a bug

## [0.6.0]
- older
`;

describe('the changes of a version', () => {
  it('its own section, without the preamble and the versions before', () => {
    expect(changesOf(LOG, '0.7.0')).toBe('### Fixed\n- a bug');
  });

  it('a version with no section of its own is told by the first: what is not released yet', () => {
    expect(changesOf(LOG, '0.7.1-dev')).toBe('### Added\n- the app');
  });

  it('a text with no version heading is told whole', () => {
    expect(changesOf('- the app\n', '0.7.0')).toBe('- the app');
  });
});
