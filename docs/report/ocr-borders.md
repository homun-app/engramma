# Selezioni che tagliano la cornice · fase 13

16 dicembre 2026, da 3e19e54. Dopo [Verticali](ocr-vertical.md). Obiettivo di revisione su sintetici locali. Misuriamo separatamente testo, forma e contenuto della griglia, avvisi con bordo incluso o escluso e interventi richiesti. Una griglia esatta può avere una cornice tagliata.

## Un solo bordo

[Verifica ripetibile](../../crates/engramma-docs/tests/ocr/verifica_bordi.py) con binario release, directory dei modelli e Verticali.pdf. Raster grigio di pdftoppm con lato lungo 2100, x78 y310 H1120. W = destro − 78. Su due pagine, due modalità e tredici coordinate, 52 letture con testo identico per pagina. Anche le 26 risposte Plus coincidono con la release locale di fase 12, escluso il nuovo avviso.

| Estremo destro esclusivo | Separatori | Plus p. 1 | Plus p. 2 | Avviso |
|---|---|---|---|---|
|1288|aperti|intestazione vuota extra|solo testo|sì|
|1296–1300 inclusi|aperti|intestazione vuota extra|intestazione vuota extra|sì|
|1301–1304, 1308, 1320, 1350|chiusi|sei righe esatte|sei righe esatte|no|

Traccia degli ID con la sonda locale di fase 12, usata solo prima della scelta della griglia. A 1288 p. 2 il primo token di estensione 11 significa tre colonne. Le altre sei righe ne coprono due, con token 30 per tre righe verticali. Il decoder rifiuta la matrice irregolare prima di assegnare i testi. A 1296 il primo token è 10, due colonne. La riga in testa rimane vuota, 762 è assegnato ad Argine e copre Diga e Molo. A p. 1 già a 1288 la prima cella copre due colonne, Levante e Centro conservano le estensioni. A 1301 entrambe le previsioni hanno ancora sette righe. Basta il primo pixel utile della verticale destra perché prevalgano i separatori. Il modello da solo prevede anche cinque righe a p. 1 con 1350. Nessuna coordinata nota al worker, nessuna correzione automatica.

## Scelta e uso

Ricerca mirata del 16 dicembre. [OpenCV 4.13.0](https://docs.opencv.org/4.13.0/dd/dd7/tutorial_morph_lines_detection.html), Apache-2.0 per la libreria, estrae linee con elementi morfologici orientati. [Table Transformer, main](https://github.com/microsoft/table-transformer/blob/main/src/inference.py), MIT, prevede un margine configurabile sui ritagli rilevati. Qui ampliare senza conferma includerebbe pixel esterni alla citazione scelta. Sullo stesso raster il controllo dei segmenti è indipendente dalla previsione e funziona anche senza griglia. Nessun benchmark esterno usato come misura locale, nessuna nuova dipendenza.

[Controllo Rust](../../crates/engramma-cli/src/docs/ocr/latin/grid.rs) sui quattro lati, solo per le due richieste di struttura. Tre tratti scuri perpendicolari al lato, distanziati di almeno 16 pixel, continui dal limite per almeno 40 pixel e un quinto della dimensione (divisione intera). Una linea continua lungo il lato alla stessa soglia vale come chiusura. Si riusano le soglie dei separatori. Linee tratteggiate, oblique, chiare o poche possono sfuggire. Moduli aperti e righe di quaderno possono generare un avviso superfluo.

Documenti → Verticali p. 2 → Seleziona tabella. Fermarsi poco prima della cornice destra, includendo tutte le parole. SLANet_plus (Latin) → Scarta bozza e modifica selezione. Con il rettangolo a fuoco, Maiusc e freccia destra cinque volte, poi ripetere Plus. L'avviso scompare. La scelta di accettare subito rimane disponibile. Nessun nuovo OCR, spostamento o salvataggio implicito. Testo preselezionato per le proposte basate sulle distanze.

## Limiti del filtro della prosa

Generare [Bordi.pdf](../../crates/engramma-docs/tests/ocr/bordi.py) con Pillow e Trebuchet MS di macOS. Aggiungerlo agli input di [verifica_margini.py](../../crates/engramma-docs/tests/ocr/verifica_margini.py). Sei pagine indipendenti dallo sviluppo del segnale, ora viste. Stessa selezione di Verticali con destro 1288 e 1360. Pp. 1–3 hanno lo stesso testo descrittivo per isolare la cornice.

- Pp. 1 e 5, cornice a 1320. Due avvisi e solo testo a 1288, due griglie esatte senza avviso a 1360.
- P. 2, cornice destra interrotta nel documento. A 1288 avviso, a 1360 nessun avviso e ancora solo testo. Ampliare non ripara l'originale. P. 3 senza bordi, solo testo entrambe le volte.
- Pp. 4 e 6, prosa numerata e date. Quattro griglie spurie su quattro, origine aligned, nessun avviso di taglio. Le cifre disattivano il filtro. Confronto diagnostico con la sonda precedente al filtro, sei griglie aligned descrittive recuperabili sui sei ritagli privi di chiusura, ma anche quattro false sulla prosa. In Verticali rimangono zero griglie su dodici ritagli di prosa. Le frasi di due colonne possono alternarsi nel testo.
- Prossimo esperimento proposto, offrire una scelta esplicita tra lettura per colonne e griglia su richiesta, mantenendo il testo iniziale e le bozze. Verificare su nuovi esempi con date, codici e frasi nelle celle. Contare errori di ordine di lettura e revisioni prima di cambiare il filtro.

## Verifiche e misure locali

Invariati gli 88 risultati precedenti di Margini e i 33 di Unioni e Bacini al netto di tempi e avvisi. Gruppi e Confini 32/32, 276 con Como. Unioni 9/9 e 35/35 nei tre margini, a −16 quattro avvisi anche su griglie corrette (pp. 1, 3, 5 e 8). Chrome su loopback con richieste pagina limitate all'origine e server senza uscite esterne. Verticali pp. 1–2 con modifica manuale fino alla ricerca e citazione, anche p. 2 accettata senza ampliamento. Verificata la normalizzazione preesistente a quattro decimali tra selezione e PUT. Porti quattro rotazioni, Unioni 7 e 10, Gruppi e Confini p. 1, Bacini con correzione e rimozione Plus, misto e scansione con annullamento, scarto, testo digitale, correzioni e OCR accettato protetti. Blob SHA-256. Build ordinaria offline con modelli locali, 570 test app, lint, 72 Rust mirati, fmt e Clippy CLI con test. Nessuna suite Rust completa o Linux.

Apple M4, 10 CPU logiche, 24 GiB. Un giro per profilo, processi nuovi poi ripetizione dopo scarto con nuovo worker e cache disco conservata. Unioni p. 1 salvo ultima riga con separazione manuale su Gruppi. RSS sommata ogni 25 ms più raccolta, pagine condivise potenzialmente contate più volte, picchi brevi persi. CPU stimata cumulata. Lettore incluso import.

| Latin | Freddo / caldo ms | CPU s | Lettore MiB | Picco fino a conferma MiB | Conferma ms | CPU host media |
|---|---:|---:|---:|---:|---:|---:|
| Separatori |480 / 498|0,307 / 0,362|857|978|54|6%|
| Plus |495 / 498|0,381 / 0,376|845|1016|54|5%|
| Plus, Chrome CDP ×4 |497 / 529|0,750 / 0,780|862|1024|83|4%|
| Plus con tokenizer |569 / 497|0,416 / 0,368|1205|1340|54|6%|
| Plus con Granite 97M r2 |538 / 515|0,641 / 0,407|2118|2265|55|6%|
| Plus Gruppi |870 / 867|0,500 / 0,453|815|1035|53|6%|

Picco server 64 MiB su Plus, 393 con tokenizer e 1409 con Granite. Negli otto secondi dopo conferma 1216 e 1875 MiB aggregati, zero e due vettori. Caricamenti sovrapposti. Pressione kernel reale 1, swap già occupato 3167 MiB. CDP rallenta il browser soltanto. Stop esterno sperimentale sul worker Unioni +40 a 96 MiB scattato a 108,1, completa a 160 con 136,8. Docker inattivo, nessuna macchina piccola fisica o pressione elevata. Minimi aperti.

Worker isolato Verticali p. 2 a 1288, un thread, due avvii per modalità con time -l. Latin testo 320/300 ms, CPU 300/290 ms, 164 MiB. Separatori 300/300 ms, CPU 290/290 ms, 163 MiB, struttura 0,68/0,69 ms. Plus 370/380 ms, CPU 360/370 ms, 168 MiB, struttura con caricamento 73,4/75,2 ms. Il timer struttura termina prima del controllo del bordo, incluso nel tempo complessivo. Disco in MiB, binario 85,36, Latin 12,14, Plus 7,42, Fast browser 10,22, tokenizer 24,13 e grafo Granite 371,94.
