# Struttura delle tabelle · fase 5 · 16 dicembre 2026

## Prova in app

Usare Latin nelle impostazioni. Disegnare una selezione in Documenti con un piccolo margine sopra, sotto e ai lati. Riconosci selezione continua a dare testo con il motore scelto, compresi i due Fast. Riconosci griglia cerca separatori. SLANet_plus usa il modello locale anche se la tabella è senza bordi. Queste due azioni richiedono Latin. Nessun cambio automatico del motore.

Per SLANet_plus copiare [inference.onnx della revisione 7dbe640](https://huggingface.co/PaddlePaddle/SLANet_plus_onnx/tree/7dbe640e127602bf506815e822c09758de73c482) come `<root>/ocr-fast-v1/sla.onnx`, 7.782.138 byte, SHA-256 `7790c0c13ce064782c9d22ebeb16b4da8216f83d3ba576da962c106ef58386da`. Installazione e rimozione manuali, separate dai pesi Latin. Il server controlla il file e il worker verifica i byte prima di caricarli. Nessun peso nel repository. Nessun servizio remoto.

In Bacini p. 1 selezionare due righe di intestazione, verificare Bacino unito in verticale, Portata in orizzontale e il vuoto a destra di 708. In revisione si può cambiare ciascun valore, anche i simboli ← e ↑ che indicano una posizione coperta. Controllare le direzioni a mano. La profondità predefinita è uno per convenzione, senza classificatore. Il testo Latin resta consultabile. Per cambiare geometria o metodo scartare e riprovare. In assenza di struttura rimane il testo da rivedere. Nessuna accettazione automatica.

Il PUT riceve il testo revisionato con barre verticali, escape di barre e backslash e divisore dopo le intestazioni, anche zero. Il visore riconosce il formato se la conversione è reversibile. Restano frecce nelle posizioni coperte, senza fusione grafica. Dopo il salvataggio si corregge il passaggio come testo. Le citazioni evidenziano l'intera selezione, senza coordinate di singola cella. Invariati append, protezioni e limiti della [fase 4](ocr-selection.md), compreso il rischio di duplicati su selezioni sovrapposte.

## Ricerca mirata e scelta

- [PaddleOCR](https://www.paddleocr.ai/latest/en/version3.x/pipeline_usage/table_recognition_v2.html) pubblica per Plus 63,69% e 41,80 ms CPU ottimizzata. SLANeXt wired arriva a 69,65%, 501,66 ms e 351 MB. Il [modulo](https://www.paddleocr.ai/v3.5.0/en/version3.x/module_usage/table_structure_recognition.html) segnala limiti sulle coordinate di SLANeXt. Questi sono dati degli autori. [Pesi Plus](https://huggingface.co/PaddlePaddle/SLANet_plus_onnx) Apache-2.0. Verificare licenze transitive prima della distribuzione.
- Il grafo ufficiale si ferma in tract 0.23.10 sul nodo 808 Loop, nove uscite. [RTen 0.28.0](https://docs.rs/crate/rten/0.28.0) MIT/Apache-2.0 già provato con [Table Transformer](ocr-tables.md) esegue anche questo grafo. Sonda su 33 tensori comuni del laboratorio, stessi ID argmax di ORT 1.32.0 in 33/33, scarto assoluto massimo coordinate 0,00000448. Nessuna intestazione prevista. Sonda distinta dal resize e dal decoder Rust dell'app.
- [Unioni](ocr-spans.md) aveva dato a Table Transformer 6/9 complete, 33/35 numeri con ritaglio sui testi. Plus sul rettangolo intero aveva dato 9/9 strutture, 7/9 complete, 34/35 numeri. Diversi ritagli e assegnazioni. Nessun nuovo confronto generale. Table Transformer resta nel laboratorio. Per i bordi netti si può evitare il secondo modello.

## Percorso locale

1. Il lettore delimita il rettangolo intero. Poppler esterno rasterizza come in fase 4.
2. Latin tract restituisce testo e quadrilateri nel ritaglio. Nessun Python o OpenCV nel percorso ordinario.
3. I separatori usano sequenze scure continue lungo gli assi, verificano i tratti tra incroci e rifiutano cornici aperte. Plus ridimensiona il lato maggiore a 488, normalizza tre canali, completa con zeri e decodifica gli ID fino a EOS. Entrambi limitati a 64×64, unioni semplici su un solo asse. Una griglia plausibile può essere sbagliata.
4. I separatori assegnano per centro, Plus per area sovrapposta ai rettangoli previsti con distanza fra centri a parità. Ogni token è assegnato una volta in ordine Latin. Se uno rimane fuori si rinuncia alla griglia. Nessun uso delle risposte attese nel prodotto.

## Misure Engramma

M4 24 GiB, macOS, binario ottimizzato, CPU, worker con RTEN_NUM_THREADS e RAYON_NUM_THREADS a 1. Chrome Playwright su loopback, HOME e archivio per prova, uscite esterne bloccate. Selezione Unioni p. 1 [0,045 0,23 0,925 0,51]. Primo riconoscimento su processo server nuovo e secondo dopo scarto. Worker nuovo ogni volta, cache OS libera, un giro per profilo. Nessuna garanzia di accelerazione. CPU in secondi cumulativi campionati fra clic e bozza, inclusi browser e server, processi brevi sottostimati. RSS sommata a ogni campione (pausa 25 ms più raccolta), possibili pagine condivise contate più volte e picchi persi. Picchi componenti non simultanei. Totale dall'import alla conferma.

| Latin con | Freddo / caldo ms | CPU s | Picco figlio MiB | Picco aggregato MiB | Conferma ms | CPU host media |
|---|---:|---:|---:|---:|---:|---:|
| Separatori |565 / 548|0,40 / 0,39|112|980|52|12%|
| Plus |900 / 1349|0,63 / 0,72|133|1023|116|27%|
| Plus e CDP ×4 |968 / 939|1,48 / 1,43|133|1009|91|33%|
| Plus e tokenizer disponibile |692 / 582|0,53 / 0,48|133|1384|55|23%|
| Plus e Granite 97M r2 configurato |1076 / 1186|0,86 / 0,78|133|2144|72|15%|

Prima dell'OCR lettore con import 855–858 MiB nei primi due profili. Server fino a 69 MiB senza modelli embedding, 431 con tokenizer e 1345 con Granite, con possibili sovrapposizioni asincrone. Otto secondi dopo conferma negli ultimi due profili, picchi 1260 e 1529 MiB. SQLite 0 e 2 vettori. Pressione kernel reale 1, swap già occupato 6614–6630 MiB. CDP rallenta il solo browser. Stop esterno a 96 MiB sul figlio Plus (osservati 108 MiB), prova a 160 completata con 137 MiB. Nessuna macchina piccola fisica, Docker inattivo, minimi aperti. Riferimento precedente Latin testo su Unioni 480 / 497 ms e 984 MiB con altra build e carico.

Disco, binario 85,3 MiB contro 80,9 della fase 4. RTen compilato anche a modello assente. Pesi facoltativi Plus 7,42 MiB oltre a Latin 12,1 MiB. Fast browser 10,2 MiB indipendenti. Tokenizer 24 MiB e grafo Granite 372 MiB. Nessun download implicito.

## Regressione e verifica

Unioni già esaminato, nove tabelle in dieci pagine. Due nuove tabelle Bacini con Arial, colonne e righe di dimensioni differenti, blu, due vuoti, unione verticale e orizzontale, decimali. Sono sintetiche, ora note e correlate fra loro. Bacini è stato visto prima con i separatori e poi nella sonda sui runtime prima del decoder Rust Plus. Nessuna taratura sulle risposte. Le selezioni simulate usano i rettangoli di stampa di riferimento. Misura condizionata alla scelta della tabella, senza localizzazione né prova sui moduli. Tre margini per lato in pixel sul raster alto 2100. Dimensioni e unioni esatte per struttura. Completa richiede anche tutte le stringhe e tutti i vuoti. Numeri per stringa esatta nella posizione riga/colonna prevista, inclusi gli zeri per griglia mancante. Questa misura può premiare un valore accanto all'etichetta sbagliata. Non coincide con le associazioni per etichetta dei vecchi rapporti. Intestazioni a parte.

| Serie e metodo | Margine | Griglie / strutture esatte / complete | Numeri |
|---|---:|---:|---:|
| Unioni, separatori | 0 o +40 | 6 / 6 / 6 su 9 | 24/35 |
| Unioni, separatori | −16 | 0 / 0 / 0 | 0/35 |
| Unioni, Plus | 0 | 9 / 9 / 9 | 35/35 |
| Unioni, Plus | +40 | 9 / 8 / 8 | 33/35 |
| Unioni, Plus | −16 | 9 / 8 / 8 | 34/35 |
| Bacini, separatori | 0 o +40 | 2 / 2 / 1 | 8/8 |
| Bacini, separatori | −16 | 0 / 0 / 0 | 0/8 |
| Bacini, Plus | ciascuno | 2 / 2 / 1 | 8/8 |

Con Plus sul rettangolo previsto Turni resta sopra Alba e Biella sotto Tratta. I separatori rinunciano alle due tabelle senza bordi e a quella in prospettiva. Errori silenziosi Plus con margine largo a p. 7 (Attrezzo e Pinza uniti, 163 accanto a Lima) e stretto a p. 10 (Isola ed Elba uniti, 528 nella posizione giusta ma etichetta sbagliata). In Bacini p. 2 Iodio diventa lodio con entrambi i metodi, una correzione di testo. Nessuna distinzione automatica delle intestazioni. La convenzione di una riga è corretta in 8/9 Unioni e 1/2 Bacini, serve scegliere due righe a p. 3 e p. 1 rispettivamente.

Chrome su archivi distinti, Unioni p. 1 con i due metodi, disegno, modifica, zoom, scarto e ripetizione, aggiunta di ZEFIRO842 alla cella 357, salvataggio, reload, ricerca e citazione al riquadro. Bacini p. 1 Plus, verificate le due unioni, cambiata profondità a due e inserito 97083 nel vuoto come prova di modifica, due righe di intestazione dopo reload e ricerca di 97083 fino alla regione [0,055 0,15 0,955 0,465]. Hash SHA-256 dei blob invariati. Nessun dato privato.

## Riproduzione

Compilare prima app con Node 24, poi `cargo build --offline --release -p engramma-cli` con dipendenze disponibili. Preparare [Unioni](ocr-spans.md) con refs.json e i pesi verificati di [Latin](ocr-latin.md) e Plus nella stessa directory. Solo per generare e valutare gli esempi servono Pillow, Arial di macOS e pdftoppm. Da root eseguire per ciascun metodo con una directory di uscita nuova.

```sh
export RTEN_NUM_THREADS=1 RAYON_NUM_THREADS=1
for method in --grid --slanet; do
  python3 crates/engramma-docs/tests/ocr/verifica_griglia.py \
    "target/check-$method" "$CARGO_TARGET_DIR/release/engramma" \
    target/motori target/lab.YLXxcB "$method" > "target/check-$method.jsonl"
done
```

Per ripetere la sonda RTen usare tatr.rs del laboratorio con sla.onnx e tensori 488×488 di slanet.py. Lo stesso file di ingresso contiene altezza, larghezza e dati CHW float32 little endian. Confrontare le uscite 0 (otto coordinate) e 1 (argmax su 50 classi) con ORT sui medesimi input. Non richiede connessioni.

## Verifica finale

Ripetuto Chrome dopo aver corretto la guida di selezione e aggiunto il rifiuto del PUT con griglia provvisoria. Le due letture Plus hanno richiesto 555 e 565 ms, CPU 0,40 e 0,42 s, picco fino alla conferma 1028 MiB con carico host medio 4%. Separatori 451 e 448 ms, CPU 0,32 e 0,29 s, picco 982 MiB con 8%. Pressione kernel 1, swap 6542 MiB. Anche Bacini con due intestazioni, vuoto corretto e citazione numerica verificati di nuovo. La variazione di carico tra i giri limita il confronto. Non usare il tempo del primo giro come previsione per altri dispositivi.

Worker isolato sulla stessa immagine Unioni p. 1 +40, rete negata, due processi nuovi per profilo, /usr/bin/time -l. Senza PDF, lettore, server, tokenizer o embedding. Latin testo 290/290 ms, CPU user+sys 280/270 ms, RSS 116,3 MiB. Latin e separatori 280/300 ms, CPU 270/270 ms, 116,6 MiB, di cui struttura e assegnazione 0,624/0,668 ms. Latin e Plus 350/350 ms, CPU 340/340 ms, 137,2 MiB, di cui struttura e assegnazione 76,0/72,7 ms compresi lettura, verifica e caricamento del modello nel figlio. Valori arrotondati. Non sommare i picchi del worker ai totali Chrome che lo includono già.

Secondo ciclo completo con build finale, stessi testi e matrici in 66/66 letture. 562 test app, lint e build, 59 test Rust mirati (OCR e OpenAPI, serve, app_ui, docs_cli, docs_reader, docs_search_mcp), fmt e Clippy CLI con test. Nessuna suite Rust completa, Linux o nuova matrice delle quattro rotazioni per la struttura. Prossima verifica proposta su selezioni manuali, celle multilinea, prospettiva e installazione facoltativa con diagnostica nell'app.
