// SPDX-License-Identifier: Apache-2.0
import {describe, expect, it} from 'vitest';
import {disponi} from './orbits';

describe('the graph at desktop and phone sizes', () => {
  for (const [width, height] of [[390,354],[590,500],[782,824],[1200,820]] as const) {
    it(`accounts for every result without overlapping at ${width} × ${height}`, () => {
      const results = Array.from({length: 12}, (_,i)=>({key:String(i)}));
      const labels = results.flatMap(({key})=>[1,2,3].map(i=>({da:key,key:key+'-'+i,lettere:20})));
      const d = disponi(width,height,results,labels,true);
      expect(d.carte.length+d.fuori).toBe(results.length);
      expect(d.carte.length).toBeGreaterThan(0);
      expect(d.carte.map(c=>c.key)).toEqual(results.slice(0,d.carte.length).map(p=>p.key));
      const boxes = [
        {x:0,y:d.cy,w:d.centroW,h:d.centroH},
        ...d.carte.map(c=>({...c,w:d.cardW,h:d.cardH})),
        ...d.lune.map(l=>({...l,h:d.lunaH})),
      ];
      for (const [i,a] of boxes.entries()) {
        for(const b of boxes.slice(0,i)){
          expect(Math.abs(a.x-b.x)>=(a.w+b.w)/2 || Math.abs(a.y-b.y)>=(a.h+b.h)/2).toBe(true);
        }
      }
      for(const moon of d.lune) expect(d.carte.some(c=>c.key===moon.da)).toBe(true);
    });
  }
});
