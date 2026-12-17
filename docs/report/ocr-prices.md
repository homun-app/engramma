# Prezzi in euro · fase 23

16 dicembre 2026, da d559690. Dopo [Terne](ocr-triples.md).
Documenti → Prezzi.pdf p. 2 → Seleziona tabella → SLANet_plus (Latin)
→ Usa la griglia. Lasciare separate Cedro, Olmo e Pino. Controllare
Abete 7,48, Faggio 3,69 e Larice 5,21. Su Listini p. 1 togliere la
spunta prima di nero. Solo Accetta e indicizza salva la scelta.

## Diagnosi e metodo

Sulla stessa immagine di base cambiano solo i valori nelle ultime tre
righe. Due ritagli correlati a pagina, pdftoppm grigio lato lungo 2100,
x78 y310 H1120, destro esclusivo 1288 e 1360. Nel lettore usare
[0.0523,0.1478,0.8584,0.6808] oppure 0.9064 come terza coordinata.
I quattro risultati iniziali riproducono quelli di fase 22. Con gli
interi due proposte, con le virgole due astensioni a testo corretto.
Il controllo sugli interi serve anche per altri conflitti.

[Babel 2.19.0, parse_decimal](https://babel.pocoo.org/en/latest/api/numbers.html#babel.numbers.parse_decimal),
[licenza BSD](https://github.com/python-babel/babel/blob/master/LICENSE),
consultato il 16 dicembre. La modalità rigorosa verifica la grafia
rispetto a una convenzione locale e restituisce un numero. Qui la
convenzione è ignota e serve decidere se proporre una struttura.
Nessuna installazione o misura pubblicata inclusa nelle prove.
Sul testo dei 40 ritagli una verifica della sola forma degli ultimi
tre valori (una o più cifre, punto o virgola e
due cifre, nella colonna dei valori) passa 14 volte. Include entrambi
i ritagli della prosa numerata, dei codici e della colonna con punto
e virgola alternati. È un confronto del filtro, senza rieseguire la
geometria.

[Regola](../../crates/engramma-cli/src/docs/ocr/latin/sparse.rs)
limitata all'eccezione per tre frammenti. Resta valida la colonna di
interi. In alternativa richiediamo testa Euro, EUR o €, lettere nella
voce opposta, due cifre dopo lo stesso separatore decimale in ogni
coppia e simbolo € assente ovunque oppure adiacente dallo stesso lato.
Gruppi delle migliaia facoltativi di tre cifre con l'altro separatore.
Solo cifre ASCII. Nessuna conversione dei valori. Soglie 30% e 20%
invariate. La compensazione deve migliorare ogni coppia completa.
Nessuna modifica a lettore, OCR, salvataggio, modelli o preferenze.

## Risultati locali

[Generatore](../../crates/engramma-docs/tests/ocr/prezzi.py), Pillow e
Arial macOS. Da crates/engramma-docs/tests/ocr eseguire prezzi.py con
la cartella dei PDF precedenti, poi verifica_margini.py con binario,
cartella modelli e cartella PDF. Passare il JSONL a prezzi.py score
--check e agli stessi controlli di fase 22. Gli attesi servono solo
per verificare testo, intera matrice, vuoti e scelte dei confini.

|Serie|Ritagli|Esatte prima → dopo|Dopo revisione|Astensioni finali|
|---|---:|---:|---:|---:|
|Prezzi p. 1 interi|2|2 → 2|2|0|
|pp. 2–3 decimali|4|0 → 4|4|0|
|pp. 4–5 migliaia e centesimi|4|0 → 4|4|0|
|pp. 7–8 simbolo davanti o dietro|4|0 → 4|4|0|
|p. 6 e pp. 9–16 controlli|18|0 → 0|0|18|
|Listini pp. 1–2|4|0 → 2|4|0|
|Listini pp. 3–4 controlli|4|0 → 0|0|4|

I controlli includono migliaia senza centesimi, date con barre, codici,
elenchi, formati misti e separatori ripetuti. Le astensioni comprendono
anche tabelle utilizzabili. Listini è la verifica indipendente ora vista.
Riso nero a +3° richiede un'unione per ritaglio. A −3° valori a sinistra
esatti. Nessuna griglia su Capitolo 8 con 1.01, 1.02, 1.03 o su Codice
con 12.03, 13.04, 14.05. In tutti i 40 ritagli testo esatto, colonne e
avvisi invariati. Nessun valore modificato o spostato nelle 16 nuove
proposte. La revisione misura raggiungibilità senza riscrivere celle.

395/395 risultati precedenti invariati escluso il tempo, 362 ritagli
e 33 prove Unioni e Bacini. Numerata zero griglie su quattro. Verifica
16/16, Vicine 18/36 e 36/36 con revisione, Riscontro 10/14 e 14/14,
Angoli 14/28 e 28/28, Pendenze 8/14 e 10/14, Terne 28/28, Incroci
6/14 e 14/14.

Controllo esplorativo successivo Valute, fuori dal punteggio. Con Euro
anche 07.04, 03.06 e 05.02 danno due proposte. Possono rappresentare
date brevi. Il filtro non può garantire il significato. Con Prezzo o
Costo al posto di Euro, con USD e con spazio prima del simbolo restano
due astensioni per pagina. Il testo resta preselezionato.

27 percorsi Chrome Playwright, archivi isolati, pagina vincolata
all'origine e server con uscite esterne bloccate. Prezzi p. 2 ai due
margini, quattro configurazioni dei confini, modifica e ripristino
della bozza, passaggi fra testo, colonne e griglia, ricerca 7,48 dopo
riapertura e citazione sulla regione di pagina 2. Ripetuti i 25 percorsi
di fase 22 incluse selezioni asimmetriche, quattro rotazioni, testo
digitale, correzioni e blocco di Rielabora. SHA-256 dei 32 originali
dell'anteprima verificati. 577 test app, lint e build, 82 Rust mirati,
fmt e Clippy CLI con test. Suite Rust completa, Linux e altri browser
ancora da verificare.

## Risorse locali

Apple M4, 10 CPU logiche, 24 GiB. Un giro per profilo, Unioni p. 1
e ultimo profilo Prezzi p. 2 a 1360. Avvio di processi nuovi, cache
disco conservata. Seconda richiesta con nuovo worker. RSS sommata di
Chrome, server e figli ogni 25 ms più raccolta, CPU cumulata stimata
per richiesta. Il lettore comprende import e modelli configurati.
Possibili picchi persi e pagine condivise contate più volte.

|Latin|Freddo / caldo ms|CPU s|Lettore MiB|Picco fino a conferma MiB|Conferma ms|CPU host media|
|---|---|---|---|---|---|---|
|Separatori|482 / 448|0,330 / 0,295|857|978|105|4%|
|Plus|533 / 515|0,380 / 0,372|862|1005|58|2%|
|Plus Chrome CDP ×4|526 / 526|0,804 / 0,790|846|1013|83|6%|
|Plus e tokenizer|549 / 514|0,415 / 0,421|1194|1344|57|7%|
|Plus e Granite 97M r2|489 / 548|0,531 / 0,392|2131|2131|105|6%|
|Plus su Prezzi|840 / 836|0,439 / 0,422|822|1029|55|4%|

Server Plus 63 MiB, con tokenizer 392 e Granite 1324. Negli otto secondi
dopo conferma 1219 e 1808 MiB aggregati, zero e due vettori. Pressione
kernel reale 1, swap occupato 3135 MiB. Stop esterno su Unioni +40
a 96 MiB scattato a 98,4, completato con limite 160 a 136,9 MiB.
CDP rallenta il browser soltanto. Nessuna prova su macchina piccola o
ad alta pressione. Requisiti minimi di app e OCR aperti.

Worker isolato senza rete su Prezzi p. 2 a 1360, un thread, due processi
consecutivi con time -l. Latin 300/290 ms, CPU 290/280 ms, 159 MiB.
Separatori stessi tempi e RSS, struttura 0,703/0,722 ms. Plus 370/370 ms,
CPU 360/360 ms, 166 MiB, struttura con caricamento 71,312/71,104 ms.
Disco in MiB, binario 85,44, Latin 12,14, Plus 7,42, Fast browser 10,22,
tokenizer 24,13 e grafo Granite 371,94.
