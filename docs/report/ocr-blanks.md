# Vuoti e continuazioni · fase 16

16 dicembre 2026, da bb73bb3. Dopo [Conflitti](ocr-conflicts.md).
Prima della verifica abbiamo fissato griglia esatta inclusi i vuoti,
lato dei valori, continuazioni spezzate, falsi conflitti sulle unioni
e interventi necessari. Due ritagli correlati per pagina. Solo PDF
sintetici locali. Nessuna stima di accuratezza generale.

## Un solo bordo

Conflitti.pdf, pdftoppm grigio lato 2100, x78 y310 H1120. Varia solo
il destro esclusivo. CLI release prima e dopo, un thread, due tracce
per pagina a 1288 e 1360 dalla sonda locale di fase 12. Il testo Latin
resta identico per pagina. Nessuna traccia delle parole nell'app.

| Destro | P. 4 prima | P. 6 prima |
|---|---|---|
|1287, 1288, 1289|esatta|esatta|
|1320|esatta|Genova con Vela 72|
|1359|titoli insieme|Genova con Vela 72|
|1360|titoli insieme|senza griglia|
|1361|esatta|senza griglia|

P. 4, Plus restituisce cinque coppie in entrambi i casi. A 1288
Lotto occupa x695–798 e ricade interamente nei due rettangoli di
testa. Vince il centro destro. A 1360 Lotto occupa x694–799 e il
rettangolo sinistro si estende fino a 1117,45 contro 832,82. A parità
di sovrapposizione il centro sinistro è più vicino e vince. Bosco
è privo di lotto. P. 6 a 1288 cinque coppie, a 1360 il token 30
estende la cella sinistra della terza riga su tre righe, y442–903.
Genova e Savona finiscono nella stessa cella su linee diverse.
La griglia viene scartata. Vela 72 è a destra, senza scalo.

## Alternative

[FastTab, Hamdi et al., 21 maggio 2026](https://arxiv.org/pdf/2605.22422)
stima conteggi e intestazioni con raffinamenti ricorsivi, localizza
i separatori per asse e usa le regioni della griglia per le estensioni.
La figura 5 riporta su FinTabNet S-TEDS 98,2 senza rotazione e 97,5
con rotazioni casuali entro 5°. È una misura pubblicata di struttura.
Non misura l'associazione delle parole di Latin né i costi su questo Mac.
[Repository ufficiale](https://github.com/hamdilaziz/FastTab/tree/0807eb952c8ef51ba6581f6c73b07fb6c6ca8a16)
alla verifica del 16 dicembre con README e licenza Apache 2.0 soltanto,
nessuna release. Nessun peso verificato o prova locale.

[SEMv3, 20 maggio 2024](https://arxiv.org/abs/2405.11862)
([codice Apache 2.0](https://github.com/Chunchunwumu/SEMv3))
regredisce gli scostamenti dei separatori da punti chiave e decide
le unioni in un secondo passo. Interessante su linee deformate.
Nessuna verifica locale dei pesi o del runtime. Il [confronto
Table Transformer](ocr-conflicts.md) sui medesimi input dava sei righe
su entrambe le pagine. Qui confrontiamo direttamente le assegnazioni
del modello con la disposizione fisica, senza altre inferenze.

## Revisione

La [geometria](../../crates/engramma-cli/src/docs/ocr/latin/sparse.rs)
riusa le fasce delle righe complete. Solo con lettura per colonne,
senza cornice aperta rilevata, richiede almeno tre coppie, incluse le
prime due, e ogni distanza fra linee entro il 20% della prima.
Tolleranza esplorativa simmetrica rispetto al limite inferiore già
usato. Un frammento deve intersecare una sola fascia. Restano i
controlli sulla prosa. In una prima prova senza controllo sulla cornice
Verticali p. 2 a 1288 perdeva la vera unione di 762 nella proposta.
Ripristinata l'astensione. Possibili errori su cornici non rilevate.

[Contratto](../serve.md) invariato nei tipi. Se manca la griglia,
offriamo quella fisica. Se una griglia Plus a due colonne è diversa
resta disponibile accanto a quella fisica. Testo iniziale selezionato.
Nella griglia fisica o nell'unica griglia semplice con lettura per
colonne, una riga parziale dopo una coppia completa dalla seconda
riga in poi può essere unita alla precedente. La scelta è reversibile.
Le correzioni di ciascun intervallo e le intestazioni per configurazione
si conservano fino alla chiusura. Nessuna deduzione semantica dai nomi.
Non si concatenano serie di righe parziali consecutive con questo comando.
Resta il percorso [multilinea](ocr-boundaries.md) per intervalli brevi.
Solo la bozza confermata entra nell'indice.

## Risultati

- Conflitti pp. 4 e 6 da 8 a 14 griglie esatte ottenibili su 14.
  Quattro alternative, due recuperi dopo astensione. Sulle sei pagine
  ai due bordi richiesti da 10 a 12/12, vere unioni 6/6 senza conflitti.
  Invariati 118 altri risultati su 120 e 33 Unioni/Bacini esclusi tempi.
- [Vuoti](../../crates/engramma-docs/tests/ocr/vuoti.py), sei nuove
  pagine ora viste. Stessi ritagli su bb73bb3 e build finale.
  Da 6 a 10/12 esatte scegliendo la proposta, normalizzando i ritorni
  a capo interni. Pp. 1–3, otto vuoti su otto al posto giusto.
  Tre astensioni recuperate e un conflitto a p. 3 a 1360, dove Plus
  associa 463 a Siena. La lettura fisica lascia Lucca senza carico e
  463 senza deposito. Pp. 4–5, quattro continuazioni ravvicinate su
  quattro corrette. P. 6, nord a passo ordinario resta separato in
  entrambi i ritagli. Una scelta aggiuntiva per ciascuno porta a 12/12.
  Nessuna correzione di caratteri necessaria. Non usare il 12/12
  come risultato automatico.
- Generare Vuoti.pdf con Pillow e Arial macOS. Aggiungere ai PDF di
  fase 15, passare binario, directory modelli e directory PDF a
  [verifica_margini.py](../../crates/engramma-docs/tests/ocr/verifica_margini.py).
  Passare il JSONL su stdin a vuoti.py score, conflitti.py score e
  colonne.py score. Attesi esclusi dal runtime.
- Chrome Playwright, pagina limitata all'origine, server con uscite solo
  locali. Documenti → Conflitti → Seleziona tabella → SLANet_plus (Latin).
  Regione [0.0523,0.1478,0.9064,0.6808], oppure destro 0.8584.
  A 1360 p. 4 scegliere Griglia per righe Latin, p. 6 Usa la griglia.
  Verificati entrambi i bordi fino alla citazione dopo riapertura.
  Vuoti pp. 3–6 inclusa unione, separazione, ripristino delle modifiche
  e ricerca di Levante a p. 6. Anche Colonne, unioni reali, Gruppi
  e Confini asimmetrici, Porti quattro rotazioni, Unioni 7 e 10,
  Bacini, scansione, misto, correzione, digitale e blocco di Rielabora.
  SHA-256 dei 18 originali nella prova isolata. 574 test app, lint,
  build, 74 Rust mirati, fmt e Clippy CLI con test. Nessuna suite
  Rust completa, Linux o altro browser.

## Misure locali

Apple M4, 10 CPU logiche, 24 GiB. Un giro per profilo, Unioni p. 1
salvo l'ultimo su Conflitti p. 4 a 1360. Avvio dei processi a freddo
poi seconda lettura con worker nuovo, cache disco conservata.
RSS di Chrome, server e figli sommate ogni 25 ms più raccolta.
Possibili doppi conteggi di pagine condivise, picchi e CPU di figli
brevi persi. Il lettore comprende import e caricamenti concorrenti.
Carico variabile, anche una suite Cargo esterna sul Mac.

| Latin | Freddo / caldo ms | CPU s | Lettore MiB | Picco fino a conferma MiB | Conferma ms | CPU host media |
|---|---|---|---|---|---|---|
| Separatori |431 / 448|0,316 / 0,313|860|983|55|5%|
| Plus |483 / 680|0,386 / 0,397|860|1009|53|5%|
| Plus Chrome CDP ×4 |593 / 525|0,817 / 0,786|863|1025|84|4%|
| Plus e tokenizer |474 / 497|0,376 / 0,382|1232|1383|58|1%|
| Plus e Granite 97M r2 |501 / 531|0,412 / 0,384|1901|1967|55|4%|
| Plus con conflitto |837 / 835|0,428 / 0,400|882|1098|51|4%|

Server Plus 64 MiB, con tokenizer 429, Granite 1121. Negli otto secondi
dopo conferma 1258 e 1843 MiB aggregati, zero e due vettori. Pressione
kernel reale 1, swap occupato 3143 MiB. CDP rallenta il browser.
Stop esterno del worker Unioni +40 a soglia 96 MiB scattato a 108,1,
completa a soglia 160 con 136,8. Nessuna pressione alta o macchina
piccola fisica. Requisiti minimi aperti.

Worker isolato senza rete su Conflitti p. 4, destro 1360, un thread,
due processi consecutivi con time -l. Latin 290/290 ms, CPU 290/280 ms,
159 MiB. Separatori 330/310 ms, CPU 300/300, 159 MiB, struttura
0,72/0,72 ms. Plus 370/370 ms, CPU 350/360, 166 MiB, struttura con
caricamento 73,6/72,9 ms. Disco in MiB, binario 85,49, Latin 12,14,
Plus 7,42, Fast browser 10,22, tokenizer 24,13 e grafo Granite 371,94.
