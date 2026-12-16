# Due voci nella stessa colonna · fase 20

16 dicembre 2026, da 7d1a84c. Dopo [Scarti](ocr-offsets.md).
Documenti → Verifica.pdf p. 4 → Seleziona tabella → SLANet_plus (Latin)
→ Usa la griglia. Lasciare separate Monte e Colle. Su Riscontro.pdf
p. 1 togliere la spunta prima di nero per ottenere Pane nero. Entrambe
le letture conservano il vuoto. Il testo resta la scelta iniziale.

## Diagnosi

Con pdftoppm in grigio, lato lungo 2100, x78 y310 H1120 e destro
esclusivo 1288 o 1360. Nel lettore [0.0523,0.1478,0.8584,0.6808]
oppure terza coordinata 0.9064. Traccia temporanea su sintetici.

|Destro|Intervalli verticali DB Monte e Colle|Centri sulla pagina|Passo successivo|
|---|---|---|---|
|1288|265–316 e 305–360|290,5 e 332,5|164|
|1360|264–316 e 303–361|290 e 332|163,25|

[DB](../../crates/engramma-cli/src/docs/ocr/latin/db.rs) li separa già.
I riquadri si sovrappongono in orizzontale, in verticale condividono
11 e 13 pixel, meno di metà dell'altezza minore. Il testo è corretto.
Il salto di 42 pixel vale circa il 26% del passo. Prima la proposta
fisica si fermava al controllo del 30% e Plus non dava una griglia.

[Camelot 2.2.0](https://pypi.org/project/camelot-py/2.2.0/), MIT,
21 novembre 2026. [Stream](https://camelot-py.readthedocs.io/en/latest/user/how-it-works.html)
raggruppa per sovrapposizione verticale e stima le colonne dal numero
modale di parole. Qui anche due etichette distinte si sovrappongono.
Solo consultazione, nessun benchmark esterno o dipendenza aggiunta.

[Regola di revisione](../../crates/engramma-cli/src/docs/ocr/latin/sparse.rs).
Resta il 30% per il controllo ordinario. Se fallisce, ammettiamo un solo
confine interno più breve fra due linee già distinte per DB, sovrapposte
in orizzontale nella stessa fascia, subito dopo un'intestazione singola
nella fascia opposta. Seguono almeno tre coppie complete. Ogni altro
intervallo deve rispettare il passo delle prime due coppie entro il 20%.
Restano i filtri su prosa, bande e cornice tagliata. Nessuna modifica
a testo, citazione, raggruppamento DB o salvataggio.

## Valutazione

[Generatore](../../crates/engramma-docs/tests/ocr/vicine.py), Pillow e
Arial macOS. Passare la cartella dei PDF precedenti a vicine.py, poi
binario, modelli e cartella a verifica_margini.py. Passare il JSONL su
stdin a vicine.py score --check, scarti.py score --check e brevi.py
score --check. Per il confronto precedente omettere --check.
Griglia intera inclusi vuoti ed estensioni, fra le proposte o dopo
unione senza riscrivere il testo. Attesi solo per la valutazione.
I due ritagli per pagina sono correlati.

|Tabelle|Disponibili prima → dopo|Con revisione prima → dopo|
|---|---:|---:|
|Verifica|14 → 16 su 16|14 → 16 su 16|
|Vicine, Monte e Colle|8 → 18 su 18|8 → 18 su 18|
|Vicine, Monte Bianco|0 → 0 su 18|8 → 18 su 18|
|Riscontro|4 → 8 su 14|4 → 10 su 14|

In ciascuna serie di Vicine varia solo la distanza, traslando il seguito
a passo 164. A 32, 36, 40, 42 e 46 pixel prima solo testo, a 50, 56,
82 e 164 già una griglia. Separare sempre o unire sempre dà 18/36 in
entrambi i casi. La proposta separata richiede una scelta aggiuntiva
per tutte le 18 continuazioni. Verifica p. 4 da zero a sette proposte
su sette variando solo il destro (1287, 1288, 1289, 1320, 1359, 1360,
1361). Testo e lettura per colonne invariati.

Riscontro, otto nuove pagine ora viste. Pane nero da unire a mano,
Pera e Mela separate a destra, Riva e Foce separate a −3°. Tutti
e quattro i titoli estesi corretti, zero griglie su due ritagli di
prosa (p. 6). A p. 3 Lago Verde a +3° ha il primo intervallo appena
fuori tolleranza, 196/163,25 e 198/164. A p. 5 tre vuoti consecutivi.
In entrambi i casi astensione ai due margini con testo corretto.

Invariati 249 risultati precedenti su 251 esclusi i tempi, compresi
33 Unioni e Bacini. Cambiano solo griglia e origine di Verifica p. 4.
Brevi 10/16 e Scarti 17/28, 16/16 e 28/28 con revisione.

Diciassette percorsi Chrome Playwright su archivi isolati. Pagina
limitata all'origine, server su loopback con uscite esterne bloccate.
Verifica p. 4 e Riscontro p. 1 ai due margini, ritorno fra bozze,
ripristino delle modifiche per intervallo, ricerca di Colle e nero
dopo riapertura, citazioni di regione. Riscontro pp. 3, 5 e 6 senza
griglia. Brevi 7–8, Distanze, Gruppi e Confini asimmetrici, Porti
nelle quattro rotazioni, Unioni 7 e 10, Bacini e Misto. Verificati
correzioni, testo digitale, blocco di Rielabora e SHA-256 dei 25 PDF
dell'anteprima. 577 test app, lint e build, 79 Rust mirati, fmt e
Clippy CLI con test. Nessuna suite Rust completa, Linux o altro browser.

## Misure locali

Apple M4, dieci CPU logiche, 24 GiB. Un giro per profilo, Unioni p. 1
e ultimo su Verifica p. 4 a 1360. Processi nuovi, cache disco conservata,
seconda richiesta con nuovo worker. Il lettore include import e avvio
dei modelli configurati. CPU cumulata stimata e somma RSS di Chrome,
server e figli campionata ogni 25 ms più raccolta, possibili doppi
conteggi e picchi persi. Altri test sul Mac durante la prova.

| Latin | Freddo / caldo ms | CPU s | Lettore MiB | Picco fino a conferma MiB | Conferma ms | CPU host media |
|---|---|---|---|---|---|---|
| Separatori |477 / 448|0,319 / 0,323|857|985|54|9%|
| Plus |535 / 512|0,385 / 0,385|862|1018|54|6%|
| Plus Chrome CDP ×4 |556 / 527|0,758 / 0,751|858|1021|82|6%|
| Plus e tokenizer |700 / 526|0,430 / 0,357|1249|1379|52|7%|
| Plus e Granite 97M r2 |573 / 548|0,611 / 0,389|2086|2168|55|2%|
| Plus su Verifica |840 / 838|0,434 / 0,404|885|1085|49|4%|

Server Plus 60 MiB, con tokenizer 431 e Granite 1338. Negli otto secondi
dopo conferma 1261 e 1812 MiB aggregati, zero e due vettori. Pressione
kernel reale 1, swap occupato 3135 MiB. CDP rallenta il browser.
Stop esterno del worker Unioni +40 a soglia 96 MiB scattato a 98,3,
completa a soglia 160 con 137,2. Nessuna prova fisica su macchina
piccola o ad alta pressione. Requisiti minimi aperti.

Worker isolato senza rete su Verifica p. 4 a 1360, un thread, due
processi consecutivi con time -l. Latin 310/290 ms, CPU 280/280 ms,
159 MiB. Separatori 290/290 ms, stessa CPU e RSS, struttura 0,72/0,77 ms.
Plus 360/370 ms, CPU 350/350 ms, 166 MiB, struttura con caricamento
71,63/72,43 ms. Disco in MiB, binario 85,46, Latin 12,14, Plus 7,42,
Fast browser 10,22, tokenizer 24,13 e grafo Granite 371,94.
