# Scelte per gruppo · fase 9

16 dicembre 2026, da d164a86. Criteri del confronto sui medesimi ritagli sintetici della [fase 8](ocr-spacing.md) e sui nuovi esempi. Verificare nome completo, posizione dei numeri, celle vuote, scelte necessarie, correzioni conservate e citazioni dopo riapertura. Nessun valore atteso entra nel riconoscimento.

## Prova in app

Aprire Documenti → Gruppi.pdf, selezionare la tabella includendo un margine intorno ai testi, scegliere SLANet_plus (Latin). Il testo rimane preselezionato. Attivare Usa la griglia. Accanto a ogni gruppo si può scegliere Separa le righe o Unisci le righe vicine. □ indica una cella vuota.

| Pagina | Unire | Separare | Cercare dopo la conferma |
|---|---|---|---|
| 1 | San Pietro Terme, 438 | Bari 296 e Lecce senza distanza | Lecce |
| 2 | Mostra, Palazzo delle Arti, 641 | Musica, Arena, 825 e Canto senza sede né posti | Arti |
| 3 | Carta da forno, 964 | Latte 257 e Pane senza quantità | forno |

Provare anche a correggere Lecce in Lecce Est e poi separare e riunire San Pietro Terme. La correzione segue la riga. Ogni versione del gruppo ha le proprie modifiche, anche sui numeri. Il testo ha una bozza distinta. Solo la versione visibile entra nell’indice. Dopo la conferma resta Modifica pagina sulla tabella salvata. Scarto e chiusura della revisione eliminano le alternative.

## Ricerca mirata e scelta

Riesame del 16 dicembre. [PubTables-1M v3](https://arxiv.org/abs/2110.00061), 18 novembre 2021, articolo [CC BY 4.0](https://creativecommons.org/licenses/by/4.0/), affronta l’eccessiva segmentazione con una normalizzazione delle annotazioni. Turni mostra il rischio di imporre una lettura unica su righe ravvicinate. In un ambito diverso, [ProseMirror Tables](https://github.com/ProseMirror/prosemirror-tables), [1.8.5 del 24 dicembre 2025](https://github.com/ProseMirror/prosemirror-tables/releases/tag/v1.8.5), [MIT](https://github.com/ProseMirror/prosemirror-tables/blob/master/LICENSE), offre unione di selezioni rettangolari e divisione di celle estese. Qui occorre ricostruire anche le posizioni vuote della trascrizione iniziale. Si conservano perciò le linee fisiche e le due letture per gruppo, senza un nuovo editor o modello. Nessun benchmark pubblicato nelle misure locali.

Rust mantiene i vincoli di fase 8 su distanza, colonne, lettere, celle già occupate e limite di 64 linee fisiche. Confronta le prime due linee fisiche con Plus prima di unire eventuali continuazioni. Prima, una continuazione della prima riga dati poteva far fallire il confronto. I ritorni a capo interni mantengono gli eventuali salti di linea in una colonna. La sequenza per colonna ignora i vuoti e deve ancora coincidere con quella del modello quando disponibile. [Contratto API](../serve.md).

Il [modulo di revisione](../../app/src/lib/spacing.ts) compone la griglia per riferimento. Conserva la profondità delle intestazioni per le combinazioni visitate senza copiare intere tabelle. In una nuova combinazione si mantiene il numero di intestazioni nei limiti disponibili. Nelle proposte basate sulle distanze la prima linea è completa e resta nella griglia anche svuotandola a mano. Nessun cambiamento a import, salvataggio, testo digitale o passaggi esistenti.

## Verifica locale

[Generatore](../../crates/engramma-docs/tests/ocr/gruppi.py) con Pillow, font macOS e percorso PDF in uscita. Tre impaginati distinti, ora visti. Prime due pagine prima del confronto, terza dopo la correzione sull’ancora iniziale. Stessa procedura di [fase 5](ocr-structure.md), lato lungo 2100, PGM da x 90 y 336, 1280 × 1092, Latin e Plus a un thread. Chrome con selezione normalizzata [0,06 0,16 0,91333 0,68].

- Fase 8, pp. 1 e 3 tutte le linee separate, p. 2 solo testo. Fase 9, stesso testo grezzo sulle tre pagine. Sempre unito o sempre separato dà 0/3 matrici esatte in entrambi i casi. Un gruppo su due interpretato male per pagina in ciascuna strategia. Unire tutto fa sparire la riga senza valore pur conservando tutti i numeri.
- Con revisione, 3/3 matrici con 12/12 numeri e quattro vuoti al posto previsto. Per pagina basta attivare la griglia e separare un gruppo. Risultato assistito. In Chrome anche modifiche volontarie a p. 1, cambi ripetuti, verifica del PUT senza bozze scartate, ricerca e citazione di regione su tutte e tre le pagine.
- Altri ritagli nel worker, x 145 y 350 dimensioni 1260 × 1072 e x 38 y 290 dimensioni 1300 × 1190. Stesse proposte in 5/6. P. 1 nel secondo caso mantiene il testo esatto senza griglia. Mancano ancora scelte parziali dentro un singolo gruppo, ad esempio unire due linee su tre, e dati reali.

Chrome Playwright, server ordinario con uscite limitate a loopback, richieste pagina alla sola origine, aggiornamenti spenti, HOME e root temporanee, componenti locali. SHA-256 dei blob sintetici verificati. Anche Turni pp. 1–2, Riserve pp. 1–2, Intervalli pp. 1–4 e Multilinea p. 3 fino alla citazione. Ripetuti Gruppi p. 3 e Intervalli p. 4 per errore di accesso del campionatore psutil su macOS. Entrambi superati dopo aver escluso i processi non leggibili dal campione.

[Protocollo di fase 8](ocr-spacing.md), 33 letture. Unioni 9/9 complete, 35/35 valori per ciascun margine 0, +40, −16. Bacini 1/2 e 8/8 per margine, resta lodio. Chrome su Unioni pp. 7 e 10, Porti 4/4 a Rotate 0/90/180/270 con due zoom e citazione finale, correzione Iodio e ricerca dopo rimozione Plus, Misto con correzione manuale della pagina digitale, annullamento, scarto e protezione dell’OCR accettato da Rielabora. Nessun invio di documenti.

## Risorse locali

Apple M4, 10 CPU logiche, 24 GiB. Un giro per profilo a test terminati. Protocollo di fase 8 con server e Chrome nuovi, lettore incluso import, poi prima lettura e ripetizione dopo scarto. Worker sempre nuovo, cache disco intatta. Ultima riga con attivazione della griglia e separazione del secondo gruppo. Altre righe su Unioni p. 1. RSS aggregata ogni 25 ms più raccolta, memoria condivisa potenzialmente contata più volte. Possibili picchi e processi brevi non osservati. CPU cumulata stimata per lettura.

| Profilo Latin | Freddo / caldo ms | CPU s | Lettore MiB | Picco fino alla conferma MiB | Conferma ms | CPU host media |
|---|---:|---:|---:|---:|---:|---:|
| Separatori |471 / 449|0,281 / 0,319|858|985|53|5%|
| Plus |526 / 498|0,400 / 0,368|854|1017|55|4%|
| Plus, Chrome rallentato ×4 |541 / 526|0,775 / 0,751|857|1027|83|3%|
| Plus con tokenizer |535 / 497|0,377 / 0,390|1245|1381|54|2%|
| Plus con Granite 97M r2 |480 / 479|0,381 / 0,381|2069|2069|55|5%|
| Plus, Gruppi p. 1 |867 / 867|0,465 / 0,459|819|1028|52|7%|

Server fino a 70 MiB con Plus, 433 con tokenizer e 1286 con Granite. Finestra di altri otto secondi per gli ultimi due componenti, aggregati 1257 e 1852 MiB, zero e due vettori SQLite. Attività asincrone sovrapposte, nessuna deduzione di velocità relativa. Pressione kernel reale 1, swap già occupato 3263–3295 MiB. Rallentamento CDP solo su Chrome.

Worker isolato senza rete, un thread, due processi per profilo con time -l, Gruppi p. 1. Latin testo 330/320 ms, CPU 320/310 ms e RSS 158,9 MiB. Separatori 330/330 ms, CPU 320/320 ms, RSS 158,8 MiB e struttura 0,75/0,71 ms. Plus 400/400 ms, CPU 390/390 ms, RSS 165,8 MiB e struttura inclusi caricamento e verifica 74,8/74,2 ms. Su Unioni p. 1 +40 Plus 350/380 ms e 137,1 MiB. Limite esterno sperimentale sul worker Unioni a 96 MiB, interrotto a 108,1, completato a 160 con 136,8. Nessuna macchina fisica piccola o pressione elevata. Requisiti minimi aperti per lettore e OCR.

Disco in MiB, binario release 85,4, Latin 12,1, Plus 7,42, Fast browser 10,2, tokenizer 24,1 e grafo Granite 372. Nessuna nuova dipendenza. App Node 24, build, lint e 568 test. Cargo release offline, 66 test Rust mirati (33 OCR/OpenAPI, 6 serve, 10 app_ui e 17 documenti), fmt e Clippy CLI con test. Nessuna suite Rust completa o prova Linux.

Proposta per la prossima fase, verificare una continuazione e una riga distinta nello stesso gruppo di tre linee. Confrontare scelte per confine con quelle per gruppo, verificando correzioni, vuoti e carico di revisione. Conservare il ritaglio senza griglia come controllo.
