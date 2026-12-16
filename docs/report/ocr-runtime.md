# OCR su CPU e opzioni remote · 16 dicembre 2026

Obiettivo della prova è trovare testo, numeri e tabelle nel punto corretto della pagina, preservando i dati locali. Prima della prova abbiamo riesaminato il [confronto precedente](ocr-engines.md). Le misure di allora restano valide per quelle configurazioni.

## Ricerca aggiornata, nessun invio

- Per un profilo avanzato, [PaddleOCR-VL-1.8](https://huggingface.co/PaddlePaddle/PaddleOCR-VL-1.8/tree/main), Apache-2.0, uscito il 3 dicembre secondo il [progetto](https://github.com/PaddlePaddle/PaddleOCR/blob/main/docs/index.en.md). Gli [autori](https://huggingface.co/blog/PaddlePaddle/paddleocr-vl-18-higher-accuracy-faster-inference-b) riportano 97,44 su OmniDocBench v1.6, TEDS tabelle 96,56 e 4,34 pagine/s su A100. Utile candidato per tabelle complesse e ordine di lettura. Restano da verificare su CPU memoria, correttezza degli importi, celle inventate e ancore. Per l'esperimento locale abbiamo privilegiato grafi CPU già disponibili e verificabili senza eseguire codice dei modelli.
- [Mistral OCR 4.1](https://docs.mistral.ai/resources/release-notes/2026-08-31-ocr-4-1-general-availability), GA dal 31 agosto. [Prezzi standard](https://docs.mistral.ai/inference/pricing?currency=usd) 4 USD/1000 pagine contro 2 per OCR 3, verificare maggiorazione regionale. [REST /v1/ocr](https://docs.mistral.ai/studio/document-processing) con Base64, versione esplicita, Markdown, tabelle HTML, confidenza e riquadri di paragrafo. Poca configurazione, da verificare granularità delle celle. Il [93,07 pubblicato](https://mistral.ai/news/ocr-4/) riguarda OCR 4, non certifica 4.1 sui numeri italiani. Richiesta senza stato, verificare ZDR attiva per organizzazione e regione prima dell'uso. Files API esclusa dalla ZDR, [addestramento e conservazione](https://docs.mistral.ai/studio/governance) sono opzioni distinte. Durata dei log senza ZDR da confermare.
- [Google Document AI](https://docs.cloud.google.com/document-ai/docs/processors-list). [Listino](https://cloud.google.com/products/document-ai/pricing) in USD/1000 pagine, Enterprise OCR 1,50 nella prima fascia a pagamento dopo le prime 1000 gratuite, Layout Parser 10, Form Parser 30 per moduli e tabelle. [Poligoni e ancore](https://docs.cloud.google.com/document-ai/docs/reference/rest/v1/Document) fino ai token, [qualità dell'immagine](https://docs.cloud.google.com/document-ai/docs/enterprise-document-ocr) distinta dall'accuratezza del testo. Nessuna stima comparabile degli errori di trascrizione. Integrazione più articolata con progetto, IAM, regione, processore e versione. [Online](https://docs.cloud.google.com/document-ai/docs/security) in memoria senza persistenza su disco del documento, niente addestramento sui dati dei clienti. Per batch TTL di sicurezza di un giorno, storage cliente a parte.

Questi benchmark esterni non consentono una graduatoria con Engramma. Nessuna API provata o attivata. Un'eventuale verifica richiederà permesso esplicito, un nuovo insieme sintetico e lo stesso controllo su cifre, testo mancante o aggiunto, riquadri e costo effettivo per pagina utile.

## Ipotesi di architettura

Avviare l'app anche senza pacchetti OCR. Separare i requisiti dell'app (avvio, import nativo, visore, correzioni, ricerca e indicizzazione) da ciascuna funzione opzionale. Un adattatore dichiarerebbe lingua, versione, coordinate, tabelle, limiti e destinazione. Riceverebbe pagine selezionate e restituirebbe testo, poligoni nello spazio originale, confidenze con provenienza, celle e stato incompleto. Conservare separatamente il risultato proposto, rispettare la precedenza delle correzioni e controllare versione della pagina e hash prima di un'eventuale applicazione. Nessuna sostituzione automatica del testo nativo.

Per CPU leggera provare Fast e Tiny, per il profilo avanzato Latin, Medium e layout dedicato. Rilevare architettura, core, limite del processo o container, pressione e RAM disponibile, swap e disco. Calibrare con pagine sintetiche offline in processo sacrificabile, misurando anche app aperta e picchi concorrenti su più macchine. Mostrare stima, incertezza e alternative, consentire scelta manuale e rinvio. Ridurre concorrenza o interrompere solo il lavoro OCR su pressione. Nessun minimo deducibile da questo Mac. Nessuna raccomandazione automatica operativa.

Tenere i worker locali senza rete. Riservare il trasporto remoto a un adattatore separato, disabilitato di default. Anche con credenziali configurate, chiedere conferma esplicita per fornitore, versione, regione, pagine visibili in anteprima, prezzo e conservazione. Inviare solo raster autorizzati senza metadati superflui. In assenza di consenso, costo noto o condizioni verificate, lasciare il lavoro in sospeso. Mai invio automatico dopo errore, riavvio o carenza di memoria.

## Protocollo locale

Stesso M4 24 GiB e strumenti del [protocollo precedente](ocr-engines.md). Un worker alla volta, un thread richiesto per runtime, OpenCV, BLAS e Rayon. Nessuna build concorrente del laboratorio durante l'inferenza. Altri processi del sistema attivi, cache OS e frequenza non controllate. Sandbox macOS senza rete dal raster alla ricerca. Versioni e pesi invariati, CLI debug, tract-onnx 0.23.10 release.

182 pagine note per sviluppo e regressione. Collaudo fissato prima della prova e separato, 12 nuove pagine sintetiche con contenuti distinti, Verdana pulito e Trebuchet MS degradato, due negativi grafici, due tabelle da 12 celle. Font e degradazione variano insieme. Stesse metriche, soglie e limiti del protocollo precedente. Per le due nuove tabelle query sulla prima cella di ciascuna riga, IoU sull'inchiostro delle altre otto righe positive. Le decisioni simulate ignorano gli attesi. Nessuna taratura sul collaudo, ora esaminato.

Confronto controllato dei runtime. Un'immagine BGR per volta, lato massimo 960 arrotondato a multipli di 32 per detection, mappa DB con soglie 0,3 e 0,5, dilatazione e unclip 1,6. Ritaglio prospettico sull'immagine originale già orientata, altezza 48, larghezza proporzionale arrotondata per eccesso e padding a destra fino ad almeno 320. Un solo ritaglio per chiamata. Questo cambia il batching e il ridimensionamento globale rispetto a RapidOCR completo. Rust normalizza, esegue entrambi i grafi e decodifica CTC greedy da metadati con blank iniziale, spazio finale e collasso delle ripetizioni. 504 classi Latin, 6906 Tiny. Filtro 0,5 sulla media dei simboli emessi. Piano specializzato alla forma osservata, cache limitata a ultimo detector, larghezza 320 e ultima larghezza extra. Guardia sperimentale 4096 sul lato lungo del ritaglio, errore esplicito oltre limite. Python, OpenCV e RapidOCR condivisi per geometria e ritagli, diretto.py per rotazione inversa e tabelle. Pipeline ibrida, nessuna dipendenza aggiunta al prodotto.

## Distribuzione e riproduzione

[tract](https://github.com/sonos/tract/blob/main/LICENSE) MIT o Apache-2.0 a scelta. Libreria release arm64 privata del test 17,2 MiB, collegamenti dinamici a libSystem e libiconv di sistema. Pesi aggiuntivi Tiny 6 MiB, Latin 12,1, Fast 6,5 e Best 23,1. Ambiente Python comune 263 MiB sul disco locale, incluso ORT, anche se tract non usa sessioni ORT. Vedi [licenze dei modelli, runtime e dipendenze](ocr-engines.md). Non stimare da questi valori la dimensione di un installer. Prima di distribuire servono verifica degli avvisi transitivi, build, firma e misure per piattaforma. ABI locale privata tra Python e Rust con buffer contigui, da evitare come interfaccia pubblica. Nessun peso incluso in Git.

Con i prerequisiti del laboratorio già installati, sul Mac, sostituire i segnaposto con directory reali. Lo script controlla gli hash prima della prova e ripristina la build ordinaria dopo l'anteprima.

```sh
OCR_RUNTIME=1 fnm exec --using=24 scripts/ocr-engines.sh target/lab.documents target/lab.series
python3 -B crates/engramma-docs/tests/ocr/verifica_runtime.py target/lab.results
(cd target/motori && .venv/bin/python -B ../../crates/engramma-docs/tests/ocr/ripeti.py ../lab.batch)
```

Per confronto separato senza OCR, una singola esecuzione CLI debug con HOME isolata, rete negata e /usr/bin/time -l ha dato RSS massima 34 MiB per init, 42 per docs add --no-embed misto.pdf e 35 per search Larice --mode text. Sono picchi di singoli comandi, esclusi UI, server ed embedding. Non definiscono i requisiti dell'app.

## Misure locali di risorse

Freddo dal lancio di Python alla prima fattura, caldo stessa fattura subito dopo, mediana sulle 194 pagine, CPU e RSS massima del worker su 195 letture. Ultime tre colonne per percorso CLI separato a freddo da init alla citazione Quaderno p. 1, con campionamento RSS simultanea di processo e figli ogni 10 ms. Esclusi monitor, server e browser. Possibili doppi conteggi di memoria condivisa e picchi persi.

| Motore | Freddo ms | Caldo ms | Mediana ms | CPU s | OCR MiB | Percorso s | CPU s | Picco MiB |
|---|---:|---:|---:|---:|---:|---:|---:|---:|
| Fast | 350 | 118 | 43,6 | 19,29 | 166 | 0,81 | 0,58 | 142 |
| Best | 531 | 272 | 51,5 | 26,11 | 186 | 0,88 | 0,66 | 193 |
| Tiny ORT | 984 | 136 | 91,8 | 18,79 | 318 | 1,47 | 0,86 | 263 |
| Tiny tract | 1345 | 177 | 99,9 | 20,61 | 243 | 5,19 | 0,99 | 254 |
| Latin ORT | 1050 | 291 | 129,5 | 27,87 | 382 | 1,52 | 1,04 | 311 |
| Latin tract | 1174 | 292 | 102,3 | 22,80 | 272 | 1,61 | 1,11 | 275 |

Tutti completano il secondo giro con stop sperimentale oltre 512 MiB. Tiny tract in quel giro impiega 1,46 s a fronte di 5,19 nel primo, segnale di variabilità. Carico medio a un minuto all'avvio dei lotti da 12,49 a 5,23. Il vantaggio di memoria di tract nel lotto si riduce sulla singola fattura. Nessuna deduzione sul minimo di RAM né sulla causa delle differenze senza profilazione.

## Qualità misurata

Per entrambi i modelli, su tutte le 194 pagine tract e ORT coincidono su testo grezzo, azione simulata, passaggi con coordinate arrotondate e insieme delle query con citazione. Non implica identità dei tensori o delle confidenze. Verificati 30 riepiloghi e integrità di blob e passaggi originali. Le citazioni sono misurate anche su letture che la simulazione scarterebbe.

| Tutte | Esatte /148 | CER % | Silenziose | Numeri /107 | Num. silenziosi | Rumore /46 | FP | FN | Revisioni | Celle /169 | Tabelle /15 | IoU % | Citazioni /204 |
|---|---:|---:|---:|---:|---:|---:|---:|---:|---:|---:|---:|---:|---:|
| Fast | 114 | 18,2 | 8 | 81 | 7 | 40 | 7 | 24 | 34 | 143 | 11 | 78,9 | 169 |
| Best | 112 | 17,7 | 10 | 82 | 6 | 40 | 5 | 24 | 32 | 143 | 11 | 78,9 | 166 |
| Tiny | 108 | 14,4 | 20 | 87 | 8 | 2 | 0 | 18 | 4 | 142 | 11 | 40,0 | 172 |
| Latin | 122 | 13,0 | 8 | 89 | 7 | 8 | 0 | 14 | 7 | 120 | 9 | 42,4 | 181 |

| Solo collaudo | Esatte /10 | Numeri /10 | Num. silenziosi | FN | Celle /24 | IoU % | Citazioni /16 |
|---|---:|---:|---:|---:|---:|---:|---:|
| Fast | 9 | 9 | 0 | 1 | 24 | 63,9 | 15 |
| Best | 6 | 7 | 2 | 1 | 23 | 63,9 | 13 |
| Tiny | 10 | 10 | 0 | 0 | 24 | 36,7 | 16 |
| Latin | 9 | 9 | 1 | 0 | 21 | 39,5 | 16 |

Sul collaudo zero FP accettati e zero revisioni per tutti. L'ellisse diventa O con Tiny, scartata. Latin ottiene tutte le citazioni ma a p. 11 stacca Gesso dalla tabella e perde il 9, mantenendo la lettura. Analisi successiva sullo stesso caso, esclusa dalla validazione: dopo DB v5 trova 11 regioni, Tiny 12. Il ritaglio di Tiny (701,938)–(746,998) passato al riconoscitore Latin produce 9 con 0,99992. Occorre provare la combinazione su nuovi layout. Non basta confrontare riconoscitori sulle sole regioni già rilevate.

Sulle 182 pagine note, verificate identiche byte per byte ai PNG precedenti, Fast e Best mantengono 154 e 153 citazioni. Tiny resta a 156 con due recuperi e due perdite. Latin scende da 167 a 165 per Riso 3 28,90 e Orzo 6 14,25 su Nuovi pp. 10 e 20. Celle Latin da 109 a 99 su 145, numeri silenziosi da 8 a 6 su 97. La regressione è comune ai runtime. Isolare ridimensionamento e batch prima di scegliere. Nessuna prova con scatti reali o su hardware a RAM ridotta.

## Ripetizioni a carico controllato

La prima serie alternata ha raggiunto il 91,4% di CPU di sistema. Seconda serie con criterio fissato prima del riavvio, ripetere le prove oltre il 50% di utilizzo CPU medio complessivo misurato da psutil durante l'intera esecuzione. Tre tentativi esclusi su 21. È una condizione di misura, non un requisito. Tre ordini (diretto, inverso, rotazione di tre), processi nuovi, stessa fattura tre volte per processo, bozze identiche verificate. CPU di sistema osservata 26,9–47,8% nei 18 giri accettati. Nessuna affinità ai core o isolamento termico. Mediane di tre processi, a freddo include gli import Python. A caldo è visibile il costo variabile dei piani per larghezze extra. Picchi del solo worker sulla fattura.

| Motore | Freddo ms | Seconda ms | Terza ms | CPU totale s | RSS MiB |
|---|---:|---:|---:|---:|---:|
| Fast | 311 | 108 | 106 | 0,440 | 119 |
| Best | 392 | 186 | 187 | 0,689 | 159 |
| Tiny ORT | 944 | 138 | 137 | 0,772 | 303 |
| Tiny tract | 986 | 183 | 151 | 0,913 | 228 |
| Latin ORT | 1039 | 309 | 303 | 1,278 | 376 |
| Latin tract | 1093 | 305 | 244 | 1,288 | 260 |
