# Margini delle selezioni OCR · fase 11

16 dicembre 2026, da 3f104b7. Dopo [Confini](ocr-boundaries.md), stessi PDF e coordinate, nessun invio di pagine. Criteri fissati prima della verifica: stesso testo e stesse proposte già corrette, coppie esatte, vuoti conservati dopo revisione, astensione sui conflitti, citazione dell'area selezionata. Contiamo separatamente griglie proposte e lavoro umano.

## Un bordo alla volta

Su Gruppi e Confini p. 1, raster grigio con lato lungo 2100, partenza x145 y350 W1260 H1072. Estremi sinistro 145 o 38, superiore 350 o 290, destro 1405 o 1338, inferiore 1422 o 1480. Prodotto delle quattro coppie, quindi anche ogni variazione singola a parità degli altri tre bordi. Stesso testo Latin incluse le interruzioni in 16/16 per PDF. Questo non implica riquadri identici.

| Griglie rivedibili | Gruppi prima | Gruppi ora | Confini prima | Confini ora |
|---|---:|---:|---:|---:|
| y350 | 8 | 8 | 8 | 8 |
| y290 | 2 | 7 | 0 | 8 |

- Da y350 basta spostare il bordo superiore a 290 per perdere entrambe. In senso inverso da x38 y290 W1300 H1190 basta tornare a 350. A y290 Gruppi prima riusciva solo con sinistra 38 e destra 1405. Il bordo basso da solo non cambiava l'esito iniziale.
- Build diagnostica locale con traccia degli ID prima della decodifica e degli abbinamenti nel worker. Identiche le 32 risposte della build di partenza. Nei 14 insuccessi Plus emette dodici volte una sola cella per riga e due volte una prima riga singola seguita da coppie. La decodifica rifiuta larghezza uno o matrice incompleta **prima** dell'assegnazione. Nei due ritagli iniziali riusciti il modello colloca correttamente le parole nelle due colonne. La griglia proposta passa poi per [le distanze](ocr-spacing.md).
- Ora 13 recuperi, 18 proposte preesistenti invariate, tutte e 31 identiche alla rispettiva bozza di partenza. Resta solo testo su Gruppi x145 y290 W1193 H1132, sette righe previste contro otto fisiche. Il ritaglio resta intero anche per la citazione. A p. 1 separare Bari e Lecce in Gruppi, iniziare una riga prima di Etna in Confini.

## Scelta e limiti

Ricerca mirata del 16 dicembre. La [scheda PaddleOCR 3.x](https://www.paddleocr.ai/latest/en/version3.x/module_usage/table_structure_recognition.html) indica minore sensibilità al posizionamento per SLANet_plus, 63,69% e 41,80 ms CPU ottimizzata nei test degli autori. Nessuna equivalenza con le misure locali. Stesso [export 7dbe640](ocr-structure.md), Apache-2.0. [pdfplumber](https://github.com/jsvine/pdfplumber#table-extraction-settings), ramo stable consultato, MIT, cerca allineamenti ripetuti delle parole. [Table Transformer](https://github.com/microsoft/table-transformer/blob/main/src/postprocess.py), ramo main, MIT, confronta copertura e contenitori. L'assegnazione per sola sovrapposizione richiede celle decodificate e può spostare un numero anche con testo corretto. Restringere sistematicamente il ritaglio ai testi rischia di perdere i bordi come in [Unioni](ocr-spans.md). Il confronto sui medesimi input favorisce il riuso della geometria già disponibile, senza secondo OCR, nuovi pesi o soglie sui margini in pixel.

[Decodifica](../../crates/engramma-cli/src/docs/ocr/latin/slanet.rs) limitata alle due sequenze complete descritte, senza estensioni. [Geometria](../../crates/engramma-cli/src/docs/ocr/latin/sparse.rs) con 4–64 linee in accordo con Plus, almeno tre coppie, prime due e ultima complete, due assi comuni alle coppie e spazio di almeno un'altezza di testo fra le fasce. Servono anche una possibile continuazione e i controlli di fase 8. Se il riconoscitore di bordi restituisce una griglia il nuovo recupero si astiene. Nessuna modifica alle modalità testo o separatori. Proposta sparse con testo preselezionato e modifiche indipendenti fino all'accettazione. Due colonne di prosa molto regolari potrebbero comunque simulare una tabella.

## Nuovi esempi e controlli

[Margini](../../crates/engramma-docs/tests/ocr/margini.py), stesse due selezioni e x78 y310 W1210 H1120, x124 y220 W1240 H1240. Quattro prove correlate per pagina. Confronto con 3f104b7.

- P. 1 da tre a quattro proposte, recuperata x78. Spuntare Abete, conservare Pino marittimo 672 e Abete vuoto.
- P. 2 a x145 la vecchia bozza spostava 276 da Como a Maggiore, con estensione verticale. Dopo questa scoperta la pagina è diventata sviluppo. Se un'estensione verticale in due colonne spezza una coppia fisica e la geometria indipendente supporta una lettura a gruppi, si torna al testo. Tre griglie corrette e un'astensione. Nessuna riscrittura dell'unione.
- P. 3 elenco semplice, quattro astensioni prima e dopo.
- P. 4 di riserva aggiunta dopo la modifica, da tre a quattro griglie, recuperata x124. Aquile dorate 461 e Falchi 893. Esempi sintetici ora visti. Nessuna stima di accuratezza generale.

Generare Gruppi.pdf, Confini.pdf e Margini.pdf con i rispettivi script in crates/engramma-docs/tests/ocr, Pillow e font macOS. Eseguire [verifica_margini.py](../../crates/engramma-docs/tests/ocr/verifica_margini.py) con binario release, cartella modelli e cartella PDF. Richiede pdftoppm. Emette testo, griglia e fonte per 48 letture, senza usare gli attesi nell'app.

Chrome locale, server limitato al loopback, pagina vincolata alla stessa origine e aggiornamenti spenti. Verificati Gruppi e Confini pp. 1–3, inclusi i due trascinamenti problematici, cambio testo/griglia, modifiche per intervallo, ricerca dopo reload e citazioni. Margini x78 fino alla citazione di Abete, Como e dorate, p. 3 solo testo. A p. 2 disegnare fino a 1405 può includere un pixel extra per arrotondamento verso l'esterno e dare la griglia corretta. Con estremi interni di 0,4 pixel, raster esatto e solo testo.

Porti alle quattro rotazioni con modifica e citazione finale. Unioni pp. 7 e 10 salvate rispettivamente come griglia e testo. [33 letture](../../crates/engramma-docs/tests/ocr/verifica_griglia.py) identiche alla fase 10 escluso tempo, Unioni 9/9 e 35/35 per ciascun margine 0, +40, −16. Bacini conserva lodio, corretto in Iodio e ritrovato dopo rimozione Plus. Scansione e misto con correzione digitale, annullamento, scarto, OCR accettato e protezione da Rielabora. SHA-256 dei blob sintetici verificati.

## Risorse locali

Apple M4, 10 CPU logiche, 24 GiB. Un giro per configurazione dopo i test, [metodo di fase 10](ocr-boundaries.md). Chrome e server nuovi, prima lettura e ripetizione dopo scarto, worker sempre nuovo e cache disco intatta. RSS aggregata ogni 25 ms più raccolta, memoria condivisa potenzialmente duplicata e picchi brevi non garantiti. CPU cumulata stimata dei processi osservati. Lettore incluso import. Unioni p. 1 tranne l'ultima riga, che include attivazione griglia e spunta prima di Etna.

| Latin | Freddo / caldo ms | CPU s | Lettore MiB | Picco fino alla conferma MiB | Conferma ms | CPU host media |
|---|---:|---:|---:|---:|---:|---:|
| Separatori |420 / 448|0,304 / 0,299|844|978|55|4%|
| Plus |534 / 498|0,408 / 0,355|860|1015|54|8%|
| Plus, Chrome rallentato ×4 |529 / 527|0,789 / 0,738|847|1018|81|4%|
| Plus con tokenizer |523 / 498|0,386 / 0,399|1222|1358|55|6%|
| Plus con Granite 97M r2 |537 / 497|0,421 / 0,379|1961|1965|55|3%|
| Plus, Confini p. 1 x38 |867 / 868|0,446 / 0,465|824|1033|51|5%|

Server fino a 79 MiB con Plus, 411 con tokenizer e 1179 con Granite. Finestra di otto secondi dopo la conferma per gli ultimi due, picchi aggregati 1234 e 1841 MiB, zero e due vettori SQLite. Attività asincrone sovrapposte, differenze tra profili non attribuibili a un singolo componente. Pressione kernel reale 1, swap già usato 3183 MiB. CDP rallenta il browser soltanto.

Worker isolato senza rete su Confini p. 1 x38, un thread, due processi per profilo con time -l. Latin testo 320/320 ms, CPU 310/310 ms, RSS 161 MiB. Separatori 320/320 ms e 161 MiB, struttura 0,78/0,78 ms. Plus 390/390 ms, CPU 380/380 ms, 166 MiB, struttura inclusi caricamento e verifica 72,0/72,4 ms. Stop esterno sperimentale sul worker Unioni +40 a 96 MiB, interrotto a 108,2. A 160 completa con 136,8. Nessuna macchina fisica piccola o pressione elevata. Minimi aperti per lettore e OCR.

Disco in MiB, binario release 85,4, Latin 12,1, Plus 7,42, Fast browser 10,2, tokenizer 24,1 e grafo Granite 372. Nessuna nuova dipendenza. Node 24, build, lint e 570 test app superati. Cargo release offline, 69 test Rust mirati, fmt e Clippy CLI con test. Nessuna suite Rust completa o Linux.

Proposta successiva: isolare la discordanza di conteggio su Gruppi, verificare quando una vera estensione verticale è compatibile con le linee fisiche e quando occorre chiedere la scelta fra più letture. Usare nuove tabelle con estensioni autentiche e controlli di prosa a due colonne.
