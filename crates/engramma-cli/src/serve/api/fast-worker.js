
// SPDX-License-Identifier: Apache-2.0
// Appended only to the pinned, self-contained LSTM core. No fetch in this worker.
self.onmessage = async ({ data: { ita, eng, image } }) => {
  try {
    const core = await TesseractCore();
    core.FS.writeFile('/ita.traineddata', new Uint8Array(ita));
    core.FS.writeFile('/eng.traineddata', new Uint8Array(eng));
    const api = new core.TessBaseAPI();
    if (api.Init('/', 'ita+eng', 1)) throw new Error();
    api.SetPageSegMode(6);
    core.FS.writeFile('/input', new Uint8Array(image));
    if (api.SetImageFile('/input')) throw new Error();
    self.postMessage(api.GetUTF8Text().trim());
  } catch {
    self.postMessage(null);
  }
};
