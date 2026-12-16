# Righe parziali consecutive · fase 17

16 dicembre 2026, da 8125f5b. Dopo [Vuoti](ocr-blanks.md).
Criteri fissati prima della verifica sui nuovi esempi sintetici.
Confrontiamo entrambe le griglie con la matrice attesa, inclusi vuoti,
lato dei valori e vere estensioni. Contiamo a parte le operazioni
necessarie, le astensioni, gli errori senza avviso e le regressioni.
Due ritagli correlati per pagina. Nessuna stima di accuratezza generale.

## Perché lasciare la scelta

[PubTables-1M, CVPR 2022, algoritmo 1](https://openaccess.thecvf.com/content/CVPR2022/papers/Smock_PubTables-1M_Towards_Comprehensive_Table_Extraction_From_Unstructured_Documents_CVPR_2022_paper.pdf)
normalizza le annotazioni PMCOA. Fuori dalla testata, una sola voce
nella prima colonna può diventare un titolo di gruppo. Applicando quel
criterio a Lucca si perderebbe il significato del vuoto.
[InstructTable v2, 17 aprile 2026](https://arxiv.org/abs/2604.02880v2)
studia invece addestramento con istruzioni e indizi semantici per
celle vuote e unite. Solo articoli consultati, nessun codice o peso
adottato, licenze di distribuzione e costi locali da verificare.
I benchmark pubblicati non misurano il ripristino delle correzioni
in questo lettore. Per il confronto locale usiamo le assegnazioni di
Plus, le righe fisiche Latin e l'astensione già disponibili.

## Un solo bordo

Vuoti p. 3, pdftoppm grigio lato 2100, x78 y310 H1120. Destro esclusivo
1287, 1288 e 1320, griglia fisica esatta. A 1289 Plus unisce i titoli.
A 1359, 1360 e 1361 associa 463 a Siena. A 1360 la sonda di fase 12
mostra una cella sinistra estesa da y592,5 a 901,7 nel ritaglio.
A destra 463 occupa y593–645 e 735 y757–811. A 1288 il modello
prevede cinque righe per sei linee. Testo invariato, griglia fisica
esatta in tutti e sette i casi, risposte del worker identiche a fase 16.

In Documenti → Vuoti.pdf → pagina 3 → Seleziona tabella → SLANet_plus
(Latin), regione [0.0523,0.1478,0.9064,0.6808], scegliere Griglia per
righe Latin. A destra 0.8584 scegliere Usa la griglia. Lasciare spuntate
le due nuove righe prima di Lucca e 463. Togliendo solo la seconda si
può provare un'associazione errata e poi annullarla. La bozza separata
conserva Lucca senza carico, 463 senza deposito e Siena con 735.

## Modifiche e limiti

[Geometria](../../crates/engramma-cli/src/docs/ocr/latin/sparse.rs).
Nel solo percorso regolare bastano tre coppie complete in qualsiasi
posizione per stimare le due fasce. Le prime due linee fisiche danno
il passo e tutte le distanze devono rispettare la tolleranza del 20%.
Restano i filtri su cornici tagliate, prosa e sovrapposizioni.
Il percorso a distanza breve richiede ancora due coppie iniziali.

[Revisione](../../app/src/lib/spacing.ts). Una sequenza di righe
parziali può iniziare in testa. Include la coppia precedente se
questa non è la prima riga. Si può unire tutto o scegliere i singoli
confini. Ogni intervallo conserva le proprie correzioni fino alla
chiusura. Nessuna modifica automatica di testo, selezione o indice.
Le celle unite e quelle con ritorni a capo restano fuori da questi
controlli. Una prima riga parziale potrebbe essere un titolo.
L'utente può ancora scegliere una griglia errata o unire valori distinti.

## Risultati

- [Parziali](../../crates/engramma-docs/tests/ocr/parziali.py), sei nuove
  pagine ora viste. Su 8125f5b quattro griglie esatte disponibili su 12.
  Ora 8/12 scegliendo la proposta. Pp. 1–2 recuperate due astensioni a
  1360 e due errori a 1288, titolo esteso e Cervo con 256. Pp. 3–4
  una sola unione esplicita per ritaglio per Palazzo della Musica e
  Carta da disegno. A 1360 p. 4 scegliere prima la griglia Latin.
  Totale 12/12 con revisione. Pp. 5–6 unioni vere 4/4 senza conflitti.
  Astenersi sempre dalle unioni evita falsi abbinamenti sulla griglia
  fisica ma spezza tutte e quattro le continuazioni. Unire sempre
  sbaglia su p. 2 e su Vuoti p. 3. Gli attesi servono solo alla verifica.
- Invariati i 132 risultati precedenti di verifica_margini e i 33
  Unioni/Bacini esclusi tempi. Generare Parziali.pdf con parziali.py,
  Pillow e font macOS nella cartella PDF di fase 16. Passare binario
  release, cartella modelli e cartella PDF a verifica_margini.py.
  Leggere il JSONL su stdin con parziali.py score --check, vuoti.py
  score, conflitti.py score e colonne.py score.
- Chrome Playwright su loopback, pagina limitata all'origine e server
  limitato a uscite locali. Vuoti p. 3 e Parziali pp. 1–4 ai due bordi
  fino alla citazione dopo riapertura. Provate modifiche temporanee
  e ripristino, ricerca di 463 e della correzione Gemma. Anche Costa,
  Gruppi e Confini asimmetrici, Porti quattro rotazioni, Unioni 7 e 10,
  Bacini, scansione, misto, digitale, correzioni e blocco di Rielabora.
  SHA-256 dei 19 originali verificati nell'archivio di anteprima.
  576 test app, lint e build, 75 Rust mirati, fmt e Clippy CLI con test.
  Nessuna suite Rust completa, Linux o altro browser.

## Misure locali

Apple M4, dieci CPU logiche, 24 GiB. Un giro per profilo su Unioni
p. 1, ultimo su Vuoti p. 3 a 1360. Avvio dei processi a freddo,
seconda lettura con worker nuovo e cache disco conservata. Come in
fase 16, somma RSS Chrome, server e figli ogni 25 ms più raccolta.
Possibili doppi conteggi di memoria condivisa e perdita di picchi
e CPU dei figli brevi. Il lettore comprende import e caricamenti
concorrenti. La durata include l'interazione automatizzata in Chrome.

| Latin | Freddo / caldo ms | CPU s | Lettore MiB | Picco fino a conferma MiB | Conferma ms | CPU host media |
|---|---|---|---|---|---|---|
| Separatori |433 / 531|0,306 / 0,328|856|986|55|9%|
| Plus |585 / 666|0,435 / 0,455|842|1019|112|8%|
| Plus Chrome CDP ×4 |574 / 610|0,851 / 0,899|860|1023|83|6%|
| Plus e tokenizer |549 / 531|0,393 / 0,405|1244|1384|54|10%|
| Plus e Granite 97M r2 |572 / 564|0,657 / 0,395|2105|2262|55|2%|
| Plus su Vuoti |838 / 834|0,435 / 0,416|852|1062|53|9%|

Server Plus 70 MiB, con tokenizer 431 e Granite 1381. Negli otto secondi
dopo conferma 1260 e 1855 MiB aggregati, zero e due vettori. Pressione
kernel reale 1, swap occupato 3143 MiB. CDP rallenta il browser.
Stop esterno worker Unioni +40 a soglia 96 MiB scattato a 98,0,
completa a soglia 160 con 136,8. Nessuna pressione alta o macchina
piccola fisica. Requisiti minimi aperti.

Worker isolato senza rete su Vuoti p. 3, destro 1360, un thread,
due processi consecutivi con time -l. Latin 310/300 ms, CPU 300/300 ms,
159 MiB. Separatori 300/310 ms, CPU 290/290 ms, 159 MiB, struttura
0,73/0,73 ms. Plus 380/420 ms, CPU 370/400 ms, 166 MiB, struttura con
caricamento 75,2/92,1 ms. Disco in MiB, binario 85,49, Latin 12,14,
Plus 7,42, Fast browser 10,22, tokenizer 24,13 e grafo Granite 371,94.
