# Struttura delle tabelle · 16 dicembre 2026

Obiettivo della prova è citare il valore nella riga e nella colonna giuste, evitando di trasformare moduli in tabelle. Nessun cambio all'importazione ordinaria. Una singola regione candidata per pagina sintetica, senza ricerca della tabella nel documento. Nessun modello scelto.

## Ricerca prima della prova

- [Camelot 2.2.0](https://camelot-py.readthedocs.io/en/latest/user/how-it-works.html) distingue Lattice (erosione e dilatazione), Network (allineamenti) e combinazioni. Qui sperimentiamo l'apertura morfologica sulla scansione e la confrontiamo con le righe Rust esistenti. Non abbiamo installato Camelot.
- [Table Transformer, PubTables-1M e GriTS](https://github.com/microsoft/table-transformer), repository MIT archiviato. Righe, colonne, intestazioni e celle estese predette da pixel, senza generazione del testo. GriTS allinea matrici, mentre qui misuriamo adiacenze posizionali e associazioni per nome. La [conversione ONNX Xenova](https://huggingface.co/Xenova/table-transformer-structure-recognition/tree/5387550de655512721e1b88e4e42117001ba4813) permette di provare su CPU lo stesso grafo quantizzato con due runtime.
- [PaddleOCR 3.x v2](https://www.paddleocr.ai/latest/en/version3.x/pipeline_usage/table_recognition_v2.html) distingue modelli per tabelle con e senza bordi. Per SLANet_plus gli autori riportano 6,9 MB e 41,80 ms di inferenza CPU ad alte prestazioni. Benchmark esterno, non confrontabile con la nostra pipeline. Candidato compatto da provare dopo aver separato la decisione modulo/tabella dal riconoscimento su ritaglio.
- [Omografia OpenCV](https://docs.opencv.org/4.x/da/d54/group__imgproc__transform.html) da quattro corrispondenze. Basta per il piano se troviamo gli angoli. Per pagine curve valutare [UVDoc](ocr-db.md) e conservare una mappa inversa per le citazioni. Qui rettifichiamo la maschera dei bordi e proiettiamo i centri dei testi già letti. Nessun secondo OCR.
- [RTen 0.28.0](https://docs.rs/crate/rten/0.28.0) supporta [ConvInteger e MatMulInteger](https://github.com/robertknight/rten/blob/main/docs/quantization.md), presenti nel grafo. Confronto di compatibilità con ONNX Runtime. Non abbiamo quantizzato il riconoscitore Latin.

## Protocollo Engramma

Le 230 pagine [precedenti](ocr-db.md) restano esaminate. Riprese solo Griglie 1–4 per sviluppo. Testo, decisioni e passaggi del riferimento allineato coincidono con replay, detection completa e indice precedenti. Sul foglio intero a p. 1 la cornice produceva colonne spurie e il modello aggiungeva righe. Prima della validazione abbiamo limitato la regione ai testi più 90 pixel, mantenendo tutta la larghezza per cercare i bordi. Entrambi recuperano Alba 40,26, Dalia 08,41 e Tulipano 72,19. Sullo sviluppo le righe restano migliori con 3/4 tabelle e 25/28 associazioni, contro 2 e 11 per i separatori e 2 e 16 per il modello.

Dieci pagine nuove Matrici, ora esaminate, per 240 sintetiche distinte. Contenuti, impaginati e prospettive definiti in matrici.py. Arial e Georgia. Una tabella a due colonne, una con due vuoti, un titolo unito orizzontalmente, una con titoli su due linee nella stessa cella, una con sole orizzontali, una senza bordi, due prospettive, poi due moduli chiave-valore di cui uno a griglia completa. Non ci sono negativi senza testo. Pochi esempi correlati, nessuna fotografia reale o unione verticale. Le risposte servono solo per la valutazione.

- Fast e Latin usano il raggruppamento precedente. Latin con separatori e Latin con modello ripetono lo stesso OCR con detection e righe Rust, verificati testo e azione identici. In assenza di struttura restituiscono le singole righe. Nessuna correzione automatica. Il Markdown rappresenta l'estensione con una posizione vuota. La distinzione è nei metadati di prova.
- Separatori, grigio ≤204, contorno maggiore convesso quadrangolare almeno 6% della fascia, rettifica, apertura su almeno 24 pixel o un sesto del lato, proiezioni oltre il 25%. Divisore presente su meno di metà della riga indica unione. Prima riga assunta come intestazione. Il modello usa grigio replicato RGB, ridimensionamento bilineare 800/1000, normalizzazione della scheda e soglia softmax >0,5, confini tra intervalli contigui, unioni orizzontali e intestazioni dalle classi predette. Entrambi assegnano ogni centro alla cella più vicina per intervalli, saturando ai bordi. Possibili inclusioni estranee. Adattatore semplificato, nessuna replica del postprocessing ufficiale.
- Struttura esatta se dimensioni e unioni coincidono. Adiacenze dirette destra e basso tra celle identificate per posizione di origine, inclusi vuoti, eliminati duplicati. Conteggi sulle sole tabelle attese. Intestazione esatta per contenuto, estensione e una riga di titolo. Celle posizionali, esclusa la posizione coperta. Completa se matrice e unioni coincidono. Associazione per tupla nome della riga, indice colonna, valore esatto con molteplicità, indipendente dallo slittamento verticale. IoU media del primo passaggio tabellare rispetto al rettangolo esterno della griglia di progetto, zero se assente. I limiti dei testi sono spesso più stretti dei bordi. Nessuna IoU di cella.

## Validazione locale · Matrici

| Metodo | Struttura /8 | Adiacenze corrette / proposte / attese | Titoli /8 | Celle /82 | Complete /8 | Valori /36 | Moduli FP /2 | Assenti /8 | IoU % |
|---|---:|---:|---:|---:|---:|---:|---:|---:|---:|
| Righe |3|56/58/112|2|31|2|22|0|4|30,5|
| Separatori |5|75/75/112|4|52|4|24|1|3|62,2|
| Table Transformer ORT |6|111/116/112|6|74|5|36|2|0|55,0|
| Fast |1|17/17/112|1|12|1|6|0|7|7,6|

Latin in tutte le varianti 9/10 testi normalizzati, CER medio 2,9%, 10/10 sequenze numeriche, zero errori numerici silenziosi, revisioni e astensioni, un testo errato mantenuto. Fast 3/10, CER 64,9%, 3/10 sequenze, un errore numerico silenzioso, una revisione e cinque astensioni. Ricerca testuale top 300 per prima parola di ogni riga attesa con riscontro nel corpo, documento e pagina citati, 40/40 Latin e 13/40 Fast. Non verifica il valore. La simulazione di revisione usa solo segnali OCR, ignora struttura e disaccordi. Nessuno dei falsi positivi strutturali Latin viene segnalato.

Solo i separatori distinguono l'unione p. 3, entrambi i metodi visivi recuperano i due vuoti p. 2. A p. 4 Latin riordina «locale Servizio» e «mese Ore». A p. 6 il modello aggiunge una riga vuota ma conserva i tre valori. A p. 8 solo il modello recupera la tabella completa. Nessun automatismo giustificato. Prossimo confronto proposto tra localizzatore di tabelle e selezione esplicita dell'utente, includendo moduli visivamente identici, pagine miste e nuovi casi indipendenti. Restano Gesso, Bronzo, Rafia, Cotone e la ricevuta obliqua.

## Risorse e distribuzione

MacBook Air M4, 24 GiB, CPU, un thread richiesto. Mediane di tre processi alternati sulla stessa fattura, detection inclusa, carico sistema 26–45,2%, esclusi due giri oltre 50%. Avvio fino alla prima risposta, poi seconda e terza lettura in ms, CPU totale e picco RSS. Cache e temperatura non controllate. Ultime due colonne separate con carico variabile, lotto di 14 più prima lettura e visore su misto.pdf con worker sulla fattura. RSS aggregata campionata come in [DB](ocr-db.md), possibili duplicazioni e picchi persi.

| Metodo | Freddo | Seconda | Terza | CPU s | MiB | Lotto MiB | Visore MiB |
|---|---:|---:|---:|---:|---:|---:|---:|
| Righe |1189|291,7|235,9|1,358|257|249|1029|
| Separatori |1229|311,2|249,0|1,364|258|249|1027|
| Table Transformer ORT |1557|639,6|540,8|2,332|576|620|1224|
| Fast |282|104,3|107,0|0,434|119|126|898|

Visore senza OCR 793 MiB (54 server, 739 Chrome), precedenti 794, 804, 789. Import nativo, indice senza embedding e ricerca fino a 57 MiB CLI nella [prova precedente](ocr-crops.md). Percorso CLI con raster, OCR, indice e citazione Quaderno, secondi reali / CPU / MiB. Righe 1,64 / 1,15 / 275, separatori 1,84 / 1,41 / 289, modello 1,98 / 1,58 / 472, Fast 0,80 / 0,63 / 142. Con stop campionato a 200 MiB solo Fast termina. A 320 termina anche Latin con e senza separatori, modello fermato a 389. A 512 terminano tutti su questa singola fattura. Il lotto del modello supera 512.

Durante e a cavallo dei due ultimi limiti, 18 campioni reali di un secondo, pressione kernel sempre 1, 6006–6538 MiB disponibili, swap occupata 6483 MiB senza nuove scritture, CPU 24,2–47,8%. Nessuna pressione elevata osservata. Stop a posteriori con sforamento, nessuna emulazione di hardware ridotto. Prossima prova su macchina piccola o VM con RAM e CPU limitate, separando apertura, correzione, indicizzazione, embedding e worker su lotti prolungati. Registrare pressione, swap, latenza interattiva e annullamento del solo worker. Nessun minimo stabilito. Sonda e simulatore sperimentali limitati ai profili Fast e Latin allineato, suggerimento manuale e istantanea datata. Mantenere sempre il percorso senza OCR, locale leggero, avanzato e API solo su autorizzazione. Nessun invio o attivazione.

### Runtime Rust

RTen release e ORT 1.32.0 CPU sullo stesso grafo e sugli stessi 14 tensori più prima lettura, nessun cambio di classe sopra soglia, Markdown, unioni o intestazioni. Scarto assoluto massimo logits 2,70 e coordinate normalizzate centro/dimensioni 0,4082 su tutte le proposte, 0,00502 sulle selezionate. Coordinate non identiche. Il confronto non misura il percorso integrato RTen né garantisce parità su altri impaginati.

Grafo 30.158.413 byte, binario sonda Rust 4,9 MiB, ambiente Python 263 MiB, root indice 12 MiB. RTen MIT/Apache-2.0, ORT MIT, OpenCV 5.1.0 Apache-2.0. Restano le [dipendenze del laboratorio](ocr-engines.md). Verificare licenza della conversione e dei pesi separatamente prima di distribuire. Nessun peso nel repository. Eventuale pacchetto opzionale per piattaforma, firmato, con verifica hash e prova a freddo offline.

### Riproduzione

Preparare [laboratorio DB](ocr-db.md), cache Cargo per rten e rten-tensor 0.28.0 e [model_quantized.onnx](https://huggingface.co/Xenova/table-transformer-structure-recognition/resolve/5387550de655512721e1b88e4e42117001ba4813/onnx/model_quantized.onnx) come target/motori/structure.onnx. Con NODE_PATH per Playwright e Chrome usare `fnm exec --using=24 scripts/ocr-tables.sh target/lab.AwRZBw`. Hash nello script. Generazione, OCR, indice, ricerca e replay RTen con rete negata. Browser su loopback. Il log RTen indica indice, scarti massimi logits e box, cambi di soglia, scarto box selezionati. Le righe changed segnalano cambi di contenuto o struttura. Il campionamento aggiuntivo della pressione usa risorse.py con la directory app.

Documenti → Confronto motori OCR → Matrici p. 1 → Latin · separatori → Menta. Verificati 32,81 nel lettore, i due falsi positivi p. 10 e Apri originale senza passaggi. Le copie sono statiche, non rielaborarle.

Secondo ciclo da indice nuovo. Identici 12 riepiloghi di qualità e 60 letture comprese le quattro di avvio per testo, decisione, passaggi con coordinate, unioni e intestazioni. Secondo visore senza OCR 791 MiB, con Fast 900, righe e separatori 1029, modello 1226. Le misure in tabella e nell'anteprima Matrici.command sono del primo ciclo.
