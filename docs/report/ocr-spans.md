# Unioni e ritagli · 16 dicembre 2026

Obiettivo di Engramma è ritrovare un valore nel suo contesto. Dieci pagine Unioni nuove con Georgia, bordi verdi, due unioni verticali, una orizzontale, un vuoto, una prospettiva, tabelle senza bordi, moduli e pagine miste. Nove tabelle e quattro moduli. Generatore condiviso con [Regioni](ocr-regions.md), contenuti e geometria distinti, nessuna fotografia reale. 260 pagine sintetiche viste. Matrici e Regioni per sviluppo. Nessun cambiamento all'importazione normale.

## Ricerca e metodo

- L'[esportazione ufficiale Paddle](https://huggingface.co/PaddlePaddle/SLANet_plus_onnx/tree/7dbe640e127602bf506815e822c09758de73c482) permette di provare SLANet_plus con ORT CPU 1.32.0 già installato. I [dati PaddleOCR](https://www.paddleocr.ai/v3.5.0/en/version3.x/module_usage/table_structure_recognition.html) di 63,69% accuracy e 41,80 ms CPU ad alte prestazioni riguardano il loro protocollo. Le tabelle sotto sono misure Engramma.
- [Decoder PaddleX](https://github.com/PaddlePaddle/PaddleX/blob/develop/paddlex/inference/models/table_structure_recognition/processors.py) e inference.yml del modello. Lato lungo 488, grigio replicato, normalizzazione e padding in basso e a destra. Argmax fino a EOS. Il poligono all'apertura td viene moltiplicato per il lato lungo originale su entrambi gli assi, traslato dell'origine del crop e normalizzato per la pagina. Usiamo il rettangolo circoscritto. Ogni token Latin va al centro di cella più vicino in pixel, una sola volta. Nessuna correzione per righe vuote o intestazioni. Griglie XML irregolari o sotto 2×2 tornano al testo per righe. Le celle coperte da rowspan e colspan rimangono distinte dalle vuote nel confronto, nel Markdown sono vuote. Il separatore Markdown dopo la prima riga è convenzionale. Contiamo le righe thead separatamente.
- [Docling Heron ONNX](https://huggingface.co/docling-project/docling-layout-heron-onnx/tree/40bde044036bb181c130ddf6c51792187268748f) riceve la pagina in grigio replicato 640×640 uint8. Solo classe table 8 sopra 0,5, nessun veto form o key_value_region. Confronto con [Microsoft DETR](https://github.com/microsoft/table-transformer), stessa soglia, e scelta manuale simulata con i rettangoli di progetto. Nessuna misura su utenti. Possibile alternativa [PP-DocLayoutV3](https://huggingface.co/PaddlePaddle/PP-DocLayoutV3) per poligoni e ordine di lettura, da verificare sui moduli. Nessuna inferenza remota.

## Validazione congelata

Stesse definizioni di Regioni, IoU ≥0,5 uno a uno, griglie centrate nei moduli per i falsi positivi. Entro ogni selezione ritaglio sui token con 90 px sui quattro lati anche per i separatori. Associazioni per etichetta, colonna e valore esatto. Complete richiede matrice e contenuti, classificazione delle intestazioni misurata a parte. IoU media dei passaggi con zeri. FN ed eccessi sono successivi alla struttura.

| Metodo | Struttura /9 | Adiacenze giuste / proposte su 118 | Titoli /9 | Celle /86 | Complete /9 | Valori /35 | FN / eccessi | Moduli /4 | IoU % |
|---|---:|---:|---:|---:|---:|---:|---:|---:|---:|
| Righe |3|46/46|3|33|3|16|6/0|0|23,4|
| Selezione TATR |6|108/120|6|78|6|33|0/0|0|58,6|
| Selezione separatori |0|0/0|0|0|0|0|9/0|0|0|
| Selezione Plus |0|68/120|0|0|0|30|2/0|0|53,6|
| DETR TATR |3|76/90|4|52|3|22|3/4|2|41,4|
| DETR Plus |1|58/89|0|9|0|22|4/4|2|40,6|
| Heron Plus |0|68/120|0|0|0|30|2/2|2|53,6|
| Fast |0|0/0|0|0|0|0|9/0|0|0|

Heron propone 10 rettangoli, 7 abbinati, DETR 21 e 6. Heron perde le due tabelle senza bordi. Entrambi producono griglie sui due moduli bordati. In Regioni Heron Plus 1/9 complete, 20/32 valori, 3/4 moduli contro DETR Plus 1, 24 e 4. Selezione Plus 1 e 21, TATR 4 e 27. In Matrici selezione Plus 0/8 e 31/36 contro TATR 5 e 36. Ripetuti righe, Fast, selezione e localizzatore TATR sulle venti note, 80/80 testi, azioni e passaggi con coordinate invariati. Replay su 230 mappe congelate identico a lab.UnUVbV. Restano Gesso, Bronzo, Rafia, Cotone, ricevuta obliqua e livelli parziali. Nessun nuovo tentativo di deduplicazione.

## Dopo la validazione · esplorazione

La riga aggiunta in testa da Plus sposta tutte le celle. Il margine sul testo può troncare il bordo destro. Sulle stesse dieci pagine ormai note cambiamo solo il ritaglio, usando l'intero rettangolo selezionato o proposto, estremi inclusi. Stesso testo Latin verificato. Nessuna nuova indicizzazione di questa variante.

| Metodo | Struttura | Adiacenze | Titoli | Celle | Complete | Valori | FN / eccessi | Moduli | IoU % |
|---|---:|---:|---:|---:|---:|---:|---:|---:|---:|
| Selezione TATR |4|114/156|5|76|4|28|0/0|0|69,5|
| Selezione separatori |5|97/103|6|72|5|29|2/0|0|77,1|
| Selezione Plus |9|118/118|0|82|7|34|0/0|0|95,2|
| DETR Plus |5|77/77|0|53|4|22|4/4|2|35,4|
| Heron Plus |6|98/100|0|67|5|28|2/3|2|74,0|

Con Plus e selezione ideale, IoU media delle 86 celle 85,9%, minima 61,5%, tutte ≥50% rispetto ai rettangoli di stampa anche dopo prospettiva. Entrambe le unioni verticali e quella orizzontale corrette, vuoto conservato. A p. 3 Turni finisce con Alba e a p. 4 Tratta con Biella. Verificare su nuove pagine l'assegnazione per sovrapposizione rispetto ai centri e la classificazione delle intestazioni. Nessun automatismo giustificato.

## Ricerca, errori e percorso

Unioni, 54/56 citazioni per ogni variante Latin, 10/10 sequenze numeriche, 9 testi esatti, zero revisioni e astensioni. Ufficio diviso in «U fficio» e Stato rifiutato dal motore di ricerca come privo di termini utilizzabili. Conserviamo il secondo errore nel denominatore dopo che aveva interrotto il primo indice. Fast 25/56, 2/10 sequenze, otto errori numerici silenziosi e zero revisioni. Nessun controllo intercetta gli errori di struttura. Su Regioni le due varianti automatiche Plus scendono a 56/57, Pera a p. 9 presente nei passaggi ma senza riscontro nella ricerca del laboratorio. Restano da isolare ranking e tokenizzazione. Verifiche su copie nello stesso indice, limite 300, controllo di pagina, documento e corpo. Originali e passaggi invariati.

Documenti → Confronto motori OCR → Unioni → Prova esplorativa · rettangolo intero. I passaggi esplorativi sono visibili solo nel confronto. Per il percorso indicizzato p. 1 → Selezione · SLANet_plus → Opale. Chrome Playwright verificato fino a Opale 357 6248, Visite spostato e bordo destro parzialmente escluso dal riquadro. Verificato anche Apri originale p. 2 senza passaggi. Non rielaborare le copie statiche.

## Risorse locali

M4 24 GiB, ORT e worker su CPU, un thread richiesto, prima fattura da nuovo processo e altre due nello stesso processo. Freddo include avvio, cache disco libera. **Un solo giro** accettato per ciascun profilo, CPU di sistema 30,9–44,5%, escluso 63,9%. Repliche interrotte dopo carico elevato persistente. Nessuna stima affidabile delle piccole differenze. Picchi RSS in MiB. Lotto di 30 pagine più avvio e visore Chrome su misto con worker sulla fattura misurati separatamente a carico variabile, anche durante l'indicizzazione in un processo esterno. Il picco aggregato campionato somma server, browser e worker simultanei, può contare pagine condivise e perdere picchi brevi.

| Profilo | Freddo ms | Seconda | Terza | CPU s cumulata | Worker | Lotto | Visore con worker |
|---|---:|---:|---:|---:|---:|---:|---:|
| Fast |331|105,4|110,3|0,443|119|124|898|
| Righe |1466|294,6|236|1,435|256|265|1027|
| Selezione separatori |1456|313,2|250,3|1,452|257|281|1029|
| Selezione Plus |1471|350,2|287,8|1,586|368|383|1093|
| Selezione TATR |1839|682,5|525,1|2,434|575|607|1228|
| DETR TATR |1788|818|770,8|3,115|616|784|1161|
| DETR Plus |1907|573,6|513,2|2,398|548|590|1221|
| Heron Plus |2004|762,8|652,1|2,867|660|755|1419|

Visore senza OCR 786 MiB. Fast riferimento consumi. Pressione kernel 2 prima della prova e in 120/120 campioni da un secondo durante il lotto, CPU 36,5–93,9%, 4646–6052 MiB disponibili, swap usato 8958–8998 MiB e 6750208 byte scritti rilevati sull'intero sistema. Nessuna attribuzione causale. Il launcher suggerisce di rimandare. Con limite sperimentale di 400 MiB sul percorso CLI a freddo, raster, indice senza embedding e ricerca Quaderno, Fast termina a 144 MiB, righe 284, separatori 280, Plus 327. Stop campionato per selezione TATR 418, DETR TATR 407, DETR Plus 417, Heron Plus 422.

Docker inattivo. Nessuna prova fisica su macchina piccola. Il limite sul processo non riproduce la pressione dell'intero dispositivo. Separare le verifiche di apertura e correzione senza OCR, indicizzazione con e senza embedding, Fast, Latin, struttura su richiesta e localizzazione automatica. Ripetere a 2 CPU con 4 e 8 GiB, includendo annullamento e swap. Nessun minimo stabilito. Mantenere la scelta tra app senza OCR, locale leggero, avanzato e API solo su esplicita autorizzazione.

## Riproduzione

Preparare [Regioni](ocr-regions.md), scaricare dai due repository ufficiali sopra inference.onnx come target/motori/sla.onnx (7.782.138 byte) e model.onnx come heron.onnx (171.220.471). Entrambe le schede dichiarano Apache-2.0. Verificare avvisi e diritti dell'intero pacchetto prima della distribuzione. ORT MIT, OpenCV Apache-2.0, ambiente Python 263 MiB, root indice 30 MiB. Nessuna nuova libreria di prodotto. Tenere pesi e runtime facoltativi separati, con hash, installazione esplicita e verifica offline.

Con NODE_PATH per Playwright usare `OCR_SPANS=1 fnm exec --using=24 scripts/ocr-tables.sh target/lab.AwRZBw target/lab.VvEWbr`. Verificato per fasi, senza nuovo audit RTen. Worker e indice con rete negata, browser su loopback. Il percorso completo richiede tre ripetizioni accettate. Per il giro singolo conservato qui quiet.log contiene il primo ciclo completo con i tentativi scartati di quel ciclo e il file vuoto single-round segnala la numerosità al valutatore. Per le celle usare `target/motori/.venv/bin/python crates/engramma-docs/tests/ocr/celle_unioni.py target/lab.YLXxcB`. Per disegnare le regioni sul sintetico `OCR_ROI_CROP=1 scripts/ocr-select.sh target/lab.YLXxcB 3`, Spazio conferma, Esc termina. Finestra Cocoa non verificata manualmente.
