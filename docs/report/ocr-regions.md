# Regioni tabellari · 16 dicembre 2026

Obiettivo di Engramma è ritrovare un numero nella riga e nella colonna giuste anche quando la pagina contiene moduli o più tabelle. Prova locale su copie sintetiche. Nessuna scelta di prodotto.

## Ricerca prima della prova

- [Microsoft Table Transformer](https://github.com/microsoft/table-transformer) separa detection e struttura. Gli autori riportano AP 0,995 su PubTables-1M per DETR R18. Questo benchmark su documenti scientifici non stima i falsi positivi sui nostri moduli né la qualità della conversione quantizzata. Proviamo il [detector Xenova](https://huggingface.co/Xenova/table-transformer-detection/tree/187ac355617c8fee3d69c00d461ecf8eb8a4a5b7). La classe tabella non esprime l'intenzione di chi ha compilato una griglia.
- [Docling Layout Heron](https://huggingface.co/docling-project/docling-layout-heron/blob/main/config.json), Apache-2.0, distingue table, form e key_value_region. La [segnalazione 3219](https://github.com/docling-project/docling/issues/3219) su Heron e Heron-101 descrive proprio la confusione sui moduli a griglia. È un caso segnalato, senza stima di prevalenza. Candidato per lo stesso confronto insieme a un percorso che chiede all'utente quali regioni interpretare. Un modulo può contenere a sua volta una tabella.
- [PaddleOCR 3.5.0](https://www.paddleocr.ai/v3.5.0/en/version3.x/module_usage/table_structure_recognition.html), codice Apache-2.0. SLANet_plus produce struttura e coordinate delle celle. La nota sui box invalidi riguarda SLANeXt. Dati degli autori per Plus 63,69% accuracy, 6,9 MB, 41,80 ms CPU ad alte prestazioni, contro 59,52% e 43,12 ms per SLANet. [Pipeline v2](https://www.paddleocr.ai/v3.5.0/en/version3.x/pipeline_usage/table_recognition_v2.html) con percorsi distinti secondo i bordi. Prossima prova su ritagli identici, decodifica HTML con rowspan e colspan, abbinamento a testo Latin senza rigenerarlo, verifica delle coordinate inverse. Non sostituisce la classificazione del documento. Nessuna esecuzione Paddle o Heron qui.
- [RTen](https://github.com/robertknight/rten/blob/main/docs/quantization.md) richiede attenzione a operatori, segno dei dati quantizzati e istruzioni CPU. Confrontiamo direttamente 0.28.0 Rust e ONNX Runtime 1.32.0 CPU. Per tract resta [il percorso dei grafi OCR](ocr-runtime.md), senza presumere supporto equivalente per i due detector e i loro formati.

## Protocollo Engramma

Sviluppo sulle dieci [Matrici](ocr-tables.md) già viste, poi dieci nuove Regioni con Verdana, titolo esterno, moduli e tabelle con e senza bordi, due pagine miste, una con due tabelle, due unioni verticali, intestazione a due livelli con entrambe le direzioni di unione e una prospettiva. 250 pagine sintetiche viste in totale. Pochi casi correlati, nessuno scatto reale. Nessuna taratura sulle nuove risposte.

Stessa lettura Latin, stessa struttura quantizzata ORT. Detector su grigio replicato RGB, lato lungo 800, classe tabella diritta con softmax >0,5. Nessuna soppressione dei duplicati. In alternativa selezione ideale simulata con i rettangoli di progetto delle sole tabelle. Conosce posizione e tipo, nessun accesso ai valori. Non è una misura su utenti. Per ogni regione in ordine di ascissa, centri OCR interni ancora disponibili, ritaglio sui testi con margine 90 px come in Matrici. Testo residuo conservato per riga. Possibili perdite di associazione e riordini. L'adattatore rappresenta solo le unioni orizzontali, il valutatore distingue anche le verticali (^). Una posizione coperta non è una cella vuota.

Abbinamento uno a uno per IoU decrescente ≥0,5 fra rettangoli di progetto e regioni che generano griglie, oppure passaggi per righe e Fast. Metriche di Matrici sulle coppie, zero per assenze. Adiacenze sulle tabelle abbinate e attese, griglie in eccesso contate separatamente. Intestazione esatta se righe, contenuti e loro estensioni coincidono. Associazioni per testo della prima colonna, indice e numero esatto, senza propagare il valore attraverso una fusione verticale. IoU finale sul passaggio. Non misura i singoli box di cella.

## Validazione Regioni

| Metodo | Struttura /9 | Adiacenze corrette / proposte / attese | Titoli /9 | Celle /81 | Complete /9 | Valori /32 | Mancanti / in eccesso | IoU % |
|---|---:|---:|---:|---:|---:|---:|---:|---:|
| Righe |3|41/41/109|3|30|3|14|6/0|22,7|
| Localizzatore |4|71/82/109|4|52|3|22|3/6|39,5|
| Selezione ideale |4|94/118/109|6|59|4|27|0/0|57,0|
| Fast |0|0/0/109|0|0|0|0|9/0|0|

Prima della struttura il localizzatore propone 19 regioni, 7 abbinate, 12 spurie e 2 mancate, IoU media 44,3% con zeri. Dopo la struttura restano 12 griglie, 6 abbinate. Un riquadro stretto può risultare sia in eccesso sia mancante. Solo 1/4 moduli coincide con una griglia a IoU ≥0,5. Esaminando gli errori abbiamo aggiunto un controllo descrittivo più sensibile, mostrato nell'app. **4/4** moduli contengono il centro di almeno una griglia prodotta, zero per gli altri percorsi. Nessuna correzione alle predizioni.

Latin 10/10 testi e sequenze numeriche, 57/57 ricerche per prima parola di riga con documento, pagina e riscontro nel corpo entro 300 risultati. Fast 2/10 testi, 2/10 sequenze, 8 errori numerici silenziosi, 24/57 citazioni. Zero revisioni o astensioni in tutti i casi nuovi. La decisione OCR ignora la struttura. Pagina 4, localizzatore perde la seconda tabella, selezione ideale 7/7 valori ma una riga vuota in più. Pagina 9 il localizzatore recupera 6/6 valori contro 3/6 della selezione ideale. La selezione perfetta non garantisce il miglior ritaglio per il modello.

Matrici con questo abbinamento, detector 3/8 complete e 24/36 valori, selezione 5 e 36, righe 2 e 16. Le 22 associazioni precedenti delle righe includevano una griglia ora esclusa per IoU. Riletti i dieci raster con Fast e righe, testo, azione e passaggi identici. Replay righe su 230 mappe DB congelate identico alla detection precedente, coordinate comprese. Gesso senza 9, Bronzo 8 invece di 6, Rafia ∞, Cotone 4 6, intestazione obliqua e fusione dei livelli parziali restano aperti. Nessuna nuova prova di deduplicazione.

## Runtime e risorse

Stessi 20 tensori del detector. RTen restituisce una regione su Matrici p. 6 contro due quasi sovrapposte di ORT. Su Regioni stesso numero per pagina, massimo scarto assoluto degli estremi normalizzati 0,0211 arrotondato per eccesso, confrontati in ordine di ascissa. Riutilizzando le regioni Rust al posto della selezione, passaggi identici incluse coordinate su 20/20. Riconoscitore di struttura ancora ORT. Nessun benchmark integrato RTen.

Air M4 24 GiB, CPU, un thread richiesto, stessa fattura tre volte per processo, selezione di tutta la pagina nel test risorse. Mediane di tre processi alternati dopo il ritorno sotto 50% di CPU di sistema, 27,6–43,3%, escluso un giro a 50,1%. Tentativi precedenti con carico alto interrotti per carico fuori fascia. Freddo fino alla prima risposta, cache disco e temperatura libere. CPU cumulata del worker. Picchi RSS in MiB. Lotto di 20 più avvio e visore su misto.pdf con worker sulla fattura misurati separatamente a carico variabile. RSS cumulata simultanea campionata, possibili pagine condivise e picchi persi.

| Profilo | Freddo ms | Seconda | Terza | CPU s | Worker | Lotto | Visore con worker |
|---|---:|---:|---:|---:|---:|---:|---:|
| Fast |305|103,9|106,2|0,434|119|125|900|
| Righe |1354|314,8|247,3|1,422|258|258|1032|
| Localizzatore |2158|1023,9|798,7|3,338|616|733|1263|
| Selezione |1596|624,4|530,8|2,306|573|602|1229|

Senza OCR, visore 791 MiB (54 server, 737 Chrome). Fast riferimento consumi. Limite sperimentale CLI 320 MiB, raster, indice senza embedding e ricerca Quaderno. Fast termina in 0,86 s, CPU 0,66 s, picco 143 MiB. Righe 2,03 s, CPU 1,47 s, 277 MiB. Interruzione campionata a 321 MiB per localizzatore e 360 per selezione. Durante il lotto 60 campioni da un secondo, pressione kernel 2 in tutti contro 1 precedente, disponibili 5081–6588 MiB, swap 8694 MiB, scritture rilevate 819200 byte, CPU 85,1–100%. Carico di altre applicazioni, nessuna attribuzione causale. Il launcher ha proposto di rimandare la prova.

Docker inattivo, nessuna VM o macchina piccola misurata. Soglie e minimi restano aperti. Prossimo confronto proposto a 2 CPU con 4 e 8 GiB, registrare pressione, swap, latenza di apertura e correzione senza OCR, indice con e senza embedding, poi Fast, Latin e struttura su lotti con annullamento. Consentire sempre uso senza OCR, scelta locale leggera o avanzata e API opzionale solo su richiesta e consenso esplicito.

Detector 30.044.711 byte oltre a struttura 30.158.413, ambiente Python 263 MiB, root indice 11 MiB. Nessuna nuova dipendenza di prodotto. Codice Microsoft MIT, ORT MIT, RTen MIT/Apache-2.0, OpenCV Apache-2.0, altre dipendenze in [Motori](ocr-engines.md). Verificare diritti dei pesi e delle conversioni prima di qualsiasi distribuzione. Proposta di pacchetti locali separati, firmati e verificati a freddo senza rete. Nessun peso incluso.

## Riproduzione

Preparare [Matrici](ocr-tables.md) e [detector quantizzato](https://huggingface.co/Xenova/table-transformer-detection/resolve/187ac355617c8fee3d69c00d461ecf8eb8a4a5b7/onnx/model_quantized.onnx) come target/motori/detection.onnx. Hash nello script. NODE_PATH per Playwright. Usare `OCR_REGIONS=1 fnm exec --using=24 scripts/ocr-tables.sh target/lab.AwRZBw target/lab.GVHeK9`. Verificato per fasi. Sonda di pressione aggiuntiva con snapshot() di risorse.py. Per ripetere il confronto a valle usare la seconda lista di boxes.json associata ai percorsi dei raster in selection.json in un nuovo laboratorio e rieseguire selected.

Documenti → Confronto motori OCR → Regioni → p. 4 → Latin · selezione ideale → Indaco 156. Verificata anche p. 2 con falso positivo e originale senza passaggi. Risultati statici, non rielaborare le copie. Per disegnare rettangoli separatamente usare `scripts/ocr-select.sh target/lab.VvEWbr 4`, Spazio per ciascuna conferma, Esc per finire. Output sul terminale e in un laboratorio nuovo. Testato con due rettangoli simulati, senza interazione manuale con la finestra Cocoa.
