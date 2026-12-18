// SPDX-License-Identifier: Apache-2.0
import { expect,it } from 'vitest';
import { groupVersions } from './folderVersions';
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
