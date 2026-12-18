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
