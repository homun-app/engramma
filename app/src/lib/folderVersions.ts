// SPDX-License-Identifier: Apache-2.0
import type { components } from '../api/schema';
type Version = components['schemas']['FolderVersionOut'];

// Origins belong together when they have actually shared bytes. A filename
// alone is not evidence that two documents are revisions of one another.
export function groupVersions(rows: Version[]) {
  const parent = new Map<string,string>();
  function root(key:string) {
    let head=key;
    while(parent.has(head)) head=parent.get(head)!;
    if (head!==key) parent.set(key,head);
    return head;
  }
  for(const row of rows) {
    const a=root('item:'+row.item), b=root(row.document);
    if(a!==b) parent.set(b,a);
  }
  const groups=new Map<string,Version[]>();
  for (const row of rows) {
    const id=root(row.document);
    if(!groups.has(id)) groups.set(id,[]);
    groups.get(id)!.push(row);
  }
  return [...groups.values()].map(history=>({
    history, current:history.filter(v=>v.latest),
    copies:[...new Set(history.map(v=>v.document).reverse())]
  }));
}

type Link = components['schemas']['FolderLinkOut'];
export type Copy = {
  label: string;
  suffix: string;
  origins: Map<string, { name: string; link?: Link }>;
  siblings: string[];
};

// Only heads can provide updates. Historical acquisitions stay in the
// history, even if their folder is still linked.
export function copyIndex(rows: Version[], folders: Link[]) {
  const links = new Map(folders.map(f => [f.source, f]));
  const copies = new Map<string, Copy>();
  for (const { history, copies: siblings } of groupVersions(rows)) {
    const suffixes = new Map(siblings.map((id, i) => [id, siblings.length > 1 ? ' · v' + (i + 1) : '']));
    for (const v of history) {
      let copy = copies.get(v.document);
      if (!copy) {
        copy = { label: v.label, suffix: suffixes.get(v.document)!, origins: new Map(), siblings };
        copies.set(v.document, copy);
      }
      if (v.latest) copy.origins.set(v.source, { name: v.folder || v.source, link: links.get(v.source) });
    }
  }
  return copies;
}

export function remaining(copy: Copy, excluding?: string) {
  return [...copy.origins.values()].filter(o => o.link && o.link.source !== excluding).map(o => o.name);
}

// Group by exact copy, even when titles or folder names are identical.
export function folderLabels(list: components['schemas']['DocumentsOut']) {
  const labels = new Map(list.folders.map(f =>
    [f.source, f.assistant_name || f.directory.split('/').pop() || list.cell]));
  const counts = new Map<string, number>();
  for (const label of labels.values()) counts.set(label, (counts.get(label) ?? 0) + 1);
  for (const f of list.folders) {
    const label = labels.get(f.source)!;
    if (counts.get(label)! > 1) labels.set(f.source, label+' …'+f.generation.slice(-6));
  }
  return labels;
}

export function projectOrigins(list: components['schemas']['DocumentsOut']) {
  const labels = folderLabels(list);
  const names = new Map<string, Set<string>>();
  const empty = new Map(labels);
  for (const v of list.versions) {
    const label = labels.get(v.source);
    if (!label) continue;
    empty.delete(v.source);
    if (!names.has(v.document)) names.set(v.document, new Set());
    names.get(v.document)!.add(label);
  }
  return { names, empty: [...empty.values()].join(' · ') };
}
