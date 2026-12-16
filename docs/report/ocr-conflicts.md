# Due griglie in conflitto · fase 15

16 dicembre 2026, da 962dbdd. Dopo [Colonne](ocr-columns.md).
Criteri sui sintetici nuovi fissati prima della lettura. Griglia
interamente esatta incluse frecce e celle vuote, associazioni conservate,
falsi avvisi su unioni vere, astensioni, scelte e correzioni necessarie.
Le due selezioni per pagina sono correlate. Nessuna stima di tempi umani.

## Diagnosi

Colonne p. 1, pdftoppm grigio lato 2100, x78 y310 H1120. Solo il destro
esclusivo cambia. Sonda locale di fase 12 per token e coordinate, build
ordinaria per le due letture principali. Testo invariato in nove prove.
A 1287 intestazione unita e corpo esatto, a 1288 intestazione unita e
coppia di aprile spezzata. A 1289, 1300, 1320, 1340, 1359, 1360 e
1361 griglia esatta da aligned. Non è un effetto monotono del margine.

A 1288 **e** 1360 Plus predice le stesse sei righe, la prima estesa
su due colonne e cinque coppie. Latin legge cinque coppie in entrambi.
A 1360 il primo rettangolo finisce a y182,25 del ritaglio e la seconda
riga inizia a 130,35 e 136,42. Le intestazioni vanno nella seconda riga,
la prima estesa resta vuota e [review](../../crates/engramma-cli/src/docs/ocr/latin/slanet.rs)
ripiega sulle righe fisiche. A 1288 la prima arriva a 277,19 e prende
entrambe le intestazioni. Il controllo della testa vuota non scatta.

Replay incrociato con le stesse coordinate locali e massimo di area
sovrapposta, poi distanza fra centri come nel worker. Indici delle righe
Plus da uno, prima del recupero.

| Riquadri Latin | Rettangoli Plus | Titoli | Data e frase di aprile |
|---|---|---|---|
|1288|1288|1, 1|3, 4|
|1360|1288|1, 1|4, 4|
|1288|1360|2, 2|4, 4|
|1360|1360|2, 2|4, 4|

A 1288 la data va da y488 a 542. Le fasce sinistre finiscono a
535,154 e iniziano a 495,659. Vince la terza per 47,154 contro
46,341 pixel verticali. A y489 vince la quarta. La frase ricade già
nella quarta. L'errore combina previsione strutturale e assegnazione
sensibile al pixel. Rimane ignota la causa interna della previsione.

## Alternative e scelta

Ricerca mirata del 16 dicembre. [FastTab](https://arxiv.org/abs/2605.22422)
(21 maggio 2026, [repository Apache 2.0](https://github.com/hamdilaziz/FastTab))
stima prima griglia e separatori, poi estensioni. Solo riferimento
metodologico, pesi e portabilità da verificare. Nessun benchmark degli
autori usato come misura Engramma.

[Table Transformer](https://github.com/microsoft/table-transformer) MIT,
export quantizzato Xenova 5387550 come in [Matrici](ocr-tables.md).
Prova locale senza rete, stessi 14 raster di Colonne p. 1 e Conflitti,
un thread, transformer() di [separatori.py](../../crates/engramma-docs/tests/ocr/separatori.py).
Conteggi prima dell'assegnazione. Colonne 6×2 e 5×2, Conflitti p. 3
6×2 entrambe invece di 5×2. Pp. 4 e 6 sempre sei righe. P. 1 tre poi
due colonne, p. 5 tre entrambe. P. 2 dimensioni corrette, il vecchio
adattatore cerca solo unioni orizzontali. Nessuna conclusione generale
sul modello. Grafo 28,76 MiB, chiamate 254–274 ms con sessione calda
o appena creata, caricamento escluso. Intero script Python con raster
5,39 s, CPU 4,42 s, picco RSS del processo 449 MiB. Il secondo modello
non risolve i due conflitti e aggiungerebbe una dipendenza.

Riutilizziamo [aligned](../../crates/engramma-cli/src/docs/ocr/latin/aligned.rs)
sui frammenti già disponibili. Solo con lettura per colonne, griglia
slanet a due colonne e coppie fisiche complete diverse, proponiamo
anche aligned_grid in [anteprima](../serve.md). Nessuna nuova inferenza.
Le righe devono condividere una fascia verticale e le colonne restare
disgiunte. Un titolo esteso frammentato in due potrebbe apparire come
due celle. Una discordanza non identifica quale versione sia corretta.
Nessuna sostituzione. Testo iniziale selezionato, quattro bozze separate,
intestazioni indipendenti fino alla conferma o allo scarto.

## Verifica

Documenti → Colonne p. 1 → Seleziona tabella → SLANet_plus (Latin).
Per ripetere a 1288, regione normalizzata [0.0523,0.1478,0.8584,0.6808].
Confrontare SLANet_plus e Griglia per righe Latin. Una scelta per
ottenere 15 aprile B54 insieme a Il cancello si apre. Nessuna correzione
necessaria. Su Colonne le griglie ottenibili passano da 3/4 a 4/4 e le
coppie da 15/16 a 16/16. Prosa 4/4 per colonne.

Generare Conflitti.pdf con [conflitti.py](../../crates/engramma-docs/tests/ocr/conflitti.py)
(Pillow e Verdana macOS), aggiungerlo ai PDF di fase 14. Passare CLI,
directory modelli e directory PDF a [verifica_margini.py](../../crates/engramma-docs/tests/ocr/verifica_margini.py).
Usare il JSONL su stdin per conflitti.py score e colonne.py score.
Attesi solo nei controlli, asserzioni aggiunte dopo la prima lettura.
Sei pagine indipendenti ora viste, destro 1288 e 1360.

- Griglie esatte da 9 a 10 su 12 con una scelta. P. 3 a 1360 recuperata
  anche 06 marzo L37 con Via del Lago, errore simile a Colonne a margine
  opposto. Nessun avviso sulle sei letture con vere unioni delimitate
  (titolo, zona verticale, sezione centrale). Tutte e sei esatte da lines.
- A 1360 p. 4 Percorso e Lotto finiscono nella stessa cella senza avviso
  di conflitto, Bosco resta senza lotto. P. 6 solo testo e colonne, Vela
  72 senza scalo. A 1288 entrambe esatte. Non inferiamo celle mancanti.
- 108 letture precedenti e 33 Unioni/Bacini identiche per testo, griglia,
  origine, colonne e avviso bordo. Unico conflitto precedente Colonne p. 1.
- Chrome Playwright su loopback, pagina limitata all'origine e server con
  uscite solo locali. Entrambi i conflitti fino al PUT, ricerca della
  modifica e citazione nel rettangolo dopo riapertura. Controlli Bordi,
  Colonne, Conflitti pp. 1, 2 e 5 con unioni, Gruppi e Confini asimmetrici, Porti quattro rotazioni PDF,
  Unioni 7 e 10, Bacini e rimozione Plus, scansione e misto, annullamento,
  correzione, conservazione del digitale e blocco di Rielabora. SHA-256
  dei 17 originali nell'archivio di prova. 573 test app, lint e build,
  73 Rust mirati, fmt e Clippy CLI con test. Nessuna suite Rust completa,
  Linux o secondo browser.

## Misure locali

M4 10 CPU logiche, 24 GiB. Un giro per profilo, processi nuovi poi
seconda lettura con worker nuovo e cache disco conservata. Unioni p. 1
salvo ultima riga, Colonne p. 1 con scelta esplicita. Campioni ogni
25 ms più raccolta, RSS sommata di Chrome, server e figli di elaborazione.
Possibili pagine condivise contate più volte, picchi brevi e CPU di
processi terminati persi. Lettore include import e caricamenti sovrapposti.

| Latin | Freddo / caldo ms | CPU s | Lettore MiB | Picco fino a conferma MiB | Conferma ms | CPU host media |
|---|---|---|---|---|---|---|
| Separatori |429 / 464|0,305 / 0,306|855|979|55|3%|
| Plus |531 / 498|0,371 / 0,385|861|1024|54|3%|
| Plus Chrome CDP ×4 |621 / 526|0,878 / 0,823|858|1021|76|9%|
| Plus con tokenizer |489 / 549|0,377 / 0,371|1238|1379|54|6%|
| Plus con Granite 97M r2 |488 / 515|0,561 / 0,407|2155|2185|58|3%|
| Plus con conflitto |837 / 835|0,613 / 0,576|824|1049|51|9%|

Server Plus 70 MiB, tokenizer 427 e Granite 1373. Negli otto secondi
dopo conferma 1255 e 1860 MiB aggregati, zero e due vettori. Pressione
kernel reale 1, swap già occupato 3143 MiB. CDP rallenta il browser.
Stop esterno worker Unioni +40 a 96 MiB scattato a 98,2, completa a
160 con 136,9. Nessuna macchina piccola fisica o pressione alta.
Requisiti minimi aperti.

Worker isolato senza rete, Colonne a 1288, un thread, due avvii
time -l. Latin 470/470 ms, CPU 450/450 ms, 165 MiB. Separatori
470/470 ms, CPU 450/450, 166 MiB, struttura 0,65/0,66 ms. Plus
540/540 ms, CPU 530/530, 173 MiB, struttura incluso caricamento
77,0/73,7 ms. Disco in MiB, binario 85,49, Latin 12,14, Plus 7,42,
Fast browser 10,22, tokenizer 24,13 e grafo Granite 371,94.
