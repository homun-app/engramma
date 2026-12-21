// SPDX-License-Identifier: Apache-2.0
import { expect,it } from 'vitest';
import { copyIndex, groupVersions, remaining } from './folderVersions';
const row=(item:string,document:string,latest=true)=>({item,document,latest,created:'2026-12-18 00:00:00',folder:item,source:item,label:'Larice.pdf'});
it('links only shared contents and keeps both heads on divergence',()=>{
  const groups=groupVersions([row('a','new'),row('a','old',false),row('b','old'),row('c','other')]);
  expect(groups).toHaveLength(2);
  expect(groups[0]!.current.map(v=>v.document)).toEqual(['new','old']);
});
it('keeps three changes but two copies on a return to the first PDF',()=>{
  const [g]=groupVersions([row('a','A'),row('a','B',false),row('a','A',false)]);
  expect(g!.history).toHaveLength(3);
  expect(g!.copies).toEqual(['A','B']);
  expect(g!.current).toEqual([row('a','A')]);
});

const link=(source:string)=>({source,actor:'user@app',directory:'/'+source,generation:source,all_formats:false,project_ids:[]});
it('keeps one copy with two origins through both disconnections',()=>{
  const rows=[row('a','A'),row('b','A'),row('b','A',false)];
  const all=copyIndex(rows,[link('a'),link('b')]);
  expect(all.size).toBe(1);
  expect(remaining(all.get('A')!,'a')).toEqual(['b']);
  const one=copyIndex(rows,[link('b')]).get('A')!;
  expect(one.origins.size).toBe(2);
  expect(remaining(one)).toEqual(['b']);
  expect(remaining(copyIndex(rows,[]).get('A')!)).toEqual([]);
});
it('does not count past acquisitions as updatable, including A-B-A',()=>{
  const index=copyIndex([row('a','A'),row('a','B',false),row('b','B'),row('a','A',false)],[link('a')]);
  expect(index.get('B')!.suffix).toBe(' · v2');
  expect(remaining(index.get('B')!)).toEqual([]);
  expect(remaining(index.get('A')!)).toEqual(['a']);
  expect(copyIndex([row('a','B'),row('a','A',false)],[link('a')]).get('A')!.origins.size).toBe(0);
});
