# Righe senza bordi · fase 8

16 dicembre 2026, da 0851715. Obiettivo di verifica su Multilinea pp. 2 e 3, stessa matrice proposta con e senza bordi. Conservare il vuoto di Verifica e associare 892 a Trasporto locale. Misurare separatamente griglia esatta, associazioni numeriche, decisioni umane, errori di unione e citazioni. I valori attesi restano fuori dal riconoscimento.

## Prova in app

Aprire Documenti → Turni.pdf. Scegliere Seleziona tabella e lasciare spazio intorno ai testi con un po’ più margine a sinistra che a destra. Usare SLANet_plus (Latin). Il lettore indica come è nata la griglia. Nelle proposte basate sulle distanze, il testo resta selezionato. Il riepilogo mostra le righe con spazi o vuoti (□), incluse eventuali espressioni già composte.

1. A p. 1 selezionare Usa la griglia e verificare Notte festiva, 352. Accettare, cercare festiva e aprire la citazione.
2. A p. 2 selezionare Usa la griglia e Mantieni le righe separate. Controllare Sera 352 e Alba senza numero. Provare una modifica, tornare alle righe unite e poi alle separate. Solo la versione scelta viene indicizzata. Cercare Alba dopo la riapertura.
3. In Intervalli p. 2 verificare l’intestazione vuota con le prime due celle unite. La rimozione è facoltativa. A p. 3 controllare Porto Santo e Sala verde accanto a 159.

## Ricerca mirata e decisione

Il 16 dicembre abbiamo riesaminato [Camelot 2.2.0, Stream e Network](https://camelot-py.readthedocs.io/en/latest/user/how-it-works.html) ([MIT](https://github.com/camelot-dev/camelot)), che sfruttano intervalli e allineamenti del testo PDF, e [FastTab, maggio 2026](https://arxiv.org/abs/2605.22422), con separatori e riconoscimento delle celle estese. Per FastTab licenza e portabilità dei pesi da verificare prima di qualsiasi integrazione. Sono riferimenti di metodo. Nessun loro codice, modello o risultato pubblicato entra nelle misure locali. Versioni di Latin e Plus invariate rispetto alla [fase 7](ocr-multiline.md).

A parità di testo Latin, un’assegnazione solo per sovrapposizione può perdere la griglia, seguire ogni linea fisica o spostare un nome nella riga vicina. Il modulo Rust sparse usa le posizioni già calcolate. Richiede una decodifica Plus, 4–64 linee, le prime due complete e colonne disgiunte ricavate dalle linee complete. Ogni parola deve sovrapporsi a una sola fascia e occupare una posizione distinta.

La distanza verticale media fra i centri delle prime due linee è l’unità. Da 0,30 a meno di 0,65 si considera una possibile continuazione parziale, da 0,80 a 1,50 una riga distinta. Altrove si rinuncia alla variante. Soglie esplorative. Una sola continuazione per gruppo, con lettere e una cella già occupata sopra. Quando Plus ha già una matrice con vuoti si richiedono anche stesso numero di linee fisiche, prime due righe identiche e identica sequenza dei valori per colonna senza i vuoti. Le frecce delle celle estese impediscono la sostituzione. Se disponibile in questi conflitti, prevale la griglia chiusa dei bordi.

La provenienza e gli a capo proposti restano nell’anteprima [API](../serve.md). Il selettore cambia tutte le unioni proposte insieme. Bozze e profondità delle intestazioni restano indipendenti. Mancano ancora la scelta per singolo gruppo e una prova affidabile di intestazione vuota in assenza di bordi. Una proposta Plus ordinaria può ancora contenere errori. Nessuna confidenza calibrata o correzione automatica dei caratteri.

## Risultati locali

Generatori Python con Pillow e font macOS, un percorso PDF in uscita per ciascuno. Ritagli normalizzati sulla pagina visibile a lato lungo 2100. Confronto sui medesimi input sintetici, senza fotografie reali.

| Caso | Fase 7 | Fase 8 e azione per la matrice corretta |
|---|---|---|
| [Multilinea](../../crates/engramma-docs/tests/ocr/multilinea.py) pp. 2 e 3 | corretta con bordi, solo testo senza | corretta con bordi, scegliere la griglia unita senza bordi |
| [Intervalli](../../crates/engramma-docs/tests/ocr/intervalli.py) p. 1 | solo testo | unire Ufficio centrale nella seconda colonna, Rimini senza posti |
| p. 2 | corretta | conservare la prima riga vuota e la sua unione orizzontale |
| p. 3 | Santo e verde su una nuova riga | unire entrambe le colonne |
| p. 4 | corretta | Lucca conserva due vuoti |
| [Riserve](../../crates/engramma-docs/tests/ocr/riserve.py) p. 1 | Forte accanto a Faggi, Trento isolato | unire Castel Forte nella terza colonna |
| p. 2 | corretta | separare Aceri da Pini, altrimenti fusione errata |
| [Turni](../../crates/engramma-docs/tests/ocr/turni.py) pp. 1 e 2 | due righe distinte in entrambi i casi | unire a p. 1 e separare a p. 2 |

Intervalli e Riserve hanno rivelato due limiti in corso di sviluppo. Dopo Intervalli abbiamo controllato anche le proposte Plus con vuoti. Dopo Riserve abbiamo verificato la sequenza per colonna e reso reversibile la fusione. Turni è stato creato dopo aver fissato entrambe le scelte. A geometria identica, ciascuna interpretazione fissa dà 1/2 matrici esatte, tutti e sei i numeri sono trascritti correttamente. Con la scelta umana si ottengono entrambe le strutture. Per verificare l’indipendenza delle bozze in Chrome abbiamo anche cambiato Sera in Sera Nord e Pini in Pini Nord solo nella versione separata. Il risultato assistito non misura l’accuratezza automatica.

Chrome con server locale ordinario, HOME e archivi separati, aggiornamenti spenti, uscite server limitate a loopback e richieste pagina alla sola origine. Selezioni Multilinea [0,043 0,165 0,92 0,49], Intervalli e Riserve [0,06 0,16 0,91333 0,50] con fondo 0,57 a p. 2, Turni stesso rettangolo con fondo 0,522. Conferma, ricarica, ricerca e citazione di regione su tutte e dieci le pagine del confronto. Verifiche SHA-256 dei blob sintetici. Nessun invio di documenti.

Con [verifica_griglia.py](../../crates/engramma-docs/tests/ocr/verifica_griglia.py) e protocollo di fase 7, 33 letture offline. Unioni 9/9 complete, 35/35 numeri nella posizione prevista per ciascun margine 0, +40 e −16. Bacini 1/2 e 8/8 per ciascuno, lodio ancora da correggere in Iodio. Chrome su Unioni pp. 7 e 10, selezione asimmetrica e verifica dei due salvataggi alternativi. Porti 4/4 su Rotate 0/90/180/270, due zoom e scala dispositivo 2, citazione a p. 4. Bacini, correzione dopo salvataggio, avviso e ricerca dopo rimozione di Plus. Misto, testo digitale, correzione manuale a p. 1, annullamento, scarto a p. 2 e OCR accettato a p. 4 protetto da Rielabora.

## Misure sulla build locale

Apple M4, 10 CPU logiche, 24 GiB. Un giro per profilo dopo test e compilazione. Stesso protocollo della [fase 7](ocr-multiline.md), Chrome e server nuovi, prima lettura e seconda dopo scarto, worker nuovo in entrambe, cache del disco intatta. RSS aggregata campionata ogni 25 ms più raccolta, memoria condivisa potenzialmente duplicata e picchi brevi non sempre osservabili. CPU cumulata stimata dei processi visti nelle due letture. Lettore include import. Picco fino alla conferma. Unioni p. 1 salvo ultima riga, dove il tempo include la selezione della griglia in Chrome.

| Profilo Latin | Freddo / caldo ms | CPU s | Lettore MiB | Picco MiB | Conferma ms | CPU host media |
|---|---:|---:|---:|---:|---:|---:|
| Separatori |476 / 449|0,321 / 0,289|861|988|53|6%|
| Plus |481 / 577|0,391 / 0,401|858|1015|54|8%|
| Plus, Chrome rallentato ×4 |574 / 524|0,812 / 0,812|859|1029|80|5%|
| Plus con tokenizer |551 / 547|0,385 / 0,407|1214|1362|54|6%|
| Plus con Granite 97M r2 |491 / 498|0,583 / 0,390|2097|2160|54|5%|
| Plus, Turni p. 1 |840 / 834|0,380 / 0,374|822|1028|49|6%|

Server solo fino a 65, 411 e 1328 MiB per Plus, tokenizer e Granite. Nella finestra successiva di otto secondi, picchi aggregati 1239 e 1802 MiB, rispettivamente zero e due vettori SQLite. Lavoro asincrono incluso, tempi dei singoli componenti non deducibili per sottrazione. Pressione kernel reale osservata 1, swap già occupato 4993 MiB. Nessuna prova in pressione elevata. Il carico era inferiore rispetto al giro precedente. Nessuna conclusione di velocità relativa.

Worker isolato senza rete, un thread, due processi per profilo con time -l, Turni p. 1 PGM 1280×760 da (90,336). Latin testo 260/260 ms, CPU 260/260 ms, RSS 125,1 MiB. Con ricerca dei bordi 260/270 ms, CPU 260/260 ms, RSS 125,2 MiB e struttura 0,48/0,48 ms. Plus 340/350 ms, CPU 330/330 ms, RSS 154,5 MiB e struttura inclusi caricamento e verifica 73,1/73,8 ms. Su Unioni p. 1 +40 Plus 340/340 ms e 137,1 MiB. Limite sperimentale esterno sul worker Unioni a 96 MiB, interrotto a 98,0, completato a 160 con 137,0. Il rallentamento CDP riguarda Chrome. Nessuna macchina fisica piccola, minimi aperti per lettore e OCR.

Disco, binario release 85,3 MiB, Latin 12,1, Plus 7,42, Fast browser 10,2, tokenizer circa 24 e ONNX Granite 372. Nessuna nuova dipendenza. App Node 24, build e lint, 566 test app, build Cargo offline, 65 test Rust mirati (32 OCR/OpenAPI, 6 serve, 10 app_ui, 17 documenti), fmt e Clippy CLI con test. Nessuna suite Rust completa o prova Linux. Le verifiche funzionali precedono la semplificazione Clippy di una condizione equivalente. Misure, prova Turni p. 1 e riavvio del launcher sulla ricompilazione finale.

Prossima prova proposta, due gruppi ambigui nella stessa tabella che richiedono scelte opposte. Verificare decisioni locali e conservazione delle modifiche, anche quando il testo ha più di due linee.
