# Ritagli prospettici e seconda detection · 16 dicembre 2026

Obiettivo della prova è conservare numeri, ancore e citazioni riducendo le dipendenze native. Un esito interessante deve reggere anche su nuove pagine. Nessuna promozione automatica di un risultato sperimentale.

## Ricerca prima della prova

- [faster-paddle 1.0.4](https://pypi.org/project/faster-paddle/1.0.4/), 7 settembre, codice MIT, ORT 1.28.0 incluso nell'estensione, Tiny e Small inclusi, Medium scaricato a richiesta. Nel [sorgente 97b6b4c](https://github.com/cnmoro/faster-paddle/blob/97b6b4c33ba497bac136edd709b73eeb86f4b57f/src/cv.rs) ci interessano l'espansione analitica del rettangolo e l'omografia inversa bilineare con replica del bordo. Evitano rispettivamente l'offset poligonale e i 16 campioni della cubica. Provate separatamente le idee, senza importare il progetto. La nostra bilineare mantiene la griglia a 1/32 per isolare il kernel. Non è un benchmark del pacchetto.
- [imageproc 0.27.0](https://docs.rs/crate/imageproc/0.27.0/source/src/geometric_transformations.rs), MIT. Verificato il sorgente della crate. warp_into inverte Projection, warp_into_with ammette una mappa personalizzata, Border gestisce l'estensione. Bicubica a −0,5 in f32 con conversione al tipo del canale già dopo la prima direzione. Prima di considerarla equivalente verificare il doppio arrotondamento su u8 e il costo delle dipendenze con feature minime. Per isolare i fattori si è usato un kernel Rust autonomo.
- [RustO! 0.4.1](https://github.com/byrizki/rusto-rs/releases/tag/v0.4.1), 14 novembre, [codice MIT](https://github.com/byrizki/rusto-rs/blob/main/LICENSE). Alternativa a tract e ORT con rusto-nn, grafi MNN, FP16 e INT8. Verificare conversione Latin, copertura operatori, pesi e licenze esatti, memoria e stabilità dei separatori su CPU con un solo worker. Imporre provisioning esplicito offline prima di confrontare. Nessuna di queste tre librerie è entrata nel prodotto.
- [Benchmark pubblicati](ocr-engines.md) e [runtime](ocr-runtime.md) restano separati. I tempi pubblicati da Paddle su M4 (0,96 s Tiny) usano altro runtime e altri input. Tutte le tabelle sotto sono misure Engramma.

## Protocollo

[Metriche e soglie precedenti](ocr-engines.md) mantenute. MacBook Air M4, 24 GiB, macOS arm64, CPU. 206 raster di regressione identici per SHA-256. Prova separata, fissata prima delle letture, 12 nuove pagine sintetiche, 10 positive con numeri, due controlli grafici, due tabelle da 18 celle, margine sinistro di 8 px prima della conversione PDF. Courier New pulito e Arial Narrow degradato, font e degrado confusi. Schema affine ai test precedenti. Nessuna foto reale. Prova ora esaminata. Le righe di riferimento non entrano negli adattatori.

La metrica visiva sotto 128 falliva su Oblò, il cui minimo è 131. Su 631702 restava un pixel. Dopo la prima valutazione interrotta abbiamo escluso dal solo calcolo IoU tutte e quattro le nuove righe degradate, conservandole in ogni altra metrica. IoU su 26 righe complessive e quattro di Prova. Misurare in futuro sulla maschera prima del degrado. CER medio per pagina positiva. Silenziosi e numerici silenziosi contano pagine errate mantenute. FP e FN sono pagine negative mantenute e positive scartate. Ricerca testuale top 300 su tutte le copie, anche in revisione. Conta la corrispondenza nel corpo con documento e pagina citati. Rete negata con sandbox-exec per raster, OCR, indicizzazione e ricerca. App di prova su loopback separata. Controllati blob e passaggi originali.

### Totale · 168 positive, 50 negative, 127 numeriche, 19 tabelle

| Metodo | Esatte | CER % | Silenziose | Numeri | Num. sil. | Rumore | FP | FN | Revisioni | Celle /235 | Tabelle | IoU % | Citazioni /242 |
|---|---:|---:|---:|---:|---:|---:|---:|---:|---:|---:|---:|---:|---:|
| Latin OpenCV |139|11,5|11|107|9|8|0|14|7|173|11|42|218|
| Latin Rust |139|11,5|11|107|9|7|0|14|7|173|11|42|218|
| Rust + Tiny selettivo |140|11,5|6|107|5|7|0|14|19|191|12|42|218|
| Fast |123|19,9|13|91|11|43|7|30|34|195|12|73|196|
| Best |123|19,4|13|94|8|43|5|30|32|200|13|73|196|

### Prova · 10 positive, 2 negative, 2 tabelle

| Metodo | Esatte | CER % | Silenziose | Numeri | Num. sil. | Rumore | FP | FN | Revisioni | Celle /36 | Tabelle | IoU % | Citazioni /20 |
|---|---:|---:|---:|---:|---:|---:|---:|---:|---:|---:|---:|---:|---:|
| Latin OpenCV e Rust |7|2|3|8|2|0|0|0|0|23|0|55,6|19|
| Rust + Tiny selettivo |7|1,8|2|8|1|0|0|0|1|32|0|55,6|19|
| Fast |4|23,8|4|5|3|2|0|2|0|26|0|99,6|15|
| Best |6|23,5|6|6|2|2|0|2|0|28|1|99,6|16|

## Che cosa cambia i pixel

freeze.py congela le mappe DB e i quadrilateri ordinati del detector v5 960. 486 regioni, prima fattura extra esclusa. crop.rs proietta dal quadrato unitario al quadrilatero in f64. Base con dimensioni troncate, griglia 1/32, cubica −0,75, accumulo in virgola mobile, saturazione finale e bordo replicato. Dimensionamento, rotazione delle regioni verticali e orchestrazione in Python. Resize OpenCV a 48 px salvo variante esplicita, padding e CTC Latin tract comuni. Il replay base coincide con il percorso Rust completo su tutte le letture, azioni e passaggi del lotto. Le differenze residue con OpenCV possono includere quantizzazione dei pesi e precisione della matrice.

Prima riga rispetto a OpenCV, altre rispetto alla base Rust. Pixel diversi prima e dopo resize su 10.108.806 e 2.999.856 pixel rispettivamente, massimo sui canali. Testi, sequenze di numeri e passaggi (incluse coordinate) sono pagine variate.

| Fattore | Pixel crop | Pixel input | Max input | Testi | Numeri | Passaggi |
|---|---:|---:|---:|---:|---:|---:|
| Base Rust |338676|91096|5|5|0|5|
| Coordinate continue |186568|66445|5|3|0|3|
| Dimensioni arrotondate |0|7701|41|0|0|0|
| Bilineare |639285|237997|40|4|0|4|
| Bianco fuori immagine |0|0|0|0|0|0|
| Resize Rust bilineare a mezzo pixel |0|214833|1|8|2|8|
| Espansione DB diretta |—|—|—|13|4|146|

Per dimensioni arrotondate, 28 crop e 19 input cambiano forma e sono esclusi dal confronto pixel. Restano 7.902.858 e 2.877.024 pixel. Il bordo bianco non discrimina questi raster, il test unitario con bordo colorato esterno alla finestra distingue i due modi. Le cinque differenze della base sono su negativi della serie Verifica-4. Le stesse 199/222 citazioni di regressione e 19/20 di Prova. Uno scarto massimo di un livello nel resize basta a cambiare 8008s in 8208s e H82s) in He2s), entrambi già errati.

## Geometria DB e tabelle

Solo dopo i ritagli, sulle stesse mappe, RectangleDB sostituisce l'offset Pyclipper con espansione lungo i due assi di 1,6 × area / perimetro. Restano OpenCV e Python per contorni, punteggi, rettangoli e ordinamento. Stesso numero di box in tutte le pagine ma 151 pagine cambiano poligoni. Abbinamento univoco per massima IoU senza testo. Solo 56/486 identici, IoU media 96,54%, minima 88,34%, massimo spostamento di un vertice per regione mediana 1,41 px, p95 3,90 e massimo 5,39. In Prova 5/44 identici e IoU media 96,40%. Confrontare in seguito contorni e arrotondamento dell'offset separatamente prima di portare l'intero DB in Rust.

Tiny selettivo scatta su due righe consecutive allineate da almeno tre celle adiacenti a una riga con una colonna mancante. Soglie di struttura esistenti, distacco 4% e tolleranza 5% della larghezza. Si rilegge l'intera pagina con detector Tiny e recognition Latin, si aggiunge solo un candidato unico nella lacuna senza sovrapposizioni orizzontali con gli elementi della riga. L'intera pagina va in revisione anche se il secondo passaggio non aggiunge nulla. Nessun valore atteso usato per decidere.

12 attivazioni, di cui sette su trascrizioni già esatte, cinque con tabella già esatta. Quattro inserimenti. Collaudo p. 11 recupera Gesso 9 10,79. Prova p. 11 recupera Ferro 1 11,24 ma resta Bronzo 8 contro 6. Le celle corrette crescono anche perché si ricompone una tabella interrotta. Sulla prospettiva si duplica una quantità e si perde una sequenza numerica corretta. Sulla ricevuta obliqua si ripete Prezzo. Il calo da nove a cinque errori numerici silenziosi va letto insieme alle dodici revisioni aggiuntive e alle 107 sequenze corrette invariate. Nessun vantaggio nelle citazioni. Non applicare in automatico. Confrontare un modello di struttura o l'allineamento dopo rettifica con questo controllo prima di aggiungere regole.

## Ricerca sul replay

Su un secondo indice isolato, 218/242 citazioni per tutte le varianti tranne le coordinate continue, che perdono Glicine a Sviluppo-1 p. 4 (Glcine, 217/242, 138 esatte e 12 silenziose). Bilineare porta il rumore da 7 a 9. DB diretto scende a 5, revisioni 6, IoU passaggi 41,7%. Tutte conservano 107/127 sequenze esatte, 9 numeriche silenziose, zero FP e 14 FN. Le varianti del solo ritaglio mantengono 173 celle e 11 tabelle. DB diretto arriva a 201/235 e 13/19, grazie a ruotata e sinistra, due versioni dello stesso documento con testo già corretto. In Prova 33/36, nessuna tabella interamente esatta. Tornano il 7 di Seta e il numero di Ferro. Restano Rafia, Cotone e Bronzo. Le coordinate incidono anche sulla struttura indipendentemente dal testo.

## Consumi locali e requisiti per funzione

Processi CPU con un thread richiesto per runtime e librerie. ripeti.py, tre giri alternati, fattura scansione.pdf identica, mediana di tre processi per profilo. Freddo dall'avvio di Python a prima risposta, caldo seconda e terza lettura, CPU cumulata del worker, picco RSS. Primo tentativo scartato interamente per carico durante la ricerca. Dopo la ricerca esclusi 4/19 giri oltre il 50% di CPU di sistema, accettati 15 tra 24,9% e 49%. Cache del sistema e termica libere. La fattura completa attiva inutilmente Tiny in tutti i giri. Non attribuire significato a piccole differenze.

| Metodo | Freddo ms | Seconda ms | Terza ms | CPU s | MiB |
|---|---:|---:|---:|---:|---:|
| Latin OpenCV |1184|297|233,9|1,295|259|
| Latin Rust |1234|294,6|237,6|1,321|258|
| Rust + Tiny |1706|630,9|631,4|2,551|297|
| Fast |325|104,3|104,2|0,437|119|
| Best |378|180,2|178,1|0,674|159|

Prove separate a carico variabile, anche altri worker o ricerca concorrenti. Lotto di 218 pagine e prima fattura extra. CLI da init alla citazione Quaderno, campionamento ogni 10 ms. Visore con misto.pdf e worker su fattura già rasterizzata, picco simultaneo ogni 20 ms circa, Chrome dedicato, server debug, esclusi Node e monitor. RSS sommata può duplicare memoria condivisa e perdere picchi. Il valore 919 non prova un risparmio. Non sommare le colonne.

| Metodo | Lotto CPU s | Lotto MiB | CLI s | CLI CPU s | CLI MiB | Visore e worker MiB |
|---|---:|---:|---:|---:|---:|---:|
| Latin OpenCV |29,6|285|1,71|1,30|276|1033|
| Latin Rust |33,1|285|1,71|1,31|276|919|
| Rust + Tiny |33,8|311|2,23|1,83|321|1056|
| Fast |25,3|136|0,91|0,72|141|900|
| Best |31,7|183|1,07|0,89|195|951|

- Senza OCR, features.py, tre archivi isolati, mediane della CLI debug con campionamento ogni 5 ms inclusi figli. Init 60 ms e 32 MiB, import nativo misto.pdf senza embedding 102 ms e 41 MiB (massimo 57), ricerca Larice 60 ms e 32 MiB, ripetuta con nuovo processo 56 ms e 32 MiB. File della root 348.192 byte a vuoto, 742.723 dopo import. Visore separato 804 MiB (54 server, 750 Chrome), precedente 789 MiB. Mancano embedding, import lunghi e misure dei costi della modifica manuale.
- Con arresto sperimentale oltre 200 MiB sul gruppo CLI, Fast e Best terminano a 142 e 195 MiB, gli altri interrotti a 206–222. Non è un limite rigido. Mancano prove di pressione reale, hardware piccolo e build di distribuzione. Nessun minimo deducibile.
- Disco locale dei pesi Fast 6,5 MiB, Best 23,1, Latin 12,13, secondo detector Tiny altri 4,09. Libreria Rust dei ritagli 302.000 byte senza nuove crate, tract circa 17 MiB, ambiente Python comune 263 MiB, mappe compresse e poligoni circa 16 MiB. [Licenze e dipendenze](ocr-engines.md) invariate, modelli Apache-2.0, tract MIT o Apache-2.0. Restano OpenCV, RapidOCR, NumPy e librerie geometriche per la prova. Poppler esterno per i raster del laboratorio. Nessun runtime OCR incluso nell'app ordinaria. Verificare licenze transitive, dizionari, installer per architettura e avvio senza rete con pacchetti locali firmati e hash prima della distribuzione.

Il simulatore in Documenti accetta il budget residuo per il worker, suggerisce Latin per le citazioni se il picco del lotto vi rientra, altrimenti Fast o rinvio. È una prova di spiegazione all'utente. Per automatizzare la proposta servono misure locali alla richiesta, quote effettive di CPU e memoria, pressione e swap, disco libero per pacchetto e temporanei, lingua disponibile e calibrazione sintetica senza documenti. Riservare il margine per visore e import già attivi, misurare picchi concorrenti su più macchine e astenersi se i dati sono insufficienti. Separare profilo leggero, avanzato e nessun OCR, con scelta esplicita e possibilità di interrompere il solo worker. API facoltativa disattivata come da [architettura](ocr-runtime.md), mai fallback automatico. Nessun profilo applicato, invio o servizio attivato.

## Riproduzione

Dopo provisioning come in [ibrido](ocr-hybrid.md), mantenere i due laboratori iniziali. Le fasi sono state verificate separatamente. Sostituire i segnaposto con le directory stampate. I tempi dei replay escludono detection e condividono la cache, perciò l'app li nasconde.

```sh
export OCR_CROP=1 OCR_RUNTIME=1
fnm exec --using=24 scripts/ocr-engines.sh target/lab.documents target/lab.series
fnm exec --using=24 scripts/ocr-engines.sh --preview target/lab.replay
cd target/motori
src=../../crates/engramma-docs/tests/ocr
.venv/bin/python -B "$src/verifica_runtime.py" ../lab.results
.venv/bin/python -B "$src/verifica_runtime.py" ../lab.replay
.venv/bin/python -B -m unittest discover -s "$src"
.venv/bin/python -B "$src/features.py" "$CARGO_TARGET_DIR/debug/engramma"
.venv/bin/python -B "$src/ripeti.py" ../lab.batch
```

Per viewer.py e percorso.py usare le opzioni del rapporto precedente. Nell'app aprire Documenti → Confronto motori OCR. Prova p. 11 → Ferro. Collaudo p. 11 → Gesso. Risultati statici su copie, evitare Rielabora.
