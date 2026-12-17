# Latin nell'app · fase 3 · 16 dicembre 2026

Da 93f5b45, dopo [Fast](ocr-fast.md) e [componenti](ocr-components.md).
Obiettivo prefissato sulla fattura sintetica già nota, leggere NUVOLA742 e 13,90, poter correggere la bozza, ritrovare la citazione, non perdere testo digitale, modifiche o originali. Verifica funzionale, nessun campione indipendente di accuratezza.

## Scelta e distribuzione

- Impostazioni → OCR locale → Verifica componenti e risorse. Se è disponibile pdftoppm si può scaricare e attivare Latin oppure selezionarlo se già presente. Fast nativo e browser rimangono separati. La rimozione interessa solo il pacchetto indicato, se attivo spegne l'OCR. Nessun recupero automatico o invio di pagine. Senza Poppler resta utilizzabile Fast browser. ENGRAMMA_NO_SYSTEM_OCR esclude anche Latin.
- [Detector](https://huggingface.co/PaddlePaddle/PP-OCRv5_mobile_det) e [riconoscitore Latin](https://huggingface.co/PaddlePaddle/latin_PP-OCRv5_mobile_rec) PP-OCRv5 mobile, schede Apache-2.0. Conversioni ONNX di [RapidOCR](https://github.com/RapidAI/RapidOCR) (progetto Apache-2.0), ModelScope RapidAI/RapidOCR v3.10.0, percorsi e firme in components.rs. 4.819.576 + 7.904.513 byte, temporanei per file e sostituzione atomica. Il primo tentativo ha respinto la risposta 302. Ora è ammesso un solo passaggio HTTPS verso il percorso dell'oggetto sul CDN osservato, con verifica finale di lunghezza e SHA-256. Se il CDN cambia occorre rivalutare il percorso. Verificare attribuzioni e licenze transitive delle conversioni prima della distribuzione. Poppler resta esterno e non viene ridistribuito.
- [tract](https://github.com/sonos/tract) 0.23.10 (MIT o Apache-2.0) già nel binario per embedding. Nessuna libreria Python, OpenCV, runtime ONNX esterno o GPU richiesta. Per CPU alternative pertinenti sono [RTen](https://github.com/robertknight/rten/blob/main/docs/quantization.md) 0.28.0 già provato sulle tabelle e [ncnn](https://github.com/Tencent/ncnn) per mobile, che richiederebbe conversione e integrazione C++. [Quantizzazione ONNX](https://onnxruntime.ai/docs/performance/model-optimizations/quantization.html) da valutare con calibrazione delle convoluzioni, compatibilità degli operatori e verifica di cifre e virgole. Conservati i pesi FP32 del laboratorio. INT8 non provato qui. Nessun benchmark pubblicato usato per stimare prestazioni locali.
- Portati da [runtime](ocr-runtime.md), [ritagli](ocr-crops.md) e [DB](ocr-db.md) i grafi, normalizzazione, dizionario incorporato, CTC, componenti connesse, rettangoli di area minima, campionamento prospettico e righe allineate. Eliminato il ponte sperimentale con puntatori C. Il raster di pdftoppm (lato lungo 2100, grigio replicato sui tre canali) e il ridimensionamento Rust differiscono dal laboratorio a colori. Nessuna equivalenza di accuratezza presunta. Detector a 960, massimo 1000 componenti, ritagli alti ruotati, altezza 48, piano 320 riusato nella pagina, larghezze maggiori fino a 4096, filtro 0,5 non calibrato. Possibili omissioni, errori numerici e ordine errato. Revisione sempre esplicita.
- Processo figlio per pagina, slot e annullamento di Fast, 60 s per processo, 128 KiB di testo, limite spazio virtuale 2 GiB solo Linux. I modelli verificati sono letti in memoria dal figlio. La bozza conserva il motore al cambio di preferenza. Il PUT accetta testo rivisto e origine dichiarata, senza attestazione. Passaggi ocr:latin con citazione di pagina, nessuna struttura o coordinata persistente. Per la prossima fase vedere [Unioni](ocr-spans.md).

## Verifica reale

Build app ordinaria con Node 24, cargo build --offline --release -p engramma-cli (profilo ottimizzato locale). HOME e root isolate, aggiornamenti spenti. Chrome headless, richieste pagina limitate all'origine. Installazione e riparazione online solo dei modelli, prova con riconoscitore danneggiato in una copia. Nuovo server sotto sandbox-exec senza uscita salvo loopback e nuovo profilo Chrome. Cambio Fast di sistema → Latin. Documenti → scansione.pdf → Riconosci testo, codice e totale presenti. Scarto, nuova lettura, modifica ZEFIRO842, accettazione, riapertura, ricerca, citazione p. 1 e modifica GIUNCO918. Su misto.pdf, correzione manuale SALVIA981 p. 1 prima dell'OCR, annullamento e ripartenza, scarto p. 2, accettazione p. 4. Rielabora bloccato. Dopo rimozione query CLI senza rete per GIUNCO918, SALVIA981, NUVOLA742 con pagine 1, 1, 4. SHA-256 dei due blob uguali agli originali. Resta «4 Prezzo» pp. 4–5 del lettore ordinario.

557 test app, lint e build. 56 test Rust mirati (23 OCR e OpenAPI incluso Fast facoltativo, 6 serve, 10 app_ui, 17 documenti), fmt e Clippy CLI con test. Il primo filtro includeva erroneamente seed_ocr_lab, generatore ignorato che richiede il laboratorio. Corretta anche la contesa del lock globale nei test di gestione su archivi distinti. Suite Rust completa non eseguita.

## Misure Engramma

MacBook Air M4, 10 CPU logiche, 24 GiB, macOS arm64, Chrome 1540 × 1030, pdftoppm 26.02.0, Tesseract 5.5.2. Un giro per configurazione dopo i test. Prime misure sovrapposte a Vitest escluse dal confronto. Nuovo profilo e server, cache del filesystem non svuotata. Da clic a bozza, scarto e seconda lettura della stessa pagina con nuovo figlio. CPU in secondi cumulati osservati, RSS simultanee aggregate in MiB di Chrome e figli, server e processi OCR. Campionamento ogni 25 ms più raccolta, esclusa automazione. Condivisione contata più volte, processi brevi e picchi possono sfuggire.

| Motore | Lettore prima di OCR | Prima / seconda ms | CPU s | RSS prima / seconda | Figlio OCR max | Conferma ms | Intero giro max |
| --- | ---: | ---: | ---: | ---: | ---: | ---: | ---: |
| Fast nativo | 816 | 405 / 415 | 0,25 / 0,25 | 889 / 903 | 59 | 53 | 1060 |
| Latin | 813 | 570 / 582 | 0,46 / 0,44 | 946 / 957 | 129 | 53 | 1101 |
| Latin con CDP ×4 | 820 | 604 / 560 | 0,90 / 0,84 | 952 / 964 | 129 | 77 | 1108 |

Giro comprendente ricerca, citazione, modifica, secondo documento e annullamento. CPU host media campionata da import a conferma 10%, 10%, 12%. Pressione kernel reale 2 nei primi due profili, da 2 a 1 nel terzo. Swap già impegnato 7587 MiB. CDP rallenta il target del browser soltanto. Prova separata sul PGM, controllo RSS esterno ogni 5 ms, stop del solo figlio oltre 96 MiB (osservati 104), completamento con soglia 160 (129 osservati). Sono limiti sperimentali del banco. Docker inattivo, nessuna macchina piccola fisica o Linux, nessun minimo stabilito. Fast resta il riferimento per i consumi.

Separazione per configurazione, scansione singola, import fino a conferma, altri 14 s di osservazione nei due profili con modelli. Unica directory visibile Granite 97M r2. Il tokenizer autonomo può essere caricato all'importazione anche senza vettori. L'accettazione OCR usa estimate_tokens. Con embedding attivo il lavoro asincrono può sovrapporsi al riconoscimento.

| Latin | Import ms / RSS | Server max MiB | Prima / seconda ms | CPU import → conferma s | RSS max fino a conferma | Vettori SQLite |
| --- | ---: | ---: | ---: | ---: | ---: | ---: |
| Senza modelli embedding | 760 / 813 | 42 | 570 / 582 | 1,28 | 957 | 0 |
| Solo tokenizer disponibile | 964 / 1162 | 391 | 555 / 581 | 1,45 | 1307 | 0 |
| Embedding builtin configurato | 973 / 1606 | 1343 | 640 / 598 | 2,11 | 2173 | 2 |

Pressione 1 per tokenizer, 1 → 2 con embedding. Dopo la conferma, picchi aggregati rispettivi di 1186 e 1707 MiB. Le differenze tra profili includono l'effetto del carico e della memoria trattenuta. Disco, binario completo circa 81 MiB, modelli Latin 12,1 MiB, Fast browser 10,2 MiB, tokenizer 24 MiB e grafo Granite 372 MiB separati. Raster temporaneo fino a circa 4,21 MiB per pagina quadrata. Mancano prove prolungate, ulteriori sistemi e browser, fotografie autorizzate e livelli parziali.
