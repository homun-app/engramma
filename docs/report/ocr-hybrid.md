# Rilevatore Tiny e riconoscitore Latin · 16 dicembre 2026

Il dato da recuperare è un valore nella riga e nella pagina giuste. Verificare sempre anche le celle. Una ricerca per nome può riuscire con la quantità assente.

## Ricerca prima della prova

[faster-paddle 1.0.4](https://pypi.org/project/faster-paddle/1.0.4/) del 7 settembre, codice MIT. Il [progetto](https://github.com/cnmoro/faster-paddle) documenta decodifica DB, rettangoli orientati, ritaglio prospettico e ordine di lettura in Rust senza OpenCV, con ORT. Separa la risoluzione di detection dai pixel originali e considera affinità e quote CPU. Approccio utile da confrontare con tract. Evitare il download al primo uso del modello Medium e il parallelismo automatico prima di misurare la RAM di più sessioni. [imageproc 0.27.0](https://docs.rs/imageproc/0.27.0/imageproc/geometric_transformations/index.html) offre trasformazioni proiettive e warp_into per destinazioni di dimensioni diverse. Verificare interpolazione, estensione dei bordi e arrotondamenti contro OpenCV. Nessuno dei due pacchetti è stato installato. I benchmark pubblicati in [ricerca precedente](ocr-engines.md) non entrano nelle misure locali.

## Perché due citazioni sono scomparse

Prova fattoriale su Nuovi, stesso ORT e stesso detector v5. O indica PNG originale 1500 × 2100, R il passaggio globale RapidOCR 3.10.1 a 1440 × 1984 prima del limite 960. Incrociamo sorgente del detector e griglia su cui DB proietta i poligoni e preleva i pixel. Stessa trasformazione prospettica. Valori trascritti per i due importi, nell'ordine Orzo e Riso.

| Detection | Ritaglio | p. 10 | p. 20 |
|---|---|---|---|
| O | O | 14.25 / 28.90 | 14.25 / 28,90 |
| O | R | 14.25 / 28,90 | 14.25 / 28.90 |
| R | O | 14.25 / 28,90 | 14.25 / 28,90 |
| R | R | 14.25 / 28,90 | 14,25 / 28,90 |

Input BGR identico, massimo scarto di normalizzazione del detector zero. A parità di griglia e sorgente le box coincidono con RapidOCR. Stesso testo con riconoscimento condiviso singolo e RapidOCR batch 1 o massimo 6 (due regioni effettive). Quindi a p. 10 basta cambiare uno dei due passaggi, a p. 20 occorrono entrambi. La combinazione O/R perde inoltre Riso a p. 20. Questi risultati spiegano le due differenze 167 → 165 su 188 query. Nessuna correzione globale dei separatori. Resta da distinguere il contributo subpixel del poligono da quello dell'interpolazione nella griglia.

## Campioni e metodo

[Protocollo, soglie, CPU e limiti della prova runtime](ocr-runtime.md) invariati. 194 raster di regressione identici byte per byte, incluso Collaudo. Riserva fissata prima delle letture, 12 pagine distinte, due negativi grafici, due tabelle a cinque righe, otto righe singole, Times New Roman pulito e Tahoma degradato. I contenuti sono nuovi, lo schema tabellare affine al precedente. Nessuna taratura. Nessuna foto reale. Riserva ora esaminata. Le citazioni contano anche le letture in revisione. Unità degli errori numerici silenziosi è la pagina mantenuta con sequenza di numeri diversa. La soglia comune non è calibrata.

### Tutti

| Motore | Esatte | CER % | Silenziose | Numeri | Num. sil. | Rumore | FP | FN | Revisioni | Celle | Tabelle | IoU % | Citazioni |
|---|---|---|---|---|---|---|---|---|---|---|---|---|---|
| Tiny → Latin | 128/158 | 13.1 | 12 | 98/117 | 9 | 5/48 | 0 | 17 | 3 | 165/199 | 14 | 37.7 | 194/222 |
| Latin | 132/158 | 12.1 | 8 | 99/117 | 7 | 8/48 | 0 | 14 | 7 | 150/199 | 11 | 39.5 | 199/222 |
| Tiny | 117/158 | 13.5 | 21 | 96/117 | 9 | 2/48 | 0 | 18 | 4 | 157/199 | 12 | 37.7 | 190/222 |
| Fast | 119/158 | 19.7 | 9 | 86/117 | 8 | 41/48 | 7 | 28 | 34 | 169/199 | 12 | 68.1 | 181/222 |
| Best | 117/158 | 19.1 | 11 | 88/117 | 6 | 41/48 | 5 | 28 | 32 | 172/199 | 12 | 68.1 | 180/222 |

### Riserva

| Motore | Esatte | CER % | Silenziose | Numeri | Num. sil. | Rumore | FP | FN | Revisioni | Celle | Tabelle | IoU % | Citazioni |
|---|---|---|---|---|---|---|---|---|---|---|---|---|---|
| Tiny → Latin | 10/10 | 0.0 | 0 | 10/10 | 0 | 0/2 | 0 | 0 | 0 | 30/30 | 2 | 33.7 | 18/18 |
| Latin | 10/10 | 0.0 | 0 | 10/10 | 0 | 0/2 | 0 | 0 | 0 | 30/30 | 2 | 34.6 | 18/18 |
| Tiny | 9/10 | 0.3 | 1 | 9/10 | 1 | 0/2 | 0 | 0 | 0 | 15/30 | 1 | 33.7 | 18/18 |
| Fast | 5/10 | 40.9 | 1 | 5/10 | 1 | 1/2 | 0 | 4 | 0 | 26/30 | 1 | 49.3 | 12/18 |
| Best | 5/10 | 40.1 | 1 | 6/10 | 0 | 1/2 | 0 | 4 | 0 | 29/30 | 1 | 49.3 | 14/18 |

17 tabelle in tutto, due in Riserva. IoU sulle 22 righe singole con riferimento visivo, di cui otto in Riserva. Verificati 30 riepiloghi e integrità di originali e passaggi. Ibrido con tract, detector Tiny e recognition Latin, stessi limiti e stessa geometria di prima. Collaudo p. 11 recupera Gesso 9 10,79. In Riserva p. 11 Tiny perde il 5 di Faggio pur trovando tutte le citazioni, Latin e ibrido lo mantengono. Su Nuovi p. 10 l'ibrido recupera Riso ma a p. 20 scrive 14.,25. Sulle 182 pagine storiche trova solo 160 citazioni contro 165 di Latin. Meglio quindi verificare una seconda detection su strutture incomplete prima di proporre la sostituzione. Evitare di scegliere la lettura guardando il riferimento.

## Rust e distribuzione

Nel replay del lotto ibrido, layout.rs riproduce 207/207 sequenze di passaggi e coordinate a quattro decimali, compresa fattura iniziale. Input di parole già raggruppate per riga. Rust gestisce separazione celle, allineamento, Markdown, inviluppo e rotazione inversa. Eseguibile di prova circa 0,72 MiB con serde_json. Nessun risparmio di memoria attribuibile al replay. Il percorso misurato usa ancora Python. Prima di eliminare OpenCV e RapidOCR bisogna confrontare contorni DB, espansione, rettangoli, ordinamento righe e ritagli prospettici su quadrilateri identici. Salvare per ogni passaggio dimensioni, differenze dei pixel, cambi di simbolo, celle e coordinate. Includere bordi e rotazioni reali. Confrontare anche il costo di un decoder immagini Rust.

Pesi ibridi circa 11,5 MiB (4 detector inclusi dati esterni e 7,5 Latin), Tiny 6, Latin 12,1, Fast 6,5 e Best 23,1. Libreria release tract circa 17 MiB, ambiente di prova comune 263 MiB comprensivo di ORT. [Licenze e dipendenze](ocr-engines.md) invariate, modelli Apache-2.0 con attribuzioni, tract MIT o Apache-2.0. Verificare anche la [licenza MIT di imageproc](https://github.com/image-rs/imageproc/blob/master/Cargo.toml) sulla revisione scelta e le dipendenze transitive prima di distribuire. Nessun installer misurato. Preferenza sperimentale per pacchetti separati con hash e licenze, nessun download a freddo.

## Risorse locali

MacBook Air M4, 24 GiB, macOS arm64, CPU, un thread richiesto per motore e librerie. Prova alternata ripeti.py, tre processi per configurazione, tre letture della stessa fattura per processo. Mediane, prima da avvio Python, poi due a caldo. CPU cumulata del worker, picco RSS. Primo tentativo interrotto per carico 91–97%. Nuova serie senza build del laboratorio, altre attività di sistema e ricerche locali possibili. Scartati 11 su 26 giri oltre il 50% di CPU di sistema, accettati 15 tra 33,4 e 47,4%. Cache OS e termica libere. Non ordinare motori per differenze piccole.

| Motore | Freddo ms | Seconda ms | Terza ms | CPU s | MiB |
|---|---:|---:|---:|---:|---:|
| Tiny → Latin |1159|289,4|238,9|1,321|240|
| Latin |1270|290,3|231,0|1,315|257|
| Tiny |1147|166,7|144,2|0,990|227|
| Fast |329|103,3|101,7|0,446|119|
| Best |366|178,7|176,8|0,657|158|

Misure distinte sotto carico variabile. Lotto di 206 pagine più prima fattura extra. Percorso CLI separato da init a ricerca con citazione di Quaderno, campionato ogni 10 ms. Ultima colonna da viewer.py, un giro separato per profilo con server debug, Chrome dedicato sul PDF misto e lettura della prima fattura da PNG già pronto. Nessuna indicizzazione concorrente nel giro del visore. RSS simultanea ogni 20 ms circa, esclusi Node e monitor, possibili picchi persi e doppi conteggi. Non sommare le colonne.

| Motore | Lotto CPU s | Lotto MiB | CLI s | CLI CPU s | CLI MiB | Visore e worker MiB |
|---|---:|---:|---:|---:|---:|---:|
| Tiny → Latin |24,80|253|3,64|1,10|253|998|
| Latin |24,71|283|1,65|1,09|274|1030|
| Tiny |21,47|260|1,42|0,89|251|1007|
| Fast |20,21|149|0,78|0,56|144|901|
| Best |25,57|176|0,87|0,66|194|955|

App senza OCR dopo import senza embedding e ricerca Larice, visore misto.pdf, 789 MiB di cui server 54 e Chrome 735. Tre prove preliminari analoghe 791–795 MiB. Il browser pesa molto sul totale. Il percorso CLI ripetuto con arresto oltre 512 MiB termina per tutti, ibrido 1,40 s contro 3,64 nel primo giro. Con arresto oltre 200 MiB Fast e Best arrivano alla citazione (144 e 192), Tiny, Latin e ibrido vengono fermati. Soglia sul gruppo CLI, applicata dopo il superamento. Nessuno di questi numeri definisce RAM minima installata o un limite affidabile. Mancano pressione reale, computer piccoli, altri browser, build release, embedding, correzioni e simultaneità con import lunghi.

Per un suggerimento locale leggere architettura e parallelismo effettivo, pressione, swap, memoria disponibile entro eventuali quote e spazio libero per pacchetto e temporanei. Provare una pagina sintetica in worker isolato con visore aperto. Se il margine è dubbio mostrare consumi misurati, consentire Fast, profilo avanzato installato, rinvio o nessun OCR. Prima di automatizzare servono curve di successo su più macchine. Scelta manuale sempre disponibile, API separata facoltativa solo dopo autorizzazione esplicita come in [architettura](ocr-runtime.md). Nessun automatismo o invio implementato.

## Riproduzione

Su macOS dopo il provisioning precedente, usare i percorsi effettivi. Per viewer.py impostare NODE_PATH verso la directory node_modules con Playwright e avere Chrome installato. Il browser carica solo l'origine locale, il worker è senza rete. Avviare le misure controllate quando il carico lo permette.

```sh
export OCR_HYBRID=1 OCR_RUNTIME=1
fnm exec --using=24 scripts/ocr-engines.sh target/lab.documents target/lab.series
target/motori/.venv/bin/python -B crates/engramma-docs/tests/ocr/verifica_runtime.py target/lab.results
scripts/ocr-layout.sh target/lab.batch
cd target/motori
export RAYON_NUM_THREADS=1 OMP_THREAD_LIMIT=1 OPENBLAS_NUM_THREADS=1 OMP_NUM_THREADS=1 VECLIB_MAXIMUM_THREADS=1
src=../../crates/engramma-docs/tests/ocr
sandbox-exec -p '(version 1)(allow default)(deny network*)' .venv/bin/python -B "$src/ablation.py" ../lab.batch
.venv/bin/python -B "$src/ripeti.py" ../lab.batch
.venv/bin/python -B "$src/viewer.py" "$CARGO_TARGET_DIR/debug/engramma" ../lab.batch
```

Per il limite 200 ripetere percorso.py con OCR_MAX_MIB=200 e gli stessi argomenti bin e seed di scripts/ocr-engines.sh. L'anteprima incorpora risultati statici. Non rielaborare le copie.
