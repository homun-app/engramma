# Tre voci senza valore · fase 22

16 dicembre 2026, da 59d1e67. Dopo [Angoli](ocr-angles.md).
Documenti → Riscontro.pdf p. 5 → Seleziona tabella → SLANet_plus
(Latin) → Usa la griglia. Lasciare separate Alba, Duna e Onda e
controllare Luna 784, Sole 529 e Neve 631. Il testo resta preselezionato.
In Incroci p. 1 togliere le spunte prima di del e Sole, a p. 2 solo
prima di rosso e a p. 3 solo prima di nero.

## Diagnosi e confronto

Ritagli pdftoppm in grigio, lato lungo 2100, x78 y310 H1120,
destro esclusivo 1288 e 1360. Nel lettore [0.0523,0.1478,0.8584,0.6808]
o terza coordinata 0.9064. Riprodotte due astensioni con testo corretto.
DB separa sette linee. Nella traccia della fase 21 i salti interni sono
45,5 e 42 su passo 163,75 oppure 45,5 e 43,5 su 163,25. Entrambi
sotto il 30%. Il recupero speciale prevedeva un solo confine interno.

[Tabula Java, BasicExtractionAlgorithm](https://github.com/tabulapdf/tabula-java/blob/master/src/main/java/technology/tabula/extractors/BasicExtractionAlgorithm.java),
ramo master consultato il 16 dicembre 2026, MIT, raggruppa il testo PDF
in linee e usa sovrapposizioni orizzontali per stimare colonne.
Questa informazione da sola non decide se una voce continua. Nessuna
dipendenza aggiunta o prestazione pubblicata conteggiata nelle misure.

[Regola di revisione](../../crates/engramma-cli/src/docs/ocr/latin/sparse.rs).
Solo nel recupero delle righe fisiche, dopo una testa parziale, tre
frammenti nella colonna opposta devono condividere una fascia orizzontale
ed essere su livelli DB distinti. Seguono almeno tre coppie complete.
Tutti i salti esterni devono essere fra 80 e 120% del passo. Uno o
entrambi i salti interni possono essere sotto il 30%, entrambi positivi
e al massimo 120%. Resta la prova ordinaria del 30%. Come in fase 21,
la riprova in proiezione richiede un miglioramento di ogni coppia e
ricalcola insieme tutti i salti. Nessuna fusione, rotazione o sostituzione
automatica. Ogni confine resta modificabile.

Su Incroci p. 6 la prima implementazione si asteneva. Aggiungendo
solo 7 a Nel prato comparivano due griglie spurie. Numerata ripete il
controllo ai due margini. Per le sole terne recuperate con questa
eccezione richiediamo in ogni coppia successiva un intero in cifre ASCII
nella colonna della testa e lettere nella voce opposta. Zero griglie
sui quattro controlli finali di Numerata. Questo controllo è di sviluppo.
Una lista numerata può ancora imitare una tabella.

## Misure sui sintetici

[Generatore](../../crates/engramma-docs/tests/ocr/terne.py) con Pillow
e Arial macOS. Passare a terne.py la cartella dei PDF precedenti,
poi a verifica_margini.py binario, modelli e cartella. Passare il JSONL
su stdin a terne.py, angoli.py, vicine.py, scarti.py e brevi.py con
score --check. Attesi solo in valutazione. Matrice intera confrontata
fra le proposte e dopo le scelte sui confini senza riscrivere celle.
Margini correlati, prosa esclusa dai conteggi delle tabelle.

|Tabelle|Disponibili prima → dopo|Con revisione prima → dopo|
|---|---:|---:|
|Riscontro|8 → 10 su 14|12 → 14 su 14|
|Pendenze|6 → 8 su 14|8 → 10 su 14|
|Terne|0 → 28 su 28|0 → 28 su 28|
|Incroci|4 → 6 su 14|6 → 14 su 14|

Terne mantiene il primo salto a 44 pixel e varia il secondo fra 36,
40, 44, 48, 52, 82 e 164. Poi inverte i ruoli. Seguono le stesse
distanze esterne di 164. La configurazione 44/44 è ripetuta. Pendenze
p. 5 a −3° recupera Luce, Aria e Acqua. Restano quattro astensioni
sugli spostamenti della testa senza vera inclinazione.

Incroci, otto pagine indipendenti ora viste. Le prime quattro coprono
le quattro combinazioni dei confini, inclusa colonna invertita e
pendenze di segno opposto. Qualunque scelta fissa darebbe 2/8 matrici
esatte. Con revisione sono 8/8, otto spunte da togliere in totale.
A p. 5 Porto Cervo richiede un'unione per ritaglio. Nessuna proposta
sulla prosa a p. 6. Titoli estesi 4/4. Nessun numero spostato nelle
nuove proposte. La revisione misura raggiungibilità, non accuratezza
di utenti reali.

Controllo esplorativo successivo, Prezzi, stessi margini e salti
164, 44 e 43. Cedro, Olmo e Pino separati con Abete 748, Faggio 369
e Larice 521. Sostituendo solo i valori con 7,48, 3,69 e 5,21, due
astensioni con testo esatto. Resta aperto il riconoscimento prudente
di formati numerici locali.

Dei 347 risultati precedenti, inclusi 33 Unioni e Bacini, 343 identici
escluso il tempo. Cambiano solo griglia e origine di Riscontro e
Pendenze p. 5. Anche nei 48 nuovi ritagli restano uguali testo,
colonne e avvisi. Verifica 16/16, Vicine 18/36 e 36/36 con revisione,
Angoli 14/28 e 28/28 con revisione.

25 percorsi Chrome Playwright con archivi isolati, pagina vincolata
all'origine e server con uscite esterne bloccate. Riscontro pp. 3–5
e Pendenze p. 5 ai due margini, Incroci pp. 1–3, quattro combinazioni
dei confini con modifica e ripristino per intervallo, passaggi fra
bozze, ricerca dopo riapertura e citazione di regione. Prosa con e
senza numero, Brevi 7–8, Distanze, Gruppi e Confini asimmetrici,
Porti nelle quattro rotazioni, Unioni 7 e 10, Bacini e Misto.
Verificati testo digitale, correzioni, blocco di Rielabora e SHA-256
dei 30 originali dell'anteprima. 577 test app, lint e build, 81 Rust
mirati, fmt e Clippy CLI con test. Nessuna suite Rust completa, Linux
o altro browser.

## Misure locali

Apple M4, dieci CPU logiche, 24 GiB. Un giro per profilo su Unioni
p. 1, ultimo su Riscontro p. 5 a 1360. Processi a freddo, cache disco
conservata, seconda richiesta con worker nuovo. Lettore con import
e modelli configurati. Somma RSS di Chrome, server e figli ogni 25 ms
più raccolta, CPU cumulata stimata per richiesta. Picchi brevi persi
e pagine condivise potenzialmente contate più volte. CDP sul browser.

|Latin|Freddo / caldo ms|CPU s|Lettore MiB|Picco fino a conferma MiB|Conferma ms|CPU host media|
|---|---|---|---|---|---|---|
|Separatori|487 / 498|0,321 / 0,327|856|983|52|6%|
|Plus|521 / 499|0,397 / 0,415|847|1012|56|12%|
|Plus Chrome CDP ×4|625 / 558|0,927 / 0,801|857|1028|88|14%|
|Plus e tokenizer|497 / 565|0,390 / 0,387|1212|1347|57|4%|
|Plus e Granite 97M r2|573 / 517|0,588 / 0,363|2111|2205|65|6%|
|Plus su Riscontro|840 / 832|0,440 / 0,401|913|1130|52|5%|

Server Plus 60 MiB, con tokenizer 404 e Granite 1375. Negli otto secondi
dopo conferma 1223 e 1854 MiB aggregati, zero e due vettori. Pressione
kernel reale 1, swap occupato 3135 MiB. Stop esterno su Unioni +40
a 96 MiB scattato a 108,3, completato con limite 160 a 136,9 MiB.
Nessuna prova su macchina piccola o ad alta pressione. Minimi aperti.

Worker isolato senza rete su Riscontro p. 5 a 1360, un thread, due
processi consecutivi con time -l. Latin 310/300 ms, CPU 290/290 ms,
159 MiB. Separatori 300/300 ms, stessa CPU e RSS, struttura 0,768/0,748 ms.
Plus 370/370 ms, CPU 360/360 ms, 166 MiB, struttura con caricamento
72,010/71,715 ms. Disco in MiB, binario 85,48, Latin 12,14, Plus 7,42,
Fast browser 10,22, tokenizer 24,13 e grafo Granite 371,94.
