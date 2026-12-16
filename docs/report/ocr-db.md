# Mappe DB, orientamento e righe · 16 dicembre 2026

Obiettivo della prova è associare ogni numero alla riga corretta, con citazione sull'originale e costi sostenibili su CPU. Nessun motore scelto. La prova riguarda copie isolate di immagini sintetiche.

## Ricerca prima degli esperimenti

Fonti primarie consultate il 16 dicembre. Risultati pubblicati, esterni a Engramma.

- [CRAFT](https://github.com/clovaai/CRAFT-pytorch) (CVPR 2019, [codice MIT](https://github.com/clovaai/CRAFT-pytorch/blob/master/LICENSE)) stima regioni dei caratteri e legami fra caratteri. Potrebbe separare cifre contigue e recuperare celle piccole. Richiede nuove mappe e una verifica dei pesi. A parità di mappe DB si può invece cambiare lo stimatore di orientamento. Qui confrontiamo asse principale e area minima, senza addestramento.
- [UVDoc in PaddleOCR 3.x](https://www.paddleocr.ai/latest/en/version3.x/pipeline_usage/doc_preprocessor.html) rettifica un'intera pagina deformata. Gli autori riportano 30,3 MB, 869,82 ms CPU in modalità ad alte prestazioni e CER 0,179. Numeri non confrontabili con il nostro M4. [Codice PaddleOCR Apache-2.0](https://github.com/PaddlePaddle/PaddleOCR), da verificare separatamente i diritti sui pesi specifici. Per fogli piani confrontare prima un'omografia da quattro angoli stimati, con proiezione inversa delle ancore. Per fogli curvi serve la mappa inversa locale. Qui isoliamo l'inclinazione nel solo raggruppamento, evitando un secondo ricampionamento.
- [Table Transformer e GriTS](https://github.com/microsoft/table-transformer) (MIT, repository archiviato il 21 settembre 2026). Localizzare righe, colonne e celle estese indipendentemente dal testo consentirebbe di misurare struttura e contenuto anche su griglie incomplete. Serve una prova anche su fatture italiane e campi chiave-valore. Il punteggio posizionale attuale penalizza tutte le righe dopo un'intestazione persa.
- [RTen 0.28.0](https://docs.rs/crate/rten/0.28.0), [MIT e Apache-2.0](https://github.com/robertknight/rten), runtime ONNX Rust. Le [note sulla quantizzazione](https://github.com/robertknight/rten/blob/main/docs/quantization.md) indicano ottimizzazioni ConvInteger e MatMulInteger con attivazioni u8 e pesi i8, istruzioni Arm dot product e x86 VNNI. Prossimo confronto possibile con tract, prima FP32 e copertura operatori, poi quantizzazione del solo riconoscitore sugli stessi ritagli, includendo virgole, zeri e separatori. Verificare memoria, conversione e avvio offline. Nessuna inferenza locale con questi quattro progetti in questa prova.

## Protocollo Engramma

Stesse definizioni di [Ritagli](ocr-crops.md). Prima della lettura si sono separati 218 casi già noti e Griglie, 12 pagine nuove, due negativi, sei prospettive sintetiche sulle pagine pari, quattro tabelle di 2, 4, 5 e 3 colonne. Bordi arancio o azzurri, griglie complete o parziali, Verdana e Trebuchet MS. Font, struttura e trasformazione confusi. Dopo la prova Griglie è esaminato. Nessuna taratura sulle risposte. Le risposte servono solo per la valutazione. Nessuna foto reale. Priorità a errori numerici silenziosi, tabelle complete, citazioni e costo di revisione. Una trascrizione esatta può avere una tabella sbagliata.

Conservate le 218 mappe, estese solo per i nuovi raster. Sei configurazioni. Fast legge le immagini. Latin v5 tract con lato detector massimo 960, ritagli Rust e resize OpenCV. Per diretto Python, DB Rust e righe allineate, ripetuto il ciclo con detection sulle 230 pagine più la fattura iniziale. Testi, azioni e passaggi coincidono con i rispettivi replay. Il diretto riproduce il vecchio frozen_db per tutti i casi precedenti. Il titolo PDF automatico di Pillow interrompeva l'import di prova che cerca il nome del file. Rigenerato il solo sintetico senza titolo, verificati i 12 PNG identici byte per byte e ricominciato da un indice vuoto.

### Geometria

- db.rs applica soglia > 0,3 e dilatazione 2×2. Visita iterativa a otto vicini, punti di frontiera delle componenti e inviluppo convesso. I fori non generano candidati autonomi. Il limite di 1000 componenti in scansione inversa può tagliare regioni diverse da RETR_LIST. Il minimo è cercato su ogni direzione del contorno convesso, costo quadratico nei vertici. Scoring sui centri pixel interni anziché maschera fillPoly intera, soglia 0,5. I contributi individuali di scoring e contorni non sono isolati dai soli risultati finali.
- Espansione diretta di 1,6 × area / perimetro, senza Pyclipper né secondo fit. Lato minimo 3 prima, 5 dopo. Proiezione in f64, pari più vicino o troncamento, clipping entro l'immagine, esclusione dei quadrilateri degeneri. Ordine per y, catena di distanze inferiori a 10 px e poi x. Il ramo PCA usa l'autovettore principale della covarianza dei pixel di frontiera al posto dell'area minima.
- Raggruppamento Rust dopo la lettura, sovrapposizione con la prima regione della riga. La variante allineata ruota il sistema di coordinate dell'angolo mediano dei lati superiori, ordina per quota proiettata e usa la stessa sovrapposizione. Nessuna modifica ai pixel o ai rettangoli citati. L'ordinamento orizzontale, la regola di almeno tre colonne e la creazione dei passaggi restano Python. Una sola inclinazione può fallire su colonne indipendenti, testo verticale e deformazioni locali.

Confronto con diretto Python, abbinamento univoco a IoU decrescente ≥ 0,5 senza usare il testo. Coordinate sul raster orientato. Scarto massimo tra vertici con lo stesso indice in pixel. IoU relativa al riferimento, non accuratezza rispetto all'inchiostro.

| Campione e metodo | Abbinati | Identici | IoU media % | Minima % | p95 px | Max px |
|---|---:|---:|---:|---:|---:|---:|
| 218 · Rust |486/486|484|99,994|98,53|0|1|
| 218 · troncamento |486/486|20|97,91|86,16|1,41|1,41|
| 218 · PCA |485/486|58|97,07|69,89|9,29|982,40|
| Griglie · Rust |60/60|60|100|100|0|0|
| Griglie · troncamento |60/60|0|97,88|95,52|1,41|1,41|
| Griglie · PCA |60/60|3|94,62|72,84|14,46|21,93|

Per Rust variano due passaggi di ruotata e sinistra. PCA ha un riquadro per parte senza abbinamento in Collaudo p. 11. Lo scarto estremo riguarda il negativo diagramma, dove cambia anche il primo vertice. Conteggio di riquadri invariato per metodo. Nessun test di parità universale.

## Risultati locali

Ricerca testuale top 300 su tutte le copie, incluse quelle con proposta di revisione o astensione. Corrispondenza nel corpo con documento e pagina citati. Le query delle nuove tabelle cercano la prima parola di ogni riga. Una citazione valida può quindi rimandare a numeri sbagliati. Errori silenziosi su pagine mantenute dalla simulazione, separatori decimali con virgola, barre e zeri significativi come in confronto.py. Rumore è testo presente su negativi, FP negativi mantenuti, FN positivi scartati. IoU media del miglior passaggio su 32 righe con riferimento visivo, di cui sei nuove isolate con intensità sotto 70 per escludere i bordi. Nessuna IoU di cella.

### Regressione · 218 pagine, 168 positive, 50 negative, 127 numeriche

| Metodo | Esatte | CER % | Silenziose | Numeri | Num. sil. | Rumore | FP | FN | Revisioni | Celle /235 | Tabelle /19 | IoU % | Citazioni /242 |
|---|---:|---:|---:|---:|---:|---:|---:|---:|---:|---:|---:|---:|---:|
| Diretto Python e DB Rust |139|11,5|11|107|9|5|0|14|6|201|13|41,7|218|
| Troncamento |138|11,8|12|107|9|6|0|15|5|191|12|41,8|218|
| PCA |140|11,5|10|109|7|11|0|15|8|199|13|40,2|219|
| Righe allineate |141|11,0|9|108|8|5|0|14|6|204|14|41,7|218|
| Fast |123|19,9|13|91|11|43|7|30|34|195|12|73,0|196|

### Griglie · 12 pagine, 10 positive con numeri, due negative

| Metodo | Esatte | CER % | Silenziose | Numeri | Num. sil. | Rumore | FP | FN | Revisioni | Celle /54 | Tabelle /4 | IoU % | Citazioni /22 |
|---|---:|---:|---:|---:|---:|---:|---:|---:|---:|---:|---:|---:|---:|
| Diretto Python e DB Rust |8|8,5|2|8|2|0|0|0|0|19|1|48,1|22|
| Troncamento |8|8,5|2|8|2|0|0|0|0|19|1|48,0|22|
| PCA |8|8,2|2|8|2|0|0|0|0|25|1|47,4|22|
| Righe allineate |10|0|0|10|0|0|0|0|0|46|3|48,1|22|
| Fast |5|31,7|3|6|2|0|0|1|1|7|0|92,9|10|

In totale le righe allineate portano da 220 a 250 celle su 289 e da 14 a 17 tabelle su 23, mantengono le stesse 240/264 citazioni e sei revisioni. Tre pagine in meno con sequenza numerica silenziosamente errata, da 11 a 8 su 137. Nessuna regressione numerica da sequenza esatta a errata con il solo allineamento. I conteggi non sono stime sul traffico reale.

- Griglie p. 2 e 4 passano da 0/16 e 4/15 celle a due tabelle esatte. A p. 3 la griglia di cinque colonne è già completa. A p. 1 tutte le parole sono corrette ma le due colonne restano coppie chiave-valore, 0/8 celle. Non abbassare indiscriminatamente il numero minimo di colonne.
- Prospettiva torna completa. Ricevuta obliqua ha la sequenza giusta, ma il titolo delle colonne resta un passaggio separato e Tazza diventa l'intestazione. Il confronto posizionale dà 0/16 nonostante tre righe dati leggibili.
- Restano otto pagine numeriche mantenute per errore. Degradata e Nuovi pp. 10 e 20 con separatori o numeri persi, Sviluppo-3 p. 5 con 168 per 318, Verifica-3 p. 5 senza 926, Collaudo p. 11 senza il 9 di Gesso, Prova p. 5 con ∞ per 8 di Rafia e 4 6 per 46 di Cotone, p. 11 con 8 per 6 di Bronzo. PCA recupera Gesso e la sequenza di Nuovi p. 20 ma perde la tabella di sinistra e aumenta il rumore. Nessuna applicazione automatica né nuovo tentativo Tiny.
- Prossimo confronto proposto prima di aggiungere regole, ricostruire la griglia dai separatori visivi e confrontarla con la struttura da testo e con un modello dedicato. Misurare separatamente adiacenze, intestazioni, celle unite o vuote e associazioni numero-riga. Aggiungere negativi chiave-valore e nuove verifiche indipendenti.

## Risorse locali

MacBook Air M4, 24 GiB, macOS arm64, solo CPU, un thread richiesto per runtime e librerie. Tre giri alternati, fattura identica per processo, mediana di tre processi per configurazione. Escluso un giro Fast al 54,2% di CPU di sistema, accettati 18 al 21–49,5%. Nessuna regolazione di cache o temperatura. Freddo da avvio Python a prima risposta, caldo seconda e terza lettura, CPU cumulata del worker, picco RSS. Detection inclusa. Differenze piccole o sul solo avvio sono inconcludenti.

| Metodo | Freddo ms | Seconda ms | Terza ms | CPU s | MiB |
|---|---:|---:|---:|---:|---:|
| Diretto Python |1277|290,4|236,9|1,354|258|
| DB Rust |1177|298,6|234,2|1,318|258|
| Troncamento |1183|292,2|248,5|1,310|259|
| PCA |1021|295,0|239,0|1,324|260|
| Righe allineate |1255|295,2|236,6|1,336|258|
| Fast |293|104,8|105,5|0,438|119|

Altre misure con carico variabile, compresa ricerca durante il lotto e build durante parte del visore. Lotto completo con detection, 230 pagine più la fattura iniziale. CLI debug da init alla citazione Quaderno con raster e indice, RSS gruppo ogni 10 ms. Visore con misto.pdf già aperto, server debug, Chrome dedicato e worker su fattura prerasterizzata, campionamento simultaneo ogni 20 ms circa. RSS sommata può duplicare memoria condivisa e perdere picchi. Esclusi monitor e Node. Colonne indipendenti.

| Metodo | Lotto CPU s | Lotto MiB | CLI s | CLI CPU s | CLI MiB | Visore e worker MiB |
|---|---:|---:|---:|---:|---:|---:|
| Diretto Python |28,77|273|1,66|1,07|275|1028|
| DB Rust |29,41|269|1,63|1,08|276|1033|
| Troncamento |–|–|1,65|1,07|272|1013|
| PCA |–|–|1,56|1,07|272|1041|
| Righe allineate |29,03|276|1,65|1,07|274|1036|
| Fast |21,28|158|0,79|0,57|142|898|

### Per funzione, ipotesi e limiti

- Senza OCR, visore 794 MiB (54 server, 740 Chrome), precedenti 804 e 789. [Import nativo, indice senza embedding e ricerca](ocr-crops.md) avevano picchi CLI fino a 57 MiB. Mancano misure su embedding, correzioni, documenti lunghi, macchine piccole, quote e pressione sostenuta. Nessun minimo hardware deducibile.
- Fast resta riferimento leggero. Con stop sperimentale dopo il superamento di 200 MiB sul gruppo CLI termina a 144 MiB. Le altre configurazioni vengono fermate tra 217 e 225 MiB. Lo stop è campionato e può sforare. Nessuna simulazione di memoria fisica ridotta.
- Il profilo avanzato Latin con righe allineate è un candidato per ulteriori prove. risorse.py campiona un secondo sul Mac arm64 del laboratorio. Controlla presenza file, CPU, pressione kernel, variazione swap in uscita, memoria disponibile e disco della directory modelli. Propone di rimandare se mancano dati, pressione diversa dal livello 1, scritture swap, CPU oltre 50% o disco sotto 1 GiB. Tra i profili presenti prova a riservare 1 GiB più il doppio del picco del lotto, in ordine Latin, Fast, nessun OCR. Margini esplorativi, senza garanzia di avvio. Il campione incorporato indica CPU 27,3%, 6886 MiB disponibili, swap già occupata 6507 MiB senza nuove scritture osservate, 61158 MiB liberi su disco. Suggerisce una prova Latin. Il launcher ricalcola in terminale, l'app mostra l'istantanea datata e il simulatore manuale separato. Nessun cambio di configurazione.
- Prima di usarlo nel prodotto verificare lingua e integrità del pacchetto, quote di CPU e memoria effettive, spazio sui volumi di lavoro, carico prolungato e una pagina sintetica col visore aperto. Conservare scelta e annullamento del solo worker. Il percorso ordinario deve restare disponibile anche senza modelli. API facoltative disattivate, [confini e autorizzazioni](ocr-runtime.md). Nessun documento inviato, nessun servizio a pagamento attivato.
- Disco locale, 335328 byte per db.dylib ottimizzata senza nuove crate, 302000 per crop, circa 17 MiB per tract, 19 MiB per le mappe compresse, 71 MiB per la root di prova e 263 MiB di ambiente Python. Pesi Latin 12,13 MiB, Fast 6,5. [Licenze e dipendenze](ocr-engines.md) invariate, tract MIT o Apache-2.0, Tesseract e modelli Apache-2.0. Restano Python, NumPy, OpenCV, RapidOCR e dipendenze geometriche importate, Pillow, Poppler e font macOS per le prove. Nessun modello o runtime OCR aggiunto all'app ordinaria. Verificare licenze dei pesi, dizionari, dipendenze transitive e pacchetti opzionali firmati per piattaforma, con hash e avvio a freddo senza rete.

## Riproduzione

Dopo provisioning come in [Ritagli](ocr-crops.md), conservare raster e percorsi in cases.json, runtime.dylib e i modelli locali. Con Chrome e NODE_PATH che risolve Playwright usare `fnm exec --using=24 scripts/ocr-db.sh target/lab.aEJ0g0`. Script verificato per fasi. Il controllo delle prestazioni richiede tre processi accettati per profilo. Se il carico non lo permette ripetere ripeti.py a macchina scarica. Da target/motori eseguire `.venv/bin/python -B ../../crates/engramma-docs/tests/ocr/risorse.py ../lab.results` con il percorso effettivo per rileggere le risorse. Nessun documento richiesto per la sonda.

Rete negata con sandbox-exec per generazione, OCR, indicizzazione e ricerca. Blob e passaggi originali verificati, 48 riepiloghi ricalcolati. Server di prova solo su loopback con aggiornamenti spenti. Nell'app Documenti → Confronto motori OCR → Griglie → p. 2 → Rust · righe allineate → Rovere. Controllati riquadro e riga Rovere 14 28 51. Verificati anche Prova p. 11, avviso numerico sul confronto, apertura dell'originale senza passaggi e simulatore a 200 MiB. Non rielaborare le copie di prova, si perdono i passaggi sperimentali.
