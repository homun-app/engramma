# Primo vuoto e distanze brevi · fase 18

16 dicembre 2026, da 967f0c0. Dopo [Parziali](ocr-partial.md).
Prima della verifica abbiamo fissato come unità la griglia completa,
inclusi lato, vuoti ed estensioni. Contiamo a parte le scelte, le
astensioni e i conflitti. I due margini della stessa pagina sono correlati.

## Confronto mirato

[pdfplumber 0.11.11](https://pypi.org/project/pdfplumber/0.11.11/),
21 novembre 2026, [MIT](https://github.com/jsvine/pdfplumber/blob/stable/LICENSE.txt).
La [strategia text](https://github.com/jsvine/pdfplumber/blob/stable/pdfplumber/table.py)
ricostruisce bordi dagli allineamenti. Richiede parole già localizzate.
La [segnalazione sulle celle multilinea](https://github.com/jsvine/pdfplumber/issues/1335)
mostra perché l'allineamento da solo può spezzare un contenuto.
Nessuna prova locale di questa libreria o cifra pubblicata usata come
misura di Engramma. Confronto locale fra Plus, geometria Latin e astensione
sugli stessi raster. Nessuna nuova dipendenza.

## Riproduzione

Parziali p. 2, pdftoppm grigio, lato 2100, x78 y310 H1120. Solo il
destro esclusivo varia. A 1287, 1359, 1360 e 1361 si ottiene direttamente
la griglia fisica. A 1288 e 1289 Plus affianca Cervo a 256, a 1320
lo affianca a Valore. Alternativa esatta. Sette risposte identiche alla
fase 17. Nel lettore usare [0.0523,0.1478,0.8584,0.6808] oppure cambiare
solo il terzo numero in 0.9064.

[Distanze e Brevi](../../crates/engramma-docs/tests/ocr/brevi.py).
Con Pillow e font macOS, passare a brevi.py la cartella dei PDF di fase
17. Eseguire verifica_margini.py con binario, cartella modelli e cartella
PDF. Passare il JSONL su stdin a brevi.py score --check. Per il confronto
usare score senza --check anche sulla versione precedente.

Distanze replica Parziali p. 2 con passo 164. Cambia solo la distanza
Cervo–256, traslando il seguito. Due ritagli per pagina, 1288 e 1360.

| Distanza in pixel | Griglie esatte disponibili prima | Con passo indipendente | Con seconda lettura degli sfalsamenti |
|---|---|---|---|
|164|2/2|2/2|2/2|
|132, 116, 98, 74|0/8|8/8|8/8|
|56, 40|0/4|0/4|4/4|

Prima, tre astensioni e nove griglie errate senza alternativa esatta.
Ora 14/14 disponibili. In dieci casi bisogna scegliere la griglia per
righe Latin, negli altri quattro Usa la griglia. Il testo iniziale resta
selezionato, anche quando contiene Cervo e 256 sulla stessa linea.

## Perché due verifiche

- [Passo](../../crates/engramma-cli/src/docs/ocr/latin/sparse.rs).
  Resta il percorso regolare entro il 20% della prima distanza. Se la
  prima riga è parziale, la prima terna consecutiva di coppie complete
  offre un secondo riferimento. Usiamo il primo intervallo della terna
  e verifichiamo tutti gli intervalli, compreso il secondo. 80–120% prima
  di una coppia, 30–120% prima di un frammento. Anche nella fascia
  ambigua 65–80% si offrono solo linee separate. Il percorso che propone
  continuazioni già unite richiede ancora due coppie iniziali.
- [Sfalsamento](../../crates/engramma-cli/src/docs/ocr/latin.rs).
  A 56 e 40 il raggruppamento Latin ha già prodotto una coppia.
  Se la griglia coincide con le righe fisiche, dopo un primo vuoto
  ci sono solo coppie e almeno tre restano allineate, si può dividere
  l'unica coppia con sovrapposizione verticale inferiore a metà del
  riquadro di altezza minore. Ordine dall'alto in basso. Si riusa
  il criterio del detector sugli assi della pagina come per il passo.
  Con la compensazione angolare globale si recuperavano solo 12/14.
  A 40 e destro 1288 i limiti y sono 265–319 e 307–357. Un dislivello
  intenzionale potrebbe generare una seconda lettura superflua.
- Rimangono i controlli su corridoio, prosa e cornici tagliate. La
  nuova lettura conserva la bozza precedente, anche se entrambe vengono
  da Latin. Le modifiche seguono l'intervallo scelto. Nessuna modifica
  ad archivio, citazione o testo prima della conferma.

## Verifica

Brevi pp. 1–6 create prima della verifica del passo, pp. 7–8 aggiunte
per la direzione inversa dopo il primo esperimento sugli sfalsamenti.
Tutte ora viste. La scelta degli assi è successiva alla prima lettura
delle ultime due pagine. Nessuna stima di generalizzazione.

- Prima 4/16 esatte disponibili, 6/16 con revisione. Ora 10/16 e 14/16.
  Pp. 1–2 vuoti conservati. Pp. 3–4 un comando di gruppo per ritaglio
  per Museo del Mare e Olio di oliva. Pp. 5–6 titoli estesi 4/4 senza
  conflitti. P. 7 separare 513 da Tevere. Quattro conflitti complessivi
  nelle pp. 1, 4 e 7. P. 8 Tram e 723 appartengono alla stessa voce.
  Come a p. 7 lo scarto è 44 pixel, ma Latin li separa già nel testo.
  La distanza è inferiore al 30% del passo. Due astensioni, restano
  testo e colonne. Non abbassiamo la soglia su questo solo esempio.
- Testo e colonne invariati sui 30 ritagli, tutte le griglie precedenti
  mantenute. Invariati 144 risultati precedenti e 33 Unioni/Bacini
  esclusi i tempi. Gli attesi sono usati solo per la valutazione.
- Chrome Playwright, pagina limitata all'origine, server su loopback con
  uscite esterne bloccate. Venti percorsi su archivi isolati. Parziali
  p. 2 ai due bordi, Distanze pp. 5–7, Brevi pp. 1–4 e 7 fino alla
  ricerca e citazione dopo riapertura, p. 8 astensione. Ripristino delle
  modifiche, Gruppi e Confini asimmetrici, Porti quattro rotazioni,
  Unioni 7 e 10, Bacini, scansione, misto, testo digitale, correzioni
  e blocco di Rielabora. SHA-256 dei 21 originali dell'anteprima.
  577 test app, lint e build, 77 Rust mirati, fmt e Clippy CLI con test.
  Nessuna suite Rust completa, Linux o altro browser.

## Misure locali

Apple M4, dieci CPU logiche, 24 GiB. Un giro per profilo, Unioni p. 1,
ultimo su Distanze p. 6 a 1360. Avvio dei processi a freddo, seconda
lettura con nuovo worker e cache disco conservata. Tempi di interazione
automatizzata, CPU cumulata stimata per i processi campionati. Somma RSS
Chrome, server e figli ogni 25 ms più raccolta. Possibili doppi conteggi
e picchi o figli brevi persi. Il lettore include import e caricamenti
concorrenti. Scartato il primo giro con server e worker esclusi per nome.

| Latin | Freddo / caldo ms | CPU s | Lettore MiB | Picco fino a conferma MiB | Conferma ms | CPU host media |
|---|---|---|---|---|---|---|
| Separatori |497 / 496|0,303 / 0,300|858|979|58|2%|
| Plus |532 / 499|0,380 / 0,390|859|1015|52|4%|
| Plus Chrome CDP ×4 |545 / 526|0,785 / 0,735|851|1022|82|8%|
| Plus e tokenizer |499 / 548|0,350 / 0,395|1235|1383|54|7%|
| Plus e Granite 97M r2 |532 / 515|0,377 / 0,402|1984|1984|54|4%|
| Plus su Distanze |843 / 837|0,413 / 0,416|948|1156|49|5%|

Server Plus 63 MiB, con tokenizer 433 e Granite 1204. Negli otto secondi
dopo conferma 1259 e 1836 MiB aggregati, zero e due vettori. Pressione
kernel reale 1, swap occupato 3143 MiB. CDP rallenta il browser. Stop
esterno del worker Unioni +40 a soglia 96 MiB scattato a 107,9,
completa a soglia 160 con 137,0. Nessuna prova fisica su macchina
piccola o ad alta pressione. Requisiti minimi aperti.

Worker isolato senza rete su Distanze p. 6 a 1360, un thread, due
processi consecutivi con time -l. Latin 290/290 ms, CPU 280/280 ms,
159 MiB. Separatori stessi tempi arrotondati e RSS, struttura
0,73/0,79 ms. Plus 360/360 ms, CPU 340/350 ms, 166 MiB, struttura
con caricamento 69,8/70,2 ms. Disco in MiB, binario 85,49, Latin
12,14, Plus 7,42, Fast browser 10,22, tokenizer 24,13 e grafo Granite
371,94. Misure locali, nessun confronto con tempi pubblicati.
