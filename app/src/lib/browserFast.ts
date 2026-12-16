// SPDX-License-Identifier: Apache-2.0
import { apiPath, paths } from '../api/paths';
import { t } from '../i18n';

const asset = (file: string) => apiPath(paths.ocrAsset, { file });

export function simd(): boolean {
  // A tiny module that returns i8x16.splat(0).
  return typeof WebAssembly !== 'undefined' && WebAssembly.validate(new Uint8Array([
    0,97,115,109,1,0,0,0,1,5,1,96,0,1,123,3,2,1,0,10,8,1,6,0,65,0,253,15,11,
  ]));
}

export async function browserFast(
  raster: (n: number, signal: AbortSignal) => Promise<ArrayBuffer>,
  page: number,
  parent: AbortSignal,
): Promise<string> {
  const signal = AbortSignal.any([parent, AbortSignal.timeout(60000)]);
  // Share the slot across tabs of this app origin. Native OCR has a server slot.
  return navigator.locks.request('engramma-fast', { signal }, async () => {
    return recognize(await raster(page, signal), signal);
  });
}

async function recognize(image: ArrayBuffer, signal: AbortSignal): Promise<string> {
  const failed = () => new Error(t('ocr.error'));
  if (!simd()) throw failed();
  const model = async (file: string) => {
    const response = await fetch(asset(file), { signal, mode: 'same-origin' });
    if (!response.ok) throw failed();
    return response.arrayBuffer();
  };

  const ita = await model('ita.traineddata');
  const eng = await model('eng.traineddata');
  signal.throwIfAborted();
  const worker = new Worker(asset('core.js'));
  let stop: () => void = () => {};
  try {
    return await new Promise<string>((resolve, reject) => {
      stop = () => reject(signal.reason);
      signal.addEventListener('abort', stop, { once: true });
      worker.onerror = () => reject(failed());
      worker.onmessage = ({ data }) => {
        if (typeof data !== 'string' || new TextEncoder().encode(data).length > 128 * 1024) reject(failed());
        else resolve(data);
      };
      worker.postMessage({ ita, eng, image }, [ita, eng, image]);
    });
  } finally {
    worker.terminate();
    signal.removeEventListener('abort', stop);
  }
}
