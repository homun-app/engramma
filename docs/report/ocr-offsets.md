# Passo e compensazione angolare · fase 19

16 dicembre 2026, da 1793435. Dopo [Brevi](ocr-short.md).
Nell'app, Documenti → Brevi.pdf p. 8 → Seleziona tabella →
SLANet_plus (Latin) → Usa la griglia. Togliere la spunta a
**Nuova riga prima di «Tram | □»** e verificare Tram 723. A p. 7
scegliere Griglia per righe Latin e lasciare 513 e Tevere separati.
Il testo iniziale resta selezionato fino alla scelta. Il salvataggio
richiede sempre conferma.

## Diagnosi e confronto

[img2table 2.0.0](https://pypi.org/project/img2table/), MIT, 10 maggio
2026. La [documentazione del ramo principale](https://github.com/xavctn/img2table/blob/main/docs/table-detection-algorithms.md)
descrive spazi ricorrenti fra colonne e validazione delle righe tramite
allineamento, regolarità e presenza di celle. Questi segnali aiutano a
riconoscere una tabella, ma non stabiliscono se due frammenti facciano
parte della stessa voce. Solo consultazione, nessun benchmark esterno
trasferito a Engramma. Confronto locale fra Plus, geometria Latin e
astensione sullo stesso ritaglio. Nessuna dipendenza aggiunta.

pdftoppm grigio, lato lungo 2100, x78 y310 H1120. Nel lettore
[0.0523,0.1478,0.8584,0.6808] oppure 0.9064 come terza coordinata.
Traccia temporanea dei quadrilateri accettati, prima della struttura.
Sulle due pagine il dislivello disegnato è 44 pixel e il passo 164.

|Pagina e destro esclusivo|Angolo mediano DB|Sovrapposizione verticale originale|Dopo compensazione|
|---|---:|---:|---:|
|7 a 1288|0°|8 px|8 px|
|7 a 1360|0°|10 px|10 px|
|8 a 1288|1,43°|9 px|separazione 6,30 px|
|8 a 1360|1,38°|12 px|separazione 4,72 px|

L'angolo stimato può essere diverso da zero anche su pagine dritte.
A pagina 8, destro 1288, i centri di 723 e Tram distano 45 pixel
sulla pagina e 59,94 dopo proiezione. [DB](../../crates/engramma-cli/src/docs/ocr/latin/db.rs)
li separa già nel testo. Il controllo precedente usava solo il primo
sistema di coordinate e scartava il passo inferiore al 30%.

[Secondo controllo](../../crates/engramma-cli/src/docs/ocr/latin/sparse.rs)
solo dopo il fallimento dei controlli precedenti. Prima riga parziale,
due frammenti in bande opposte sovrapposti sulla pagina ma disgiunti
nel riferimento DB, poi almeno tre coppie complete e nessun altro vuoto.
Ricalcoliamo tutti gli intervalli nel riferimento DB con le stesse
soglie. Restano i vincoli su prosa, corridoio e cornice tagliata.
Nessuna modifica a riconoscimento, riquadri o indice. Mostriamo le
righe separate, con unione reversibile e modifiche per intervallo.

Variando solo il destro fra 1287, 1288, 1289, 1320, 1359, 1360 e
1361, p. 7 passa da cinque a sette griglie esatte disponibili
(recuperi a 1320 e 1359), p. 8 da sette astensioni a sette griglie
da unire manualmente. Testo identico prima e dopo a parità di bordo.

## Verifica su sintetici

[Generatore](../../crates/engramma-docs/tests/ocr/scarti.py) con Pillow
e font macOS. Passare a scarti.py la cartella dei PDF di fase 18,
eseguire verifica_margini.py con binario, cartella modelli e cartella
PDF. Passare il JSONL su stdin a scarti.py score --check e brevi.py
score --check. Per il confronto precedente omettere --check.
Unità di misura come in fase 18, intera griglia inclusi vuoti ed
estensioni. Disponibile significa presente fra le proposte. La revisione
conta anche le matrici ottenibili cambiando confini senza riscrivere
testo. Gli attesi servono solo alla valutazione. Due margini correlati.

|Serie|Disponibili prima → dopo|Con revisione prima → dopo|
|---|---:|---:|
|Brevi|10 → 10 su 16|14 → 16 su 16|
|Scarti, 513 e Tevere|13 → 14 su 14|13 → 14 su 14|
|Scarti, Tram e 723|3 → 3 su 14|8 → 14 su 14|
|Verifica|14 → 14 su 16|14 → 14 su 16|

Scarti ripete le due pagine a 28, 36, 40, 44, 48, 52 e 60 pixel,
traslando il seguito. A 36 Tram richiede l'unione solo a 1288, da
40 in poi a entrambi i bordi. A 48 il recupero di Tevere è a 1288.
In undici casi la sola griglia proposta per Tram è ancora separata.

Verifica, otto pagine indipendenti ora viste. Coppie realmente sfalsate
4/4, vuoti opposti 2/2 scegliendo la proposta separata. Sei conflitti.
Pendenze ±3° e titoli estesi 8/8 senza conflitti. A p. 4 Monte e Colle
nella stessa colonna a 42 pixel, due astensioni con testo corretto.
Nessun guadagno sul campione indipendente. Invariati 205 dei 207
risultati precedenti inclusi 33 Unioni e Bacini, tempi esclusi.
Cambiano solo griglia e origine di Brevi p. 8.

Chrome Playwright, pagina confinata all'origine, server su loopback con
uscite esterne negate. Sedici percorsi su archivi isolati. Brevi 7–8
ai due margini, bozze separate, unione e ripristino, ricerca di 513 e
723 dopo riapertura con citazione di regione. Verifica pp. 1–4,
Distanze, Gruppi e Confini asimmetrici, Porti quattro rotazioni,
Unioni 7 e 10, Bacini e Misto. Controllati correzioni, testo digitale,
blocco di Rielabora e SHA-256 dei 23 originali dell'anteprima.
577 test app, lint e build, 78 Rust mirati, fmt e Clippy CLI con test.
Nessuna suite Rust completa, Linux o altro browser.

## Misure locali

Apple M4, dieci CPU logiche, 24 GiB. Un giro per profilo, Unioni p. 1,
ultimo su Brevi p. 8 a 1360. Avvio dei processi a freddo e secondo
worker con cache disco conservata. Tempi di interazione automatizzata,
CPU cumulata stimata, RSS sommata di Chrome, server e figli campionata
ogni 25 ms più raccolta. Possibili doppi conteggi e picchi persi.
Il lettore include import e caricamenti concorrenti.

| Latin | Freddo / caldo ms | CPU s | Lettore MiB | Picco fino a conferma MiB | Conferma ms | CPU host media |
|---|---|---|---|---|---|---|
| Separatori |481 / 481|0,303 / 0,286|856|980|56|6%|
| Plus |483 / 548|0,359 / 0,393|860|1026|54|7%|
| Plus Chrome CDP ×4 |722 / 640|1,054 / 0,936|849|1010|85|7%|
| Plus e tokenizer |551 / 498|0,406 / 0,390|1227|1363|55|3%|
| Plus e Granite 97M r2 |490 / 494|0,488 / 0,383|2094|2094|54|4%|
| Plus su Brevi |837 / 836|0,432 / 0,419|996|1199|53|6%|

Server Plus 73 MiB, con tokenizer 415 e con Granite 1280. Negli otto
secondi dopo la conferma 1238 e 1743 MiB aggregati, zero e due vettori.
Pressione kernel reale 1, swap occupato 3135 MiB. CDP rallenta il
browser. Stop esterno del worker Unioni +40 a soglia 96 MiB scattato a
108,3, completa a soglia 160 con 136,8. Nessuna prova fisica su macchina
piccola o ad alta pressione. Requisiti minimi aperti.

Worker isolato senza rete su Brevi p. 8 a 1360, un thread, due processi
consecutivi con time -l. Latin 300/300 ms, CPU 280/280 ms, 159 MiB.
Separatori 290/290 ms, stessa CPU e RSS, struttura 0,73/0,75 ms.
Plus 360/370 ms, CPU 350/350 ms, 166 MiB, struttura con caricamento
70,11/69,87 ms. Disco in MiB, binario 85,49, Latin 12,14, Plus 7,42,
Fast browser 10,22, tokenizer 24,13 e grafo Granite 371,94.
