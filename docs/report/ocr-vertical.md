# Righe mancanti ed estensioni verticali · fase 12

16 dicembre 2026, da db2cba9. Dopo [Margini](ocr-margins.md). Criteri di verifica fissati prima della riserva: conservare tutte le coppie, le celle coperte e i vuoti, nessuna griglia sulla prosa, contare separatamente astensioni, modifiche necessarie e griglie esatte. Solo sintetici locali.

## Quale riga manca

Coordinate relative al raster di selezione, pagina con lato lungo 2100. Traccia temporanea di ID e minimi/massimi dei poligoni di Plus prima di decode, poi riquadri Latin in ordine fisico. Nessuna registrazione di contenuti nella build consegnata.

- Gruppi p. 1 x145 y290 W1193 H1132. Latin legge otto linee. Plus produce sette sequenze 5,48,6 (una cella) e termina. Le fasce verticali arrotondate sono 6–163, 200–393, 372–548, 494–639, 601–731, 724–867, 843–1017. I centri di Meta, Milano, San, Pietro, Terme, Bari e Lecce ricadono nell'ordine nelle sette fasce. Roma 1009–1069 e 513 1008–1066 sfiorano l'ultima ma entrambi i centri sono fuori. **Manca la riga autonoma di Roma 513**. Il decoder normale richiede più colonne e il recupero precedente richiedeva conteggi uguali. La perdita precede l'assegnazione. Spostare solo il bordo sinistro a 144 o quello alto a 291 ripristina otto righe. È una sensibilità della previsione al ricampionamento del ritaglio su lato 488. La causa interna della terminazione del modello resta ignota.
- Margini p. 2 x145 y350 W1260 H1072. Sei linee e sei righe, ma il token 29 apre una cella verticale a sinistra sulle righe 4 e 5, y519–792. Include 276 a 658–736. Il numero viene quindi scritto all'inizio dell'estensione, accanto a Maggiore (490–556), lasciando ↑ accanto a Como (661–726). La fase 11 si asteneva. L'errore ricompare nella previsione anche con bordo alto 349 o destro 1404.
- Ritaglio esatto e otto variazioni di un pixel, un bordo alla volta. Da 2/9 e 6/9 griglie rispettivamente a 9/9 per entrambi, identiche per documento. Nella matrice originaria Gruppi e Confini 32/32 contro 31/32. Margini p. 2 quattro proposte su quattro. Il testo resta preselezionato. In Gruppi separare Lecce da Bari per lasciare la distanza vuota, mantenere San Pietro Terme unito. In Margini mantenere Lago Maggiore unito e 276 con Como. Nessun recupero automatico in memoria.

## Decisione

Ricerca mirata del 16 dicembre. [SEMv3, IJCAI 2024](https://ijcai.org/proceedings/2024/132) separa il rilevamento dei confini dalle azioni di unione. Solo articolo, licenza di riuso del codice e dei pesi non verificata. [Table Transformer, main, MIT](https://github.com/microsoft/table-transformer/blob/main/src/postprocess.py) riconcilia celle estese, righe e colonne prima di assegnare i testi. Nessun benchmark pubblicato riportato come misura locale. Rimane [Plus](ocr-structure.md) con lo stesso export e runtime. Sui medesimi raster abbiamo confrontato la previsione con i separatori grafici e le coppie fisiche già disponibili. Un altro modello o una seconda lettura aggiungerebbero costo senza risolvere la distinzione semantica tra continuazione e valore assente.

- In modalità Plus si verifica anche la griglia chiusa. In due colonne un'estensione verticale delimitata da bordi ha precedenza anche se la sequenza del modello è irregolare. Una cella coperta ha ↑, una misura assente resta vuota.
- [Geometria](../../crates/engramma-cli/src/docs/ocr/latin/sparse.rs) e [decodifica](../../crates/engramma-cli/src/docs/ocr/latin/slanet.rs). Con una sola riga prevista in meno nelle sequenze collassate, oppure un'estensione che spezza una coppia, si riusano le condizioni di fase 11 e si richiedono almeno tre righe dati raggruppate con interi ASCII nella stessa colonna e lettere nell'altra. In caso di conflitto si offre solo l'alternativa fisica con i [confini modificabili](ocr-boundaries.md), mai l'abbinamento contraddetto. Testo disponibile separatamente. Nessuna deduzione automatica del significato di Lecce. La restrizione esclude decimali e unità nel nuovo recupero.
- Senza griglia chiusa, con struttura a due colonne o collassata, almeno otto frammenti, almeno tre quarti di più parole e nessuna cifra, si lascia il testo. Euristica esplorativa derivata da pp. 3–4. Può escludere vere tabelle descrittive e lasciar passare prosa numerata. Il testo piano può alternare le colonne.

## Controlli

Generare Verticali.pdf con [verticali.py](../../crates/engramma-docs/tests/ocr/verticali.py), Pillow e font macOS. Aggiungerlo ai tre PDF di fase 11 e ripetere [verifica_margini.py](../../crates/engramma-docs/tests/ocr/verifica_margini.py) con binario, modelli e directory dei PDF. 88 letture. Stesse quattro selezioni di Margini per ogni pagina nuova.

- P. 1 Levante e Centro su due righe, vuoto dopo 521. P. 2 quota 762 comune ad Argine, Diga e Molo. Con cornice intera 6/6 esatte, prima 5/6. A x78 y310 W1210 H1120 il bordo destro a 1300 è fuori. P. 1 intestazione vuota aggiunta da rimuovere, p. 2 solo testo, come prima.
- Pp. 3 e 4 prosa allineata e sfalsata, da cinque griglie spurie su otto a zero. Pp. 5 e 6 aggiunte dopo la modifica, Viola copre 725, 819 e 526 in 4/4 e prosa senza griglia in 4/4. Totale 10/12 strutture esatte e 0/12 proposte sulla prosa. Pagine ora viste, ritagli correlati.
- Unioni e Bacini 33 griglie invariate, Unioni 9/9 e 35/35 per ciascun margine 0, +40, −16. Chrome su archivi isolati, server limitato al loopback, pagina vincolata alla stessa origine. Gruppi e Margini sui due ritagli, bozze separate, ricerca e citazioni dopo reload. Verticali pp. 1–2 fino alla citazione, controlli pp. 3–4 sul primo PDF e pp. 2 (taglio) e 6 sul definitivo. Porti quattro rotazioni, Unioni 7 e 10, Confini 1, Bacini con correzione Iodio e rimozione Plus, misto e scansione con annullamento, scarto, testo digitale, correzioni e OCR accettato protetti. Blob SHA-256 verificati. Worker senza rete e modelli locali installati.

## Misure locali

M4, 10 CPU logiche, 24 GiB. Un giro a profilo dopo i test, Chrome e server nuovi, prima lettura e ripetizione dopo scarto con nuovo worker e cache disco intatta. RSS aggregata ogni 25 ms più raccolta, possibili duplicazioni e picchi persi. CPU cumulata stimata dei processi osservati. Lettore incluso import. Unioni p. 1 salvo ultima riga, che include attivazione griglia e separazione di Lecce.

| Latin | Freddo / caldo ms | CPU s | Lettore MiB | Picco fino alla conferma MiB | Conferma ms | CPU host media |
|---|---:|---:|---:|---:|---:|---:|
| Separatori |479 / 449|0,302 / 0,275|852|978|52|4%|
| Plus |531 / 513|0,357 / 0,378|859|1015|54|4%|
| Plus, Chrome ×4 CDP |523 / 526|0,796 / 0,776|845|1023|84|3%|
| Plus con tokenizer |600 / 547|0,394 / 0,386|1207|1343|55|5%|
| Plus con Granite 97M r2 |490 / 497|0,471 / 0,386|2139|2139|55|5%|
| Plus, Gruppi x145 y290 |870 / 868|0,481 / 0,438|818|1034|54|2%|

Server fino a 63 MiB con Plus su Unioni, 391 con tokenizer e 1338 con Granite. Otto secondi dopo conferma, picchi aggregati 1219 e 1823 MiB, zero e due vettori. Caricamenti sovrapposti, differenze tra profili non attribuibili a un singolo componente. Pressione kernel reale 1 e swap già impegnato 3183 MiB. CDP rallenta solo Chrome.

Worker isolato Gruppi x145, un thread e due avvii per profilo, time -l. Latin testo 350/330 ms, CPU 330/320 ms, RSS 163 MiB. Separatori 330/330 ms, 163 MiB, struttura 0,79/0,74 ms. Plus 400/410 ms, CPU 390/400 ms, 167 MiB, struttura compreso caricamento 73,6/72,8 ms. Stop esterno sperimentale su Unioni +40 a 96 MiB, interrotto a 108,25. A 160 completa con 137. Nessuna macchina piccola fisica o pressione elevata. Requisiti minimi aperti.

Disco MiB, binario release 85,4, Latin 12,1, Plus 7,42, Fast browser 10,2, tokenizer 24,1 e grafo Granite 372. Nessuna dipendenza aggiunta. Build e lint Node 24, 570 test app, release offline, 71 test Rust mirati, fmt e Clippy CLI con test. Nessuna suite Rust completa o Linux.

Prossima proposta, isolare il taglio del bordo destro alle pp. 1 e 2 variando solo quel bordo. Verificare quando suggerire di ampliare manualmente la selezione, senza estenderla automaticamente. Aggiungere controlli di prosa numerata e tabelle descrittive.
