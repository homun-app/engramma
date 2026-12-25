// SPDX-License-Identifier: Apache-2.0
// Proposta /sesta: disposizione del grafo «a livelli». Tutto ciò che il grafo disegna (schede, etichette esterne, orbite)
// viene da qui, in coordinate relative al centro: il componente non inventa scarti propri.
export type Punto = { key: string; x: number; y: number };
/** Secondo livello: un'etichetta leggibile sull'orbita esterna, legata alla scheda `da`. */
export type Luna = Punto & { da: string; w: number };
export type Disposizione = {
  compatto: boolean; cardW: number; cardH: number; centroW: number; centroH: number; lunaW: number; lunaH: number;
  /** Le orbite da disegnare: quella delle schede e, se ci sono etichette, quella esterna. */
  anelli: { rx: number; ry: number }[];
  /** Il centro delle orbite rispetto al centro del riquadro (sta un po' più su, per lasciare libero il fondo). */
  cy: number;
  carte: Punto[];
  lune: Luna[];
  /** Quanti collegamenti del secondo livello non hanno trovato posto come etichetta, per scheda: diventano un «+N». */
  nascoste: Record<string, number>;
  /** Quante schede non hanno trovato posto: restano nell'elenco. */
  fuori: number;
};

const r1 = (v: number) => Math.round(v * 10) / 10;
type Rett = { x: number; y: number; w: number; h: number };
const sopra = (a: Rett, b: Rett, aria: number) => Math.abs(a.x - b.x) < (a.w + b.w) / 2 + aria && Math.abs(a.y - b.y) < (a.h + b.h) / 2 + aria;
/** Fascia in fondo al riquadro riservata a legenda e comandi. */
export const FONDO = 46;

/**
 * Tre livelli dentro w×h: il centro, un'orbita di schede a misura fissa e, più fuori, le etichette del secondo livello.
 * - Poche schede non vengono spinte ai bordi: l'orbita si stringe, così i fili restano corti e lo spazio è equilibrato.
 * - Nelle ricerche le schede più pertinenti stanno più vicine al centro, quando c'è posto.
 * - Niente si sovrappone mai: un'etichetta senza posto diventa un «+N» sulla sua scheda, una scheda senza posto resta nell'elenco.
 */
export function disponi(
  w: number, h: number, vicini: { key: string; forza?: number }[], satelliti: { key: string; da: string; lettere?: number }[], alte = false,
): Disposizione {
  const compatto = w < 560 || h < 450;
  const cardW = compatto ? (w >= 700 ? 168 : 142) : w >= 700 ? 204 : 178;
  const cardH = compatto ? 46 : alte && h >= 560 ? 82 : 66; // «alte»: titolo su due righe più il perché del legame
  const centroW = compatto ? 150 : 204, centroH = compatto ? 62 : 88;
  const lunaW = compatto ? 0 : w >= 700 ? 168 : 120, lunaH = 26;
  const cy = -FONDO / 2;
  const RX = w / 2 - cardW / 2 - 12, RY = (h - FONDO) / 2 - cardH / 2 - 12;
  const minRx = centroW / 2 + cardW / 2 + 14, minRy = centroH / 2 + cardH / 2 + 16;

  const centro: Rett = { x: 0, y: cy, w: centroW, h: centroH };
  const rett = (p: { x: number; y: number }): Rett => ({ x: p.x, y: p.y, w: cardW, h: cardH });
  const dentro = (r: Rett) => Math.abs(r.x) + r.w / 2 <= w / 2 - 6 && r.y - r.h / 2 >= -h / 2 + 6 && r.y + r.h / 2 <= h / 2 - FONDO;
  const conLune = satelliti.length > 0 && lunaW > 0;
  // Dove comincia il giro: di norma in alto; quattro schede con un secondo livello stanno sulle diagonali, due in un riquadro largo stanno ai lati.
  const inizio = (n: number) => (n === 4 && conLune ? -135 : n === 2 && w > h * 1.15 ? 180 : -90);
  const prova = (n: number, g: number, vario: boolean): Punto[] => vicini.slice(0, n).map((v, i) => {
    const a = ((inizio(n) + (i * 360) / n) * Math.PI) / 180;
    const f = vario && v.forza !== undefined ? 0.74 + 0.26 * (1 - v.forza) : 1;
    return { key: v.key, x: r1(Math.max(minRx, RX * g) * f * Math.cos(a)), y: r1(cy + Math.max(minRy, RY * g) * f * Math.sin(a)) };
  });
  const buona = (c: Punto[]) => c.every((p, i) => dentro(rett(p)) && !sopra(rett(p), centro, 8) && c.every((q, j) => j <= i || !sopra(rett(p), rett(q), 8)));
  const strette = (n: number) => (conLune ? [0.58, 0.7, 0.84, 1] : n <= 3 ? [0.66, 0.84, 1] : n <= 5 ? [0.82, 1] : [1]);

  let carte: Punto[] = [], g = 1;
  const tetto = Math.min(vicini.length, h < 380 ? 6 : 8);
  scelta: for (let n = tetto; n >= 1; n--) {
    for (const vario of [true, false]) for (const s of strette(n)) {
      const c = prova(n, s, vario);
      if (buona(c)) { carte = c; g = s; break scelta; }
    }
  }
  // Riquadro basso e largo (o stretto e alto): un'orbita non ci sta. Le schede si mettono in colonne ai lati del centro
  // e in file sopra e sotto, a partire dai posti più vicini; il primo posto va alla prima scheda.
  let griglia = false;
  if (carte.length < tetto) {
    const passoX = cardW + 10, passoY = cardH + 10;
    const righe = Math.max(1, Math.floor((h - FONDO - 12 + 10) / passoY));
    const posti: { x: number; y: number }[] = [];
    for (let r = 0; r < righe; r++) {
      const y = cy + (r - (righe - 1) / 2) * passoY;
      const libera = Math.abs(y - cy) >= centroH / 2 + cardH / 2 + 10; // sopra o sotto il centro c'è posto anche nella colonna di mezzo
      for (let c = libera ? 0 : 1; ; c++) {
        const x = c === 0 ? 0 : (libera ? 0 : centroW / 2 + 16 - 10 - cardW / 2) + c * passoX;
        if (x + cardW / 2 > w / 2 - 6) break;
        posti.push({ x, y });
        if (c > 0) posti.push({ x: -x, y });
      }
    }
    posti.sort((a, b) => Math.hypot(a.x, (a.y - cy) * 1.4) - Math.hypot(b.x, (b.y - cy) * 1.4));
    // Tra i posti scelti l'ordine è quello di lettura: da sinistra a destra, dall'alto in basso.
    posti.length = Math.min(tetto, posti.length);
    posti.sort((a, b) => a.y - b.y || a.x - b.x);
    const c = vicini.slice(0, posti.length).map((v, i) => ({ key: v.key, x: r1(posti[i]?.x ?? 0), y: r1(posti[i]?.y ?? 0) }));
    if (c.length > carte.length && buona(c)) { carte = c; g = 1; griglia = true; }
  }

  const lune: Luna[] = [];
  const nascoste: Record<string, number> = {};
  const occupati: Rett[] = [centro, ...carte.map(rett)];
  const libero = (r: Rett) => dentro(r) && occupati.every((o) => !sopra(r, o, 6));
  const orx = w / 2 - lunaW / 2 - 10, ory = (h - FONDO) / 2 - lunaH / 2 - 10;
  const mezzo = (180 / Math.max(1, carte.length)) * 0.94; // ogni scheda ha il suo spicchio di orbita esterna
  const larga = (s: { lettere?: number }) => Math.round(Math.min(lunaW, Math.max(72, 36 + (s.lettere ?? 20) * 6.5)));
  const posto = (gradi: number, f: number, lw: number): Rett => {
    const a = (gradi * Math.PI) / 180;
    return { x: r1((w / 2 - lw / 2 - 10) * f * Math.cos(a)), y: r1(cy + ory * f * Math.sin(a)), w: lw, h: lunaH };
  };
  carte.forEach((c, i) => {
    const a0 = inizio(carte.length) + (i * 360) / carte.length;
    const sue = satelliti.filter((s) => s.da === c.key);
    const mostra = conLune && g < 1 ? sue.slice(0, 4) : [];
    let messe = 0;
    // Prima scelta: le etichette di una scheda a ventaglio, simmetriche intorno alla sua direzione.
    ventaglio: for (const f of [1, 0.88]) for (const passo of [20, 16, 13, 10, 8]) {
      if (mostra.length === 0 || (passo * (mostra.length - 1)) / 2 > mezzo) continue;
      const r = mostra.map((s, j) => posto(a0 + (j - (mostra.length - 1) / 2) * passo, f, larga(s)));
      if (!r.every((x, j) => libero(x) && r.every((y, k) => k <= j || !sopra(x, y, 6)))) continue;
      r.forEach((x, j) => { occupati.push(x); lune.push({ key: mostra[j]?.key ?? "", da: c.key, x: x.x, y: x.y, w: x.w }); });
      messe = mostra.length;
      break ventaglio;
    }
    // Altrimenti una alla volta, nel primo posto libero dello spicchio; chi non entra finisce nel «+N».
    sue.slice(messe).forEach((s, j) => {
      if (messe === 0 && j < mostra.length) {
        for (const f of [1, 0.88]) for (let passo = 0; passo * 5 <= mezzo; passo++) for (const verso of passo === 0 ? [1] : [1, -1]) {
          const r = posto(a0 + verso * passo * 5, f, larga(s));
          if (!libero(r)) continue;
          occupati.push(r); lune.push({ key: s.key, da: c.key, x: r.x, y: r.y, w: r.w });
          return;
        }
      }
      nascoste[c.key] = (nascoste[c.key] ?? 0) + 1;
    });
  });
  if (griglia) return { compatto, cardW, cardH, centroW, centroH, lunaW, lunaH, anelli: [], cy, carte, lune, nascoste, fuori: vicini.length - carte.length };
  const anelli = [{ rx: Math.max(minRx, RX * g), ry: Math.max(minRy, RY * g) }, ...(lune.length > 0 ? [{ rx: orx, ry: ory }] : [])];
  return { compatto, cardW, cardH, centroW, centroH, lunaW, lunaH, anelli, cy, carte, lune, nascoste, fuori: vicini.length - carte.length };
}
