# Passo su righe inclinate · fase 21

16 dicembre 2026, da 24a9287. Dopo [Vicine](ocr-stacked.md).
Documenti → Riscontro.pdf p. 3 → Seleziona tabella → SLANet_plus
(Latin) → Usa la griglia. Togliere la spunta prima di Verde per
ottenere Lago Verde con valore vuoto. A p. 4 lasciare separate Riva
e Foce. Il testo resta preselezionato. Nessuna riscrittura automatica.

## Diagnosi e scelta

Ritagli in grigio con pdftoppm a lato lungo 2100, x78 y310 H1120,
destro esclusivo 1288 e 1360. Nel lettore [0.0523,0.1478,0.8584,0.6808]
o terza coordinata 0.9064. Traccia temporanea sui sintetici prima della
modifica, rimossa dalla build ordinaria. In entrambe le pagine DB
distingue già sei linee. Segue la distanza in pixel fra i centri di
linee consecutive. La quarta distanza è il passo di riferimento.

|Pagina e destro|Pagina|Proiezione DB|
|---|---|---|
|3 · 1288|196 / 42 / 149 / 163,25 / 164,5|186,48 / 42,19 / 153,85 / 163,33 / 164,65|
|3 · 1360|198 / 39,5 / 150 / 164 / 164,5|182,81 / 39,80 / 157,73 / 164,06 / 164,73|
|4 · 1288|131,5 / 44,5 / 178 / 164,25 / 163,25|177,27 / 44,34 / 156,14 / 163,94 / 163,78|
|4 · 1360|131 / 44,5 / 179 / 163,25 / 164|175,83 / 44,35 / 157,43 / 163,38 / 163,89|

Lago a +3° supera il 120% al primo intervallo. Riva a −3° passa
già sulla pagina. L'angolo mediano dei quadrilateri è una stima
imperfetta. Anche a 0° su Lago a 1360 il primo intervallo passa
da 165,5 a 186,4 nella proiezione.

[docTR, DocumentBuilder](https://github.com/mindee/doctr/blob/main/doctr/models/builder.py#L84-L95),
ramo main consultato il 16 dicembre 2026, Apache-2.0, stima l'angolo
e ruota le coordinate dei riquadri per ordinarli. Non risolve la
distinzione semantica fra continuazione e voce senza valore. Nessun
codice importato o benchmark pubblicato usato come misura locale.

[Implementazione](../../crates/engramma-cli/src/docs/ocr/latin/sparse.rs).
Manteniamo il controllo sulla pagina. Solo per i due frammenti della
fase 20, se fallisce, riproviamo con i centri proiettati usati da DB.
Ogni coppia completa successiva (almeno tre) deve ridurre lo scarto
verticale fra le sue celle. Ricalcoliamo passo e intera sequenza nello
stesso sistema. Intervalli esterni fra 80 e 120%, un solo intervallo
interno positivo sotto il 30%. Nessuna modifica alla soglia ordinaria,
a DB, alle coordinate salvate o al percorso per colonne opposte.
Il test Rust simula anche riquadri con angolo spurio su coppie in piano
e un ultimo salto irregolare.

## Verifica sintetica

[Generatore](../../crates/engramma-docs/tests/ocr/angoli.py) con Pillow
e Arial macOS. Passare ad angoli.py la cartella dei PDF precedenti,
poi a verifica_margini.py binario, modelli e cartella. Passare il JSONL
su stdin a angoli.py, vicine.py, scarti.py e brevi.py con score --check.
Per il confronto iniziale omettere --check. Attesi solo nella valutazione.
Confrontiamo la matrice intera, vuoti e unioni inclusi, disponibile
fra le proposte o ottenibile intervenendo sui confini senza riscrivere
celle. I due margini per pagina sono correlati.

|Tabelle|Disponibili prima → dopo|Con revisione prima → dopo|
|---|---:|---:|
|Riscontro|8 → 8 su 14|10 → 12 su 14|
|Angoli, Lago Verde|0 → 0 su 14|8 → 14 su 14|
|Angoli, Riva e Foce|8 → 14 su 14|8 → 14 su 14|
|Pendenze|4 → 6 su 14|4 → 8 su 14|

In Angoli cambia solo la rotazione per serie, −4°, −3°, −2°, 0°,
+2°, +3°, +4°. Entrambe recuperano −4°, +3° e +4° ai due margini.
Separare sempre o unire sempre darebbe 14/28. Per Lago Verde servono
14 decisioni di unione. La proposta non identifica il significato.

Pendenze, otto pagine indipendenti ora viste. Casa Alta a −4° richiede
l'unione, Orto e Serra a +4° restano separati. Astensione sui due
falsi indizi di pendenza (testo orizzontale, primo passo 211 o 117),
sui tre vuoti e sulla prosa. Quattro titoli estesi corretti su quattro.
I due ritagli di prosa per ciascun PDF con prosa sono esclusi dai
denominatori delle tabelle. Nessun valore numerico trasferito fra voci
nelle nuove proposte.

Riscontro p. 5, DB separa già sette linee. Alba, Duna e Onda hanno
due salti interni di 45,5 e 42 pixel a 1288, 45,5 e 43,5 a 1360
su passo 163,75 e 163,25. Rimane il solo testo con lettura per colonne.
Per la prossima prova mantenere fisso il primo salto e variare il
secondo contro vere continuazioni di due e tre linee.

Sui 28 ritagli di Angoli la traccia DB dà sempre una testa singola,
due frammenti e tre coppie. Il solo controllo geometrico del passo
passa 16 volte sulla pagina e 28 in proiezione. Sui 303 risultati
precedenti 301 invariati, esclusi i tempi, compresi 33 Unioni e Bacini.
Cambiano solo griglia e origine di Riscontro p. 3. Verifica 16/16,
Vicine 18/36 e 36/36 con revisione. Anche nei 44 nuovi ritagli restano
identici testo, colonne e avvisi rispetto alla build di controllo.

Sedici percorsi Chrome Playwright su archivi isolati con pagina
vincolata all'origine e server con uscite esterne bloccate. Riscontro
pp. 3–4 ai due margini fino alla citazione di regione dopo riapertura
e ricerca di Verde e Foce, modifica e ripristino per intervallo, passaggi
fra bozze, pp. 5–6 senza griglia. Brevi 7–8, Distanze, Gruppi e Confini
asimmetrici, Porti nelle quattro rotazioni, Unioni 7 e 10, Bacini e
Misto. Il primo giro di Misto ha superato gli 8 secondi di attesa
durante la suite UI. Ripetuto con lo stesso limite su archivio nuovo,
riuscito. Verificati correzioni, testo digitale, blocco di Rielabora,
SHA-256 dei 27 originali dell'anteprima. 577 test app, lint e build,
80 test Rust mirati, fmt e Clippy CLI con test. Nessuna suite Rust
completa, Linux o altro browser.

## Misure locali

Apple M4, dieci CPU logiche, 24 GiB. Un giro per profilo su Unioni
p. 1, ultimo su Riscontro p. 3 a 1360. Avvio a freddo dei processi,
cache disco conservata, seconda richiesta con worker nuovo. Lettore
inclusi import e modelli configurati. Somma RSS di Chrome, server e
figli ogni 25 ms più raccolta, CPU cumulata stimata per richiesta.
Possibili doppi conteggi e picchi persi. CDP rallenta il browser.

|Latin|Freddo / caldo ms|CPU s|Lettore MiB|Picco fino a conferma MiB|Conferma ms|CPU host media|
|---|---|---|---|---|---|---|
|Separatori|422 / 552|0,307 / 0,336|858|978|130|5%|
|Plus|606 / 498|0,425 / 0,364|847|1018|55|6%|
|Plus Chrome CDP ×4|565 / 576|0,783 / 0,812|857|1007|83|4%|
|Plus e tokenizer|503 / 514|0,401 / 0,360|1246|1367|55|3%|
|Plus e Granite 97M r2|639 / 518|0,420 / 0,372|1952|1952|51|6%|
|Plus su Riscontro|841 / 835|0,401 / 0,407|845|1062|51|8%|

Server Plus 65 MiB, con tokenizer 429 e Granite 1170. Negli otto secondi
dopo conferma 1258 e 1756 MiB aggregati, zero e due vettori. Pressione
kernel reale 1, swap occupato 3135 MiB. Stop esterno su Unioni +40
a 96 MiB scattato a 98,3, completato con limite 160 a 136,8 MiB.
Nessuna prova su macchina piccola o ad alta pressione. Minimi aperti.

Worker isolato senza rete su Riscontro p. 3 a 1360, un thread, due
processi consecutivi con time -l. Latin 300/290 ms, CPU 280/280 ms,
159 MiB. Separatori 290/290 ms, stessa CPU e RSS, struttura 0,715/0,723 ms.
Plus 360/360 ms, CPU 350/350 ms, 166 MiB, struttura con caricamento
71,286/71,580 ms. Disco in MiB, binario 85,46, Latin 12,14, Plus 7,42,
Fast browser 10,22, tokenizer 24,13 e grafo Granite 371,94.
