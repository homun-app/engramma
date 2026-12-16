# SLANet_plus nelle impostazioni e correzione delle griglie · fase 6

16 dicembre 2026, da [fase 5](ocr-structure.md). Nessuna nuova campagna di confronto.

## Prova in app

1. Impostazioni → OCR locale → Verifica componenti e risorse. SLANet_plus indica assenza, verifica riuscita o file incompatibile. Scarica o Ripara usa la rete solo per il modello. Rimuovi elimina esclusivamente `<root>/ocr-fast-v1/sla.onnx`, compresa una copia manuale di fase 5. Per l'uso scegliere Latin con pdftoppm. Fast, Latin e la preferenza rimangono indipendenti da Plus. I separatori funzionano anche senza Plus.
2. Documenti → Bacini p. 1 → Seleziona tabella → includere i bordi → SLANet_plus (Latin). Verificare due intestazioni, celle, frecce e Anteprima delle unioni. Correggere e accettare. La visualizzazione usa rowspan e colspan per sequenze semplici. Unioni ambigue o a cavallo tra intestazione e corpo possono mantenere frecce. Gli input rimangono separati per rendere modificabile ogni posizione.
3. Modifica pagina riapre come matrice le selezioni OCR con testo convertibile senza perdite. Si possono cambiare profondità delle intestazioni, valori e direzioni delle unioni. Salva pagina usa il normale controllo sul testo originale. Correggi sul singolo passaggio resta testuale. Nessuna migrazione. Ricerca e citazioni continuano a usare l'intera regione.
4. Porti p. 2 con selezione [0,06 0,17 0,94 0,46]. Se compare una prima riga vuota si può eliminarla esplicitamente, anche dopo aver salvato. Il comando richiede almeno tre righe e nessuna unione verticale con la seconda. Non c'è un editor arbitrario di righe e colonne.

## Decisioni e fonti

- [Modello PaddlePaddle](https://huggingface.co/PaddlePaddle/SLANet_plus_onnx) Apache-2.0, [revisione fissa](https://huggingface.co/PaddlePaddle/SLANet_plus_onnx/tree/7dbe640e127602bf506815e822c09758de73c482). Controllati risposta HTTP, destinazione CDN Xet, dimensione 7.782.138 byte e SHA-256 `7790c0c13ce064782c9d22ebeb16b4da8216f83d3ba576da962c106ef58386da`. Un solo redirect ammesso al percorso previsto con query firmata variabile. Un cambio di CDN può bloccare nuovi download. Scrittura temporanea e sostituzione dopo verifica. Nessun peso distribuito. RTen 0.28.0 e tract 0.23.10 invariati. Licenze transitive da ricontrollare prima della distribuzione.
- [Cache Hugging Face](https://huggingface.co/docs/huggingface_hub/guides/download) e [artefatti OCI per digest con ORAS](https://oras.land/docs/commands/oras_pull/) sono alternative per inventari condivisi. Per un file già pubblicato si riusa il downloader Rust locale. Si evitano un altro client, un registro da mantenere e la gestione di una cache esterna all'archivio. Nessuna prova prestazionale di queste alternative.
- [W3C per tabelle irregolari](https://www.w3.org/WAI/tutorials/tables/irregular/) e [Table Transformer](https://github.com/microsoft/table-transformer) come riferimento per struttura e ruolo delle celle. Plus non classifica le intestazioni. Con almeno tre righe, una fusione orizzontale nella prima e una verticale nella seconda suggeriscono due righe, altrimenti una. L'utente può scegliere anche zero. Indicazione esplorativa, senza nuova inferenza. Sulle selezioni ideali note la proposta coincide con 9/9 Unioni e 2/2 Bacini. Il dato pubblicato da Paddle di 41,80 ms CPU ottimizzata, citato in fase 5, riguarda condizioni diverse dalle misure sotto.

## Verifiche e limiti

Chrome, server ordinario con HOME e root isolati, aggiornamenti spenti. Due cicli sulle impostazioni con Fast browser selezionato. Installazione reale, danno a lunghezza invariata, verifica, riparazione fallita senza rete, riparazione online, controllo a freddo senza rete e rimozione. Confronto byte per byte col modello noto, SHA-256 invariati per tre file Fast, due Latin e preferenza. Server con uscite bloccate salvo loopback fuori dai download, pagina limitata all'origine locale. Con modello mancante o troncato la richiesta Plus fallisce e si può scegliere la griglia a separatori. Nessun documento inviato.

Stesso protocollo della fase 5 con verifica_griglia.py, 33 letture Plus. Una prova esplorativa aggiungendo un bordo bianco del 5% ai due errori introduce righe extra e a p. 10 unisce Capri e Procida. Ora se due righe Latin finiscono nella stessa cella si conserva la bozza testuale e si rinuncia alla griglia. Rischio di rinuncia su vere celle multilinea. Nessuna modifica automatica dei margini.

| Serie | Margine px | Complete | Numeri nella posizione esatta | Solo testo |
|---|---:|---:|---:|---:|
| Unioni | 0 | 9/9 | 35/35 | 0 |
| Unioni | +40 | 8/9 | 33/35 | 1 |
| Unioni | −16 | 8/9 | 29/35 | 1 |
| Bacini | 0, +40, −16 ciascuno | 1/2 | 8/8 | 0 |

Verificato anche in Chrome con selezioni disegnate. A p. 7 +40 Pinza rimane accanto a 163 nel testo. A p. 10 −16 Elba rimane accanto a 173 e 528. La rinuncia costa cinque numeri prima nella posizione attesa a p. 10. Evita la falsa associazione con Isola. In Bacini p. 2 Latin produce ancora lodio. Corretto a mano in Iodio, accettato, rimosso Plus offline, ricaricata l'app e aperta la citazione a p. 2 da ricerca. Rielabora bloccato. Bacini p. 1 verificata anteprima delle fusioni, aggiunto 97083 nel vuoto per prova, riaperto e modificato in 97084 con Modifica pagina, verificati ricarica, unione e citazione.

Nuovo sintetico [Porti](../../crates/engramma-docs/tests/ocr/porti.py), due tabelle diverse con e senza bordi, ciascuna ripetuta due volte. Generare con Python, Pillow e Times New Roman di macOS tramite `python3 -B crates/engramma-docs/tests/ocr/porti.py target/Porti.pdf`. Nessun Python nell'app. Chrome a scala dispositivo 2, CropBox traslato, Rotate 0/90/180/270, due zoom. Quattro letture, due griglie esatte direttamente, altre due con tutti i testi e una riga vuota aggiunta in testa. Dopo la prima prova si è introdotto il comando manuale per eliminarla. Ripetizione con verifica di 431 e 59, conferma delle quattro pagine con marcatore e ricerca fino alla regione p. 4. Campione ormai visto, il tipo di tabella varia con l'orientamento. Hash dei blob verificati.

## Misure locali

MacBook Air M4, macOS arm64, 10 CPU logiche, 24 GiB. Stesso protocollo della fase 5 su Unioni p. 1. Secondo giro separato da build e test, una coppia per configurazione. Prima apertura del server e secondo tentativo dopo scarto, cache disco libera e nuovo worker per ogni lettura. Tempo a parete dal clic alla bozza. CPU cumulata stimata per i processi campionati. RSS sommata di Chrome, server e figli a intervalli di 25 ms più raccolta, picchi brevi potenzialmente persi e memoria condivisa contata più volte. Picco complessivo dall'import alla conferma.

| Profilo Latin | Freddo / caldo ms | CPU s | Lettore con import MiB | Picco complessivo MiB | Conferma ms | CPU host media |
|---|---:|---:|---:|---:|---:|---:|
| Separatori |449 / 465|0,315 / 0,311|855|983|56|4%|
| Plus |497 / 513|0,392 / 0,376|856|1014|54|6%|
| Plus con Chrome rallentato ×4 |589 / 526|0,844 / 0,753|844|1012|82|6%|
| Plus e tokenizer disponibile |600 / 564|0,407 / 0,382|1239|1375|56|6%|
| Plus e Granite 97M r2 configurato |503 / 498|0,569 / 0,384|2152|2180|54|5%|

Pressione kernel osservata 1, swap già occupato 6486 MiB. Server solo fino a 62 MiB nel profilo Plus, 424 con tokenizer, 1372 con Granite. Finestra aggiuntiva di otto secondi dopo conferma negli ultimi due profili, picchi aggregati 1251 e 1840 MiB, SQLite 0 e 2 vettori. Lavoro asincrono, tempi non additivi. Primo giro sovrapposto in parte ai test escluso dalla tabella.

Worker isolato senza rete, medesimo PGM +40, un thread, due processi per profilo, time -l. Latin testo 280/270 ms, CPU 270/250 ms, RSS 116,3 MiB. Con separatori 270/270 ms, CPU 270/270 ms, RSS 116,5 MiB, struttura 0,622/0,623 ms. Con Plus 350/350 ms, CPU 330/340 ms, RSS 137,2 MiB, struttura con caricamento e verifica 71,2/71,8 ms. Nessuna somma ai picchi dell'app.

Disco, binario ottimizzato 85,3 MiB, Plus 7,42 MiB aggiuntivi, Latin 12,1, Fast browser 10,2, tokenizer 24 e ONNX Granite 372 MiB. Stop esterno sperimentale sul figlio a 96 MiB (osservati 98), completamento a 160 (137). CDP rallenta il browser soltanto. Nessuna macchina fisica piccola disponibile, minimi di app e OCR aperti.

Build app Node 24 prima di Cargo release offline, lint, 564 test app, 61 Rust mirati (28 OCR/OpenAPI, 6 serve, 10 app_ui, 17 docs_cli/docs_reader/docs_search_mcp), fmt e Clippy CLI con test. Nessuna suite Rust completa o prova Linux. Verificare anche celle multilinea autentiche, altri browser e macchine piccole prima di generalizzare.
