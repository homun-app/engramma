# Confronto OCR locale · 16 dicembre 2026

## Ricerca e dati pubblicati

Obiettivo di Engramma è ritrovare un dato fedele e citarne la posizione anche su CPU con poca memoria. Un carattere di un codice può cambiare il risultato della ricerca.

- [PaddleOCR, confronto ufficiale v6](https://github.com/PaddlePaddle/PaddleOCR/blob/main/docs/version3.x/algorithm/PP-OCRv6/PP-OCRv6.en.md). Gli autori riportano su M4 con PaddlePaddle 0,96 s Tiny, 3,07 s Small e 5,82 s v5 Mobile. Corpus, runtime e ridimensionamento differiscono dalla prova sotto. [v5 Latin](https://github.com/PaddlePaddle/PaddleOCR/blob/main/docs/version3.x/algorithm/PP-OCRv5/PP-OCRv5_multi_languages.en.md) include italiano. [RapidOCR](https://rapidai.github.io/RapidOCRDocs/main/en/model_list/) offre conversioni ONNX anche per Tiny, Small e Medium.
- [Tesseract](https://tesseract-ocr.github.io/tessdoc/Data-Files.html) distingue rete intera compatta Fast, rete intera standard e Best in virgola mobile. I file Homebrew ita ed eng usati in precedenza coincidono per SHA-256 con Fast. Confronto LSTM puro, nessuna modalità legacy.
- [TuzkaOCR](https://github.com/moravianlibrary/TuzkaOCR) 1.14.0 merita attenzione per layout e coordinate ALTO su CPU. Gli autori indicano circa 13 MB per dominio. Codice Apache-2.0, pesi CC BY-NC-SA 4.0, da chiarire prima di ipotizzare una distribuzione commerciale. [tinyocr](https://github.com/MMWilliams/tinyocr) esplora compressione ONNX con priorità all’inglese. [ocrs](https://github.com/robertknight/ocrs) offre una via Rust con runtime RTen da validare sull’italiano.
- [GLM-OCR](https://huggingface.co/zai-org/GLM-OCR) (0,9B, MIT) e [LightOnOCR-3-4B](https://huggingface.co/lightonai/LightOnOCR-3-4B) (Apache-2.0) sono opzioni generative per layout complessi. Anche con 4 bit per parametro il solo ordine di grandezza dei pesi sarebbe 450 MB e 2 GB prima di cache e attivazioni. Queste alternative non sono state eseguite. Restano da verificare fedeltà dei numeri, ancoraggio e CPU.

## Protocollo Engramma

MacBook Air M4, 24 GiB, macOS 27.2.1 arm64, processi CPU, un thread richiesto per OCR, nessun acceleratore. Carico variabile, anche build, test e altre esecuzioni concorrenti. Una passata per configurazione. Tempi indicativi, senza controllo termico o svuotamento cache. HOME e root temporanei, rete negata da sandbox-exec per generazione, inferenza, import e ricerca. Solo la preparazione scarica dipendenze e modelli. Anteprima separata in loopback.

Ogni variante riceve gli stessi PNG. 136 pagine correlate delle serie già note, 26 pagine precedenti con fatture, ricevute, livelli parziali, negativi e testo scarso. Per ruotate e capovolta si riusa il raster già corretto dall’OSD e si invertono le coordinate. Questo isola la lettura, esclude il costo e gli errori di orientamento. Nuovo PDF separato, Arial e Georgia, 5 contenuti per font, base e riduzione al 22% con sfocatura, inclusi accenti, numeri e controlli grafici. Mai usato per taratura. Sono 20 varianti, 16 positive, con contenuti ripetuti. Nessuna fotografia reale.

Tesseract 5.5.4 via tesserocr 2.13.0 e Leptonica 1.87.0, ita+eng PSM 6. RapidOCR 3.10.1 e ONNX Runtime 1.32.0 CPU, classificazione disattivata, soglia interna predefinita. Il profilo 960 limita il lato lungo della detection, quello predefinito Tiny conserva il ridimensionamento di RapidOCR. I riquadri PP che si sovrappongono verticalmente alla prima parola della riga vengono ordinati per ascissa. Strutturazione comune di diretto.py. Nessun recupero o correzione automatica.

- Esatto e CER su testo grezzo con spazi normalizzati, maiuscole significative. CER medio per pagina positiva. Numeri esatti se coincide tutta la sequenza di gruppi di cifre, con virgole e barre, anche nei codici. Non misura il significato contabile né distingue i segni.
- Simulazione invariata di astensione.py su parole Tesseract o regioni PP. Basta un elemento alfanumerico con punteggio ≥70 e altezza ≤10% per mantenere la pagina. Confidenze e granularità diverse, risultati esplorativi. Silenzioso se il testo mantenuto differisce dall’atteso, FP se si mantiene un negativo, FN se ci si astiene su un positivo. La revisione conta le pagine rinviate, senza stimare minuti umani. Rumore indica qualunque testo sui negativi.
- Tabelle esatte e celle al loro posto in 9 fatture e 4 ricevute, intestazioni incluse, celle mancanti errate. IoU media del miglior rettangolo di passaggio con l’inchiostro sotto 128 su sei nuove righe pulite, zero se manca. I riquadri PP includono margine. Non è una misura per parola sulle pagine oblique.
- Indicizzazione di tutte le copie sperimentali, comprese revisioni e astensioni, con seed Rust di test. Ricerca testuale top 300, termine atteso nel corpo senza distinzione di maiuscole e citazione con documento e pagina corretti. 4 termini per fattura, 6 per ricevuta, altrimenti righe di almeno due caratteri. Possibile contributo del livello nativo. Verifica byte dei blob e passaggi originali dopo la prova. Non rielaborare le copie.

## Risultati locali

### Tutti · 138 positive, 44 negative, 97 con numeri, 188 ricerche

| Modello | Esatte | CER% | Silenziose | Numeri | Num.silenziosi | Rumore | FP | FN | Revisioni | Citazioni |
|---|---|---|---|---|---|---|---|---|---|---|
| Fast | 105 | 18.8 | 8 | 72 | 7 | 38 | 7 | 23 | 34 | 154 |
| Standard | 106 | 18.3 | 7 | 75 | 4 | 38 | 10 | 23 | 27 | 153 |
| Best | 106 | 18.1 | 7 | 75 | 4 | 38 | 5 | 23 | 32 | 153 |
| Tiny 960 | 94 | 16.2 | 24 | 75 | 10 | 2 | 0 | 19 | 3 | 156 |
| Small 960 | 87 | 27.5 | 15 | 64 | 11 | 2 | 0 | 36 | 2 | 139 |
| Medium 960 | 114 | 9.8 | 10 | 79 | 10 | 4 | 0 | 12 | 4 | 166 |
| Tiny base | 93 | 17.0 | 23 | 73 | 11 | 3 | 0 | 18 | 6 | 151 |
| v5 Latin 960 | 113 | 13.8 | 8 | 79 | 8 | 3 | 0 | 15 | 3 | 167 |

### Serie · 102 positive, 34 negative, 68 con numeri, 102 ricerche

| Modello | Esatte | CER% | Silenziose | Numeri | Num.silenziosi | Rumore | FP | FN | Revisioni | Citazioni |
|---|---|---|---|---|---|---|---|---|---|---|
| Fast | 84 | 16.8 | 1 | 54 | 1 | 33 | 7 | 16 | 27 | 84 |
| Standard | 85 | 16.1 | 0 | 55 | 0 | 33 | 9 | 16 | 23 | 85 |
| Best | 85 | 16.1 | 0 | 55 | 0 | 33 | 5 | 16 | 27 | 85 |
| Tiny 960 | 76 | 19.6 | 7 | 54 | 2 | 0 | 0 | 18 | 1 | 78 |
| Small 960 | 66 | 32.4 | 4 | 49 | 0 | 0 | 0 | 32 | 0 | 66 |
| Medium 960 | 89 | 11.5 | 1 | 59 | 1 | 4 | 0 | 11 | 2 | 89 |
| Tiny base | 78 | 18.8 | 5 | 53 | 3 | 0 | 0 | 17 | 2 | 78 |
| v5 Latin 960 | 84 | 16.7 | 2 | 56 | 2 | 1 | 0 | 14 | 2 | 84 |

### Documenti · 20 positive, 6 negative, 17 con numeri, 66 ricerche

| Modello | Esatte | CER% | Silenziose | Numeri | Num.silenziosi | Rumore | FP | FN | Revisioni | Citazioni |
|---|---|---|---|---|---|---|---|---|---|---|
| Fast | 13 | 13.3 | 5 | 12 | 4 | 3 | 0 | 2 | 4 | 60 |
| Standard | 13 | 13.3 | 5 | 14 | 2 | 3 | 1 | 2 | 3 | 58 |
| Best | 13 | 13.2 | 5 | 14 | 2 | 3 | 0 | 2 | 4 | 58 |
| Tiny 960 | 7 | 8.9 | 12 | 12 | 5 | 0 | 0 | 1 | 2 | 65 |
| Small 960 | 7 | 14.7 | 11 | 5 | 11 | 0 | 0 | 2 | 1 | 55 |
| Medium 960 | 10 | 8.7 | 9 | 8 | 9 | 0 | 0 | 1 | 1 | 58 |
| Tiny base | 7 | 11.2 | 11 | 12 | 4 | 1 | 0 | 1 | 3 | 63 |
| v5 Latin 960 | 14 | 9.8 | 5 | 12 | 5 | 1 | 0 | 1 | 1 | 64 |

### Nuovi · 16 positive, 4 negative, 12 con numeri, 20 ricerche

| Modello | Esatte | CER% | Silenziose | Numeri | Num.silenziosi | Rumore | FP | FN | Revisioni | Citazioni |
|---|---|---|---|---|---|---|---|---|---|---|
| Fast | 8 | 38.5 | 2 | 6 | 2 | 2 | 0 | 5 | 3 | 10 |
| Standard | 8 | 38.8 | 2 | 6 | 2 | 2 | 0 | 5 | 1 | 10 |
| Best | 8 | 36.9 | 2 | 6 | 2 | 2 | 0 | 5 | 1 | 10 |
| Tiny 960 | 11 | 3.5 | 5 | 9 | 3 | 2 | 0 | 0 | 0 | 13 |
| Small 960 | 14 | 12.5 | 0 | 10 | 0 | 2 | 0 | 2 | 1 | 18 |
| Medium 960 | 15 | 0.8 | 0 | 12 | 0 | 0 | 0 | 0 | 1 | 19 |
| Tiny base | 8 | 12.5 | 7 | 8 | 4 | 2 | 0 | 0 | 1 | 10 |
| v5 Latin 960 | 15 | 0.2 | 1 | 11 | 1 | 1 | 0 | 0 | 0 | 19 |

### Struttura e risorse

| Modello | Celle/145 | Tabelle/13 | IoU% | Pesi-MiB | Freddo-ms | Caldo-ms | Mediana-ms | CPU-s | RSS-MiB |
|---|---|---|---|---|---|---|---|---|---|
| Fast | 119 | 9 | 99.0 | 6.5 | 275 | 107.2 | 47.3 | 19.85 | 142 |
| Standard | 120 | 10 | 99.0 | 37.6 | 667 | 248.8 | 68.4 | 27.87 | 210 |
| Best | 120 | 10 | 99.0 | 23.1 | 494 | 250.2 | 72.1 | 33.38 | 184 |
| Tiny 960 | 118 | 9 | 45.1 | 6 | 868 | 329.9 | 120.8 | 25.55 | 320 |
| Small 960 | 126 | 11 | 46.0 | 29.7 | 1986 | 754.0 | 188.4 | 43.8 | 510 |
| Medium 960 | 126 | 11 | 43.7 | 132.3 | 4459 | 3944.7 | 832.6 | 218.67 | 874 |
| Tiny base | 118 | 9 | 36.8 | 6 | 1175 | 492.0 | 424.2 | 80.44 | 879 |
| v5 Latin 960 | 109 | 9 | 47.8 | 12.1 | 1387 | 878.5 | 305.1 | 58.46 | 420 |

Freddo dal lancio di Python fino alla prima fattura, caldo sulla stessa pagina subito dopo, mediana sulle 182 letture successive all’avvio. CPU cumulata del worker, inclusa la prima fattura extra, massimo RSS del worker da getrusage sul lotto. Il diverso carico incide soprattutto su Medium e v5. Non usare differenze piccole come graduatoria.

### Dall’originale alla citazione

Seconda prova separata su scansione.pdf, con init, import senza embedding, raster Poppler, singola lettura, seed della copia e ricerca di Quaderno a p. 1. RSS simultanea di processo e discendenti campionata ogni 10 ms con psutil, esclusi monitor, server e browser. Può contare due volte pagine condivise e perdere picchi brevi. Il worker esce dalla funzione OCR prima del seed. Le colonne tempo e CPU si riferiscono al giro senza vincolo, sotto carico. Ultima colonna da una ripetizione con interruzione del gruppo di prova oltre 512 MiB. Soglia esplorativa, superabile fra campioni, nessun vincolo concordato. Una pagina non garantisce il completamento di un lotto né simula la pressione su una macchina piccola.

| Modello | Secondi | CPU s | Picco MiB | Giro con limite |
|---|---:|---:|---:|---|
| Fast | 1,96 | 1,32 | 144 | citazione |
| Standard | 2,64 | 1,56 | 222 | citazione |
| Best | 2,04 | 1,55 | 195 | citazione |
| Tiny 960 | 7,69 | 2,42 | 293 | citazione |
| Small 960 | 7,30 | 3,55 | 381 | citazione |
| Medium 960 | 21,23 | 9,05 | 572 | stop 525 MiB |
| Tiny base | 2,97 | 2,31 | 659 | stop 523 MiB |
| v5 Latin 960 | 2,79 | 2,20 | 370 | citazione |

### Riuso di tract-onnx 0.23.10

Prima prova a forme fisse fallita in ConvHir su tutti i grafi v6 per conflitto con DynamicDimension. Ignorando value_info e forme di uscita, tract ricalcola le dimensioni. Stesso input float32 da una fattura ridimensionata a 640 × 960 e da una riga a 48 × 320, batch 1. Massimo scarto assoluto con ORT sui tensori di uscita per Tiny, Small, Medium rispettivamente 2,80e-4, 6,56e-5, 1,06e-4 per detection e 1,34e-5, 1,83e-6, 2,51e-7 per recognition. Verifica puntuale in debug. Restano ridimensionamento e normalizzazione di produzione, poligoni, ritagli, dizionari, decoding CTC, forme variabili, confronto end-to-end e profilo release. Nessuna inferenza tract nei risultati della tabella.

### Distribuzione e riproduzione

Tesseract e dati linguistici Apache-2.0, Leptonica BSD, wrapper tesserocr e librerie native circa 8,6 MiB qui. [Modelli e codice RapidOCR](https://github.com/RapidAI/RapidOCR/blob/main/python/MODEL_LICENSES.md) Apache-2.0 con attribuzioni separate. ONNX Runtime MIT. RapidOCR 32 MiB, ORT 80 MiB, OpenCV 66 MiB nelle directory locali, oltre a NumPy, Shapely, Pyclipper, Pillow, Python e altre dipendenze. Sono misure di installazione parziali, non dimensioni di installer. Il laboratorio richiede anche ImageMagick, Poppler e font macOS. Prima di distribuire verificare licenze transitive, avvisi e binari per piattaforma. Ipotesi da valutare, pacchetti opzionali verificati localmente con dati e licenze, nessun download al primo uso. Un percorso Rust con tract potrebbe evitare Python e ORT. Nessun peso o nuova dipendenza nell’app ordinaria.

Su macOS con toolchain, cache Cargo e app già predisposte, generare i raster con i due comandi storici se mancano. Sostituire i due percorsi con quelli prodotti. La preparazione online richiede uv. I 14 file sono vincolati da models.sha256. I test e la build non modificano le copie precedenti.

```sh
fnm exec --using=24 scripts/ocr-lab.sh
fnm exec --using=24 scripts/ocr-lab.sh progressiva
scripts/ocr-models.sh
fnm exec --using=24 scripts/ocr-engines.sh target/lab.documents target/lab.series
scripts/ocr-tract.sh target/lab.documents
python3 -B -m unittest discover -s crates/engramma-docs/tests/ocr
```

La prima directory stampata dal confronto conserva cases.json e i JSONL delle letture. La seconda contiene metrics.json, results.json, root e il binario isolato. Per ricostruire la sola anteprima prima di averne copiato il binario usare `scripts/ocr-engines.sh --preview target/lab.results`. La build ordinaria viene ripristinata all’uscita.
