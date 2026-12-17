# Lettura per colonne · fase 14

16 dicembre 2026, da 013433c. Dopo [Bordi](ocr-borders.md).
Obiettivo su sintetici locali. Misure fissate prima dei nuovi esempi:
ordine completo sinistra poi destra, righe esatte, coppie di dati
nella stessa riga, griglie spurie disponibili e lavoro di revisione.
I ritagli della stessa pagina sono correlati. Contiamo scelte e
correzioni necessarie, senza stimare tempi umani.

## Scelta

Ricerca mirata del 16 dicembre. [XY-Cut++](https://arxiv.org/abs/2504.10258)
di Liu, Li e Wei (v3, 28 gennaio 2026) affronta l'ordine di lettura
con maschere gerarchiche. È un riferimento metodologico, senza riuso
di codice o pesi. [pdfplumber](https://github.com/jsvine/pdfplumber/blob/stable/README.md#table-extraction-settings)
(ramo stable, MIT) consente di specificare separatori espliciti.
Chiederli all'utente aggiungerebbe un gesto e per le scansioni
servirebbero comunque coordinate OCR. Qui confrontiamo direttamente
ordine per righe, taglio verticale e associazione Plus sugli stessi
frammenti, senza nuove dipendenze o benchmark pubblicati nei conteggi.

[Modulo](../../crates/engramma-cli/src/docs/ocr/latin/columns.rs)
solo su richiesta Plus senza griglia chiusa riconosciuta. Almeno otto
frammenti Latin, un unico intervallo libero nella proiezione orizzontale
largo almeno quanto l'altezza mediana, almeno tre blocchi per lato,
sommità successive distanti almeno mezza altezza mediana. Un blocco
per linea nella colonna. Ordine verticale in ogni banda e riga vuota
tra le due. Titoli a tutta larghezza, tre colonne, ritagli stretti,
linee frammentate o inclinate possono impedire la proposta.
È una possibilità geometrica. Non identifica la funzione delle colonne.

Documenti → Bordi.pdf p. 4 → Seleziona tabella → includere entrambe
le colonne → SLANet_plus (Latin). Testo iniziale resta selezionato.
Provare Per colonne e Usa la griglia, quando disponibile. Cambiando
opzione si ritrovano le modifiche della singola bozza. Solo Accetta e
indicizza invia al server locale il testo scelto con la stessa regione.
Nessuna nuova lettura, nessun invio esterno. Le griglie sparse conservano
anche i controlli sui confini. [API](../serve.md).

## Casi e confronto

Raster pdftoppm grigio, lato lungo 2100, x78 y310 H1120,
destro esclusivo 1288 e 1360. Ripetere con [verifica_margini.py](../../crates/engramma-docs/tests/ocr/verifica_margini.py)
su Gruppi, Confini, Margini, Verticali, Bordi e Colonne. Generare
Colonne.pdf con [colonne.py](../../crates/engramma-docs/tests/ocr/colonne.py)
(Pillow e Arial di macOS). Passare il JSONL del controllo a
`python colonne.py score` su stdin. Gli attesi restano fuori dal worker.

- Bordi pp. 2–3, quattro griglie recuperate. Anche pp. 1 e 5 a 1288,
  totale sei su sei, 30/30 coppie di dati. Il testo iniziale conserva
  la successione per riga ma non i confini delle celle. Una scelta
  per ottenere la griglia, zero correzioni di contenuto. A 1360 su
  pp. 1 e 5 restano i separatori chiusi.
- Bordi pp. 4 e 6, ordine della prosa da 0/4 a 4/4 con una scelta,
  senza spostare frasi a mano. Restano disponibili quattro griglie
  spurie prima preselezionate. La lettura per colonne separerebbe
  invece le associazioni delle tabelle. Nessuna decisione semantica automatica.
- Disattivare il filtro di fase 12 appena compare un corridoio libero
  reintroduce sette proposte sulla prosa di Verticali. Per le astensioni
  del filtro ammettiamo soltanto coppie complete confermate su ogni
  riga da [aligned](../../crates/engramma-cli/src/docs/ocr/latin/aligned.rs).
  Tornano zero griglie sui dodici negativi di Verticali.
- Colonne, quattro pagine con Arial tenute fuori dallo sviluppo iniziale,
  ora viste. Pp. 2 e 4 sfalsate di +64 e −48 px, ordine da 0/4 a 4/4
  con una scelta, tre griglie spurie facoltative. Pp. 1 e 3 con frasi
  nelle celle, date e codici, testo iniziale per righe esatto 4/4,
  griglie 3/4 e 15/16 coppie. A p. 1 x1288 Plus unisce le intestazioni
  e separa «15 aprile B54» da «Il cancello si apre.». Conservare il
  testo o scartare e allargare a 1360 per ottenere la griglia esatta.
  Una nuova lettura dopo lo scarto perde le modifiche alla bozza.
  Prossima prova proposta: confrontare la griglia Plus con le coppie
  fisiche su questo conflitto e su vere intestazioni estese indipendenti.

## Verifiche e costi locali

Confronto con fase 13, invariati testo, griglia, origine e avviso per
88 casi Margini e 33 Unioni/Bacini. Campo facoltativo aggiuntivo e
scelta iniziale possono cambiare. Unioni 9/9 complete, 35/35 valori
per ciascuno dei margini ideale, +40, −16. Chrome Playwright, pagina
limitata all'origine locale e server con uscite solo su loopback.
Bordi pp. 2–4 e 6 e Colonne pp. 1–4, modifica delle bozze, verifica del
PUT, riapertura, ricerca della correzione e citazione nel rettangolo.
Gruppi e Confini con selezione asimmetrica, Porti quattro rotazioni,
Unioni 7 e 10, Bacini con rimozione Plus, scansione e misto con
annullamento, scarto, testo digitale, correzioni e OCR accettato.
SHA-256 dei 16 originali. 572 test app, lint e build, 73 Rust mirati,
fmt e Clippy CLI con test. Dopo aver nascosto l'avviso griglia nelle
altre letture, ripetuti app e quattro percorsi Chrome. Niente suite
Rust completa, Linux o altri browser.

Apple M4, 10 CPU logiche, 24 GiB. Un giro per profilo, processi nuovi
poi scarto e seconda lettura con worker nuovo e cache disco conservata.
Unioni p. 1 salvo ultima riga, Bordi p. 4 con scelta Per colonne.
RSS sommata ogni 25 ms più raccolta, possibile doppio conteggio di
pagine condivise e perdita dei picchi brevi. CPU cumulata stimata.
Lettore include import e caricamenti sovrapposti.

| Latin | Freddo / caldo ms | CPU s | Lettore MiB | Picco fino a conferma MiB | Conferma ms | CPU host media |
|---|---:|---:|---:|---:|---:|---:|
| Separatori |419 / 448|0,312 / 0,274|856|976|53|5%|
| Plus |531 / 494|0,377 / 0,398|860|1024|59|4%|
| Plus Chrome CDP ×4 |527 / 526|0,781 / 0,743|841|1009|86|5%|
| Plus con tokenizer |497 / 514|0,388 / 0,400|1199|1347|54|6%|
| Plus con Granite 97M r2 |523 / 498|0,532 / 0,366|2181|2181|55|7%|
| Plus per colonne |837 / 832|0,442 / 0,433|868|1096|54|5%|

Server Plus 72 MiB, con tokenizer 398, con Granite 1366. Negli otto
secondi dopo conferma 1223 e 1836 MiB aggregati, zero e due vettori.
Pressione kernel reale 1, swap già occupato 3167 MiB. CDP rallenta il
browser soltanto. Stop esterno sul worker Unioni +40 a 96 MiB scattato
a 105,3, completa a 160 con 136,9. Nessuna macchina piccola fisica
o pressione elevata. Requisiti minimi aperti.

Worker isolato senza rete su Bordi p. 4 x1288, un thread, due avvii
con time -l. Latin 320/330 ms, CPU 310/310 ms e 166 MiB. Separatori
320/320 ms, CPU 310/310, 166 MiB, struttura 0,65/0,72 ms. Plus
400/400 ms, CPU 380/390, 175 MiB, struttura incluso caricamento e
ordine 74,4/74,9 ms. Disco in MiB, binario 85,47, Latin 12,14,
Plus 7,42, Fast browser 10,22, tokenizer 24,13 e grafo Granite 371,94.
