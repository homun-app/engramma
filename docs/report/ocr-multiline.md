# Celle multilinea e assegnazione · fase 7

16 dicembre 2026, da 099b230. Obiettivo prefissato sulle nove tabelle di Unioni, preservare le 35 associazioni ideali e recuperare Pinza e Elba senza spostare valori. Valutare separatamente griglia completa, posizione dei numeri, interventi manuali e rinunce. I riferimenti servono solo per valutare. Nessuna correzione automatica del testo.

## Prova in app

1. Scegliere Latin e verificare Plus nelle impostazioni. Documenti → Multilinea → Seleziona tabella. Includere il bordo e lasciare più spazio a sinistra che a destra. Usare SLANet_plus (Latin). A p. 1 controllare Ponte Verde accanto a 672 e 38. A p. 2 verificare Trasporto locale, 892 e il vuoto nell'ultima riga.
2. Modificare una cella, togliere la spunta a Usa la griglia, modificare il testo, ripristinare la spunta. Le due bozze sono indipendenti fino alla conferma o allo scarto. Solo quella selezionata va nell'indice. Cercare Verde e aprire la citazione. Modifica pagina permette di correggere la griglia salvata.
3. Bacini p. 2. Se almeno due etichette del corpo iniziano con maiuscola e minuscola, l'editor segnala quelle che iniziano con elle minuscola seguita da minuscola. Controllare sull'originale e correggere lodio in Iodio. Possibili falsi allarmi su parole minuscole legittime e mancate segnalazioni su altre colonne o altre grafie.

## Ricerca mirata e scelta

[FastTab, 21 maggio 2026](https://arxiv.org/abs/2605.22422) stima conteggi e separatori prima delle estensioni delle celle. [TABLET, 8 giugno 2025](https://arxiv.org/abs/2506.07015) separa divisione e fusione con encoder. Sono riferimenti metodologici. Disponibilità, licenze dei pesi e portabilità Rust da verificare prima di un'eventuale prova. Nessun loro modello installato, nessun benchmark esterno usato come misura locale. L'[assegnazione per sovrapposizione di Table Transformer](https://github.com/microsoft/table-transformer/blob/main/src/inference.py) (MIT) è un termine di confronto per il metodo di fase 6. Restano [Plus e runtime locali](ocr-plus.md) alle stesse revisioni, senza nuove dipendenze.

Sugli stessi ritagli problematici i soli separatori non danno una griglia e la sola sovrapposizione della fase 5 unisce Attrezzo a Pinza e Isola a Elba. Il controllo della fase 6 rinuncia in entrambi i casi. Qui si sfruttano anche le righe Latin già calcolate.

- Solo per richieste tabellari, parole con ingombri orizzontali sovrapposti e sovrapposizione verticale inferiore a metà dell'altezza minore si separano in righe. Soglia esplorativa. Il solo vincolo verticale separava anche Isola dalle altre intestazioni inclinate.
- Dopo una decodifica valida, se l'assegnazione fallisce oppure la prima riga è un'unica cella vuota estesa, si prova la griglia chiusa dei separatori. Il centro dei testi deve cadere nella griglia. Due righe nella stessa cella diventano un valore con spazio. La bozza testuale conserva le righe.
- Senza griglia chiusa si richiedono almeno tre righe complete di larghezza pari a quella predetta, un riquadro per posizione, una fascia verticale comune per riga, righe e colonne disgiunte. Se non basta si mantiene la proposta precedente, anche quando consiste nel solo testo.
- Una riga vuota reale senza bordi può scomparire, due righe complete di una stessa cella estesa possono sembrare righe distinte e una linea mancante può suggerire una fusione. Il metodo non certifica la struttura. Nessun cambio allo schema, alle coordinate delle citazioni o ai passaggi esistenti.

## Verifica funzionale

Con [verifica_griglia.py](../../crates/engramma-docs/tests/ocr/verifica_griglia.py) e lo stesso lotto della fase 6, 33 letture del worker senza rete. Le tre varianti sono correlate. Una tabella completa richiede la matrice esatta, frecce e vuoti inclusi. Numeri contati per posizione, senza valutare il suggerimento di intestazione.

| Serie | Margine px | Complete fase 6 → 7 | Numeri fase 6 → 7 |
|---|---:|---:|---:|
| Unioni | 0 | 9 → 9 su 9 | 35 → 35 su 35 |
| Unioni | +40 | 8 → 9 su 9 | 33 → 35 su 35 |
| Unioni | −16 | 8 → 9 su 9 | 29 → 35 su 35 |
| Bacini | ciascuno | 1 → 1 su 2 | 8 → 8 su 8 |

Chrome, server ordinario con HOME e root temporanee, controlli aggiornamenti spenti, uscite negate salvo loopback, pagina limitata all'origine locale. Unioni p. 7 [0,0367 0,619 0,89 0,8386] e p. 10 [0,0973 0,2457 0,8407 0,5052]. Pinza 163 e Lima 259, Elba 173 e 528, Capri 142 e 695, Procida 267 e 781. Dopo modifiche distinte alle bozze, verifica del corpo della PUT e del salvataggio, griglia a p. 7 e testo a p. 10.

Nuovo [generatore Multilinea](../../crates/engramma-docs/tests/ocr/multilinea.py) con Pillow e Verdana macOS. Eseguire con Python passando un percorso PDF di uscita. Selezioni asimmetriche da [0,043 0,165] a [0,92 0,438] per p. 1 o [0,92 0,49] per le altre. Confronto delle due build sullo stesso PGM 1316×574 o 1316×683 a partire da (64,346), lato lungo pagina 2100. Nessun aggiornamento dei modelli.

| Pagina | Fase 6 | Fase 7 |
|---|---|---|
| 1 | Verde Ponte, ordine errato | Ponte Verde, 672 e 38 |
| 2 | solo testo | Trasporto locale, 892 e vuoto per Verifica |
| 3, come 2 senza bordi | solo testo | solo testo |
| 4 | Lago Alto corretto | Lago Alto, 286 e 32 |

Le prime tre pagine hanno guidato la diagnosi. La quarta è stata aggiunta dopo il primo intervento sull'ordine, prima di restringere la condizione per Isola. Tre tabelle distinte, nessuna fotografia reale. La pagina senza bordi richiede ancora ricostruzione a mano o sola trascrizione. Nessuna stima di accuratezza generale.

Chrome sulle quattro selezioni di Multilinea, matrici esatte nelle tre pagine con bordi, solo testo sulla terza. Conferma, ricarica, ricerca e citazione della regione per Verde, locale e Alto. Porti alla scala dispositivo 2 con due zoom, CropBox traslato e Rotate 0/90/180/270, 4/4 griglie corrette prima della revisione contro 2/4 in fase 6. Nessuna riga vuota aggiunta a pp. 2 e 4 con [0,06 0,17 0,94 0,46]. Quattro salvataggi e citazione del marcatore a p. 4. Bacini p. 1 verifica unioni, inserimento nel vuoto, correzione dopo salvataggio e ricerca di 97084. A p. 2 avviso su lodio, correzione manuale in Iodio, rimozione offline di Plus e citazione dopo ricarica. Misto, correzione manuale a p. 1, annullamento, scarto di p. 2, accettazione a p. 4 e controllo dopo riapertura di SALVIA981 e NUVOLA742 con Rielabora bloccato.

## Misure locali

Mac M4, 10 CPU logiche, 24 GiB. Stesso [protocollo di fase 6](ocr-plus.md), Unioni p. 1, una coppia per profilo dopo build e test. Freddo indica prima richiesta su server nuovo, caldo una seconda dopo scarto. Worker sempre nuovo, cache del disco non svuotata. RSS di Chrome, server e figli sommate a intervalli di 25 ms più raccolta, memoria condivisa potenzialmente contata più volte. CPU cumulata stimata per i processi osservati. Picchi brevi e processi già usciti possono sfuggire. Lettore include import. Picco complessivo fino alla conferma.

| Profilo Latin | Freddo / caldo ms | CPU s | Lettore MiB | Picco MiB | Conferma ms | CPU host media |
|---|---:|---:|---:|---:|---:|---:|
| Separatori |791 / 661|0,555 / 0,491|862|984|72|15%|
| Plus |763 / 811|0,596 / 0,616|856|1015|55|18%|
| Plus con Chrome rallentato ×4 |771 / 573|1,175 / 0,875|855|1008|85|12%|
| Plus con tokenizer disponibile |1426 / 1714|0,760 / 0,783|1210|1340|78|29%|
| Plus con Granite 97M r2 configurato |868 / 814|0,762 / 0,667|2183|2183|76|27%|

Server solo fino a 65, 391 e 1380 MiB rispettivamente per Plus, tokenizer e Granite. Otto secondi dopo il salvataggio, picchi aggregati nella finestra aggiuntiva 721 e 1852 MiB per tokenizer ed embedding, SQLite 0 e 2 vettori. Pressione kernel osservata 1, swap già occupato 6454 MiB. Carico variabile, CPU host media fino al 43% durante la seconda lettura con tokenizer. Questi profili includono lavoro asincrono, non isolano per differenza il tempo del tokenizer. Nessuna conclusione di velocità relativa.

Worker isolato senza rete, stesso PGM Unioni p. 1 +40, un thread, due processi per profilo, time -l. Latin solo testo 790/730 ms a parete, CPU 550/620 ms, RSS 116,3 MiB. Separatori 680/530 ms, CPU 590/470 ms, RSS 116,6 MiB, struttura 1,57/1,08 ms. Plus 860/640 ms, CPU 690/590 ms, RSS 137,3 MiB, struttura inclusi caricamento e verifica 176,2/123,8 ms. Nessuna somma ai picchi in app.

Binario release 85,4 MiB, Plus 7,42 MiB, Latin 12,1, Fast browser 10,2, tokenizer 24, ONNX Granite 372. Stop esterno sperimentale sul worker a 96 MiB (osservati 99,3), completamento a 160 (137,2). CDP rallenta solo Chrome. Nessuna macchina fisica piccola disponibile, minimi di lettore e OCR aperti.

Build app Node 24 e release Cargo offline, lint, 565 test app, 63 test Rust mirati (30 OCR/OpenAPI, 6 serve, 10 app_ui e 17 docs_cli/docs_reader/docs_search_mcp), fmt e Clippy CLI con test. Blob sintetici confrontati con SHA-256. Nessuna suite Rust completa o prova Linux. Prossima verifica proposta su tabelle senza bordi con etichette a capo, righe realmente vuote e valori mancanti, prima di estendere il recupero.
