// SPDX-License-Identifier: Apache-2.0
import type { IconName } from '../icons';
import type { components } from '../api/schema';
import { t, typeName } from '../i18n';
import { address, noteAddress } from './address';
import { islandId, noteName } from './graph';

export interface Point {
  label: string;
  href: string;
  kind: string;
  icon: IconName;
  children?: Point[];
  reason?: string;
}

export function tagPoint(tag: string): Point {
  return { label: tag, kind: t('six.tag'), icon: 'tag', href: address('/search', { island: islandId('tag', tag) }) };
}

export function notePoint(n: components['schemas']['NoteOut']): Point {
  return {
    label: noteName(n), href: noteAddress(n.id), kind: typeName(n.type),
    icon: n.type === 'person' ? 'person' : n.type === 'project' ? 'folder' : n.type === 'event' ? 'calendar' : 'note',
    children: n.tags.slice(0, 6).map(tagPoint),
  };
}
