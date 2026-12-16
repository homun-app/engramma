# Unioni tra singole linee · fase 10

16 dicembre 2026, da b1120a2. Obiettivo rispetto alla [fase 9](ocr-groups.md) è distinguere una continuazione da una nuova voce priva di valori nello stesso gruppo. Criteri sui medesimi input includono matrice esatta, numeri nelle righe giuste, vuoti, numero di decisioni, conservazione delle correzioni e citazione dopo riapertura. Gli attesi sono esterni all'app.

## Come provare

Documenti → Confini.pdf → Seleziona tabella. Includere tutte le scritte con margine. Scegliere SLANet_plus (Latin), poi Usa la griglia. Il testo semplice è la scelta iniziale. Nei gruppi con almeno tre linee selezionare **Nuova riga prima di** per iniziare una voce. Togliendo la spunta si unisce la linea a quella precedente. Il pulsante di gruppo separa tutte le linee e, quando sono tutte separate, le riunisce.

| Pagina | Spunta prima di | Risultato da controllare |
|---|---|---|
| 1 | Etna | Monte Rosa 438, Etna senza quota |
| 2 | Luna | Sole Beta 825, Luna piena senza sala né posti |
| 3 | Riso | Pane nero 964, Riso rosso senza quantità |

A p. 3 correggere Riso rosso in Riso Ambra. Separare nero e controllare che Riso Ambra scenda di una riga. Riunendo Riso con nero si apre una versione diversa. Ripristinare la divisione prima di Riso per ritrovare la correzione. Accettare, ricaricare, cercare Ambra e aprire la citazione. Le etichette delle caselle riportano le linee OCR originali, l'anteprima mostra il risultato corrente. Solo la versione visibile viene salvata. Alla chiusura della bozza le alternative si perdono. Dopo la conferma resta Modifica pagina.

## Scelta tecnica

Ricerca mirata del 16 dicembre. [OpenRefine, manuale online](https://openrefine.org/docs/manual/cellediting) ([BSD-3-Clause](https://github.com/OpenRefine/OpenRefine)) ricompatta valori ordinati nel primo campo di un record. Qui il confine del record stesso è incerto. [TanStack Table v8](https://tanstack.com/table/v8/docs/guide/rows) ([MIT](https://github.com/TanStack/table)) permette identificatori di riga ricavati dai dati. Usiamo questo principio senza importare librerie. Nessun benchmark esterno nei numeri locali.

Il [modulo](../../app/src/lib/spacing.ts) conserva le linee fisiche e crea solo le righe visitate, identificate dal gruppo e dagli estremi dell'intervallo. Lo stesso intervallo riusa le modifiche anche cambiando altri confini. Un intervallo diverso nasce dai dati originali perché una correzione a una cella unita può essere impossibile da ripartire. Le intestazioni restano per configurazione visitata. Le colonne vuote si allineano prima di unire. Nessun nuovo modello, richiesta, dipendenza o modifica al [contratto](../serve.md).

## Verifiche

[Generatore](../../crates/engramma-docs/tests/ocr/confini.py) con Pillow, font macOS e percorso PDF in uscita. Tre contenuti nuovi, ora visti, con geometrie riprese da Gruppi. Nessuna taratura. Worker precedente su x90 y336 W1280 H1092, lato lungo 2100, propone tre gruppi ambigui. Con la sola scelta binaria della fase 9 nessuna delle tre matrici è rappresentabile senza riscrivere celle. Con una spunta dopo l'attivazione della griglia, 3/3 matrici esatte, 12/12 valori e quattro vuoti. Risultato assistito su sintetici. Nessuna valutazione con utenti esterni.

Chrome Playwright, selezione [0,06 0,16 0,91333 0,68], server ordinario con uscite limitate a loopback, pagina vincolata alla stessa origine, componenti locali e aggiornamenti spenti. Verifica della matrice prima delle modifiche, cambio testo/griglia, PUT senza alternative, ricerca Etna, piena e Ambra e citazioni di regione dopo reload. Gruppi pp. 1–3 anche con modifiche volontarie, Porti alle quattro rotazioni con citazione finale.

Con [verifica_griglia.py](../../crates/engramma-docs/tests/ocr/verifica_griglia.py) e protocollo di fase 9, 33 letture senza rete. Unioni 9/9 complete, 35/35 numeri per ciascun margine 0, +40, −16. Chrome anche su pp. 7 e 10, Bacini con correzione Iodio e ricerca dopo rimozione Plus, scansione e misto con correzione digitale, annullamento, scarto e protezione da Rielabora. SHA-256 dei blob sintetici verificati.

Worker a un thread, due ritagli asimmetrici per pagina su Gruppi e Confini. A x145 y350 W1260 H1072 sei griglie sulle sei pagine. A x38 y290 W1300 H1190 quattro su sei, entrambe le pagine 1 restituiscono solo testo esatto. Le sei risposte di Gruppi coincidono byte per byte con la fase 9. In Chrome riprodotti il controllo solo testo di Gruppi p. 1 e Monte Rosa separabile da Etna sul primo ritaglio di Confini p. 1. Le coordinate inviate dall'app sono normalizzate.

## Risorse locali

Apple M4, 10 CPU logiche, 24 GiB. Un giro per configurazione dopo i test. [Metodo di fase 9](ocr-groups.md), Chrome e server nuovi, prima lettura e ripetizione dopo scarto, cache disco intatta e worker nuovo. Lettore incluso import. RSS aggregata ogni 25 ms più raccolta, memoria condivisa potenzialmente contata più volte e picchi brevi non garantiti. CPU cumulata stimata dei processi osservati. Unioni p. 1 tranne l'ultima riga, che include attivazione griglia e spunta prima di Etna.

| Latin | Freddo / caldo ms | CPU s | Lettore MiB | Picco fino alla conferma MiB | Conferma ms | CPU host media |
|---|---:|---:|---:|---:|---:|---:|
| Separatori |432 / 448|0,314 / 0,280|858|985|54|4%|
| Plus |482 / 515|0,388 / 0,353|856|999|54|6%|
| Plus, Chrome ×4 più lento |508 / 527|0,744 / 0,767|859|1024|84|9%|
| Plus con tokenizer |483 / 498|0,382 / 0,397|1246|1382|54|8%|
| Plus con Granite 97M r2 |489 / 498|0,551 / 0,378|2151|2199|55|10%|
| Plus, Confini p. 1 |869 / 868|0,477 / 0,454|819|1028|52|10%|

Server fino a 59 MiB con Plus, 433 con tokenizer e 1388 con Granite. Finestra di otto secondi dopo la conferma per gli ultimi due, picchi aggregati 1258 e 1851 MiB, zero e due vettori SQLite. Attività asincrone sovrapposte. Pressione kernel reale 1 e swap già usato 3199 MiB. CDP rallenta il browser soltanto.

Worker isolato senza rete, Confini p. 1, un thread, due processi per profilo con time -l. Latin testo 310/310 ms, CPU 310/310 ms, RSS 159 MiB. Separatori 310/320 ms, CPU 310/310 ms, 159 MiB, struttura 0,69/0,75 ms. Plus 410/390 ms, CPU 390/380 ms, 166 MiB, struttura inclusi caricamento e verifica 82,6/73,2 ms. Stop esterno sperimentale sul worker Unioni +40 a 96 MiB, interrotto a 98,1. A 160 completa con 136,8. Nessuna macchina fisica piccola o pressione elevata. Minimi aperti per lettore e OCR.

Disco in MiB, binario release 85,4, Latin 12,1, Plus 7,42, Fast browser 10,2, tokenizer 24,1 e grafo Granite 372. Node 24, build, lint e 570 test app superati. Cargo release offline, 66 test Rust mirati, fmt e Clippy CLI con test. Nessuna suite Rust completa o Linux.

Per la prossima fase si propone di isolare la causa delle due astensioni variando un bordo alla volta e confrontando a testo invariato i vincoli di assegnazione e la struttura proposta. Conservare il ritorno al testo quando mancano evidenze sufficienti.
