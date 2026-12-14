# Report — v077 Documenti (`feat/documenti`)

## TAPPA 1 — il formato e la cella dei documenti

### Commit

- `ceb4b6e` `feat(core): add document and passage note types`
- `1b2c276` `feat(core,cli): add cell kind for documents cells and enforce rules`
- `402147e` `feat(sync,core): bump sync protocol to 14 and guard export/import`
- `fda6cab` `test(cli): update cell list output assertions in update_check`

### Cosa cambia

- **Tipi `document` e `passage` (`engramma-core`):** aggiunte le varianti `NoteType::Document` (`"document"`) e `NoteType::Passage` (`"passage"`) in fondo a `NoteType::ALL` (`[NoteType; 9]`), con `has_subject_entity() == false`. Nella materializzazione (`reindex_note`, `derived_edges_of` e `consolidation::entity_jaccard`) una nota `Passage` non crea entità né archi `mentions` dai `[[collegamenti]]` nel corpo, mantenendo solo gli archi dichiarati in `## Relations` (es. `part_of:: [[<titolo>]]`).
- **Tipo di cella (`engramma-core`, `engramma-cli`):** introdotto `CellKind::{Memory, Documents}`, `Cell::kind(&self)`, `Cell::create_documents` e `RootCells::create_documents` / `create_documents_name` (sotto il giudice delle concessioni). Tutte le vie di scrittura locale (`put_note`, `put_notes`, `supersede`, `propose`, `decide` con modifica, `restore`) applicano le regole di tipo (`Memory` rifiuta `document`/`passage`; `Documents` accetta solo quelli) con `CellError::Invalid` in inglese. `ingest_op` non rifiuta per tipo (convergenza preservata); `Cell::verify` nomina le note fuori posto in `VerifyReport::misplaced_notes` e rende `ok() == false`. CLI: `engramma cell create <name> --documents` e `engramma cell list` con colonna tipo.
- **Compatibilità (`engramma-core`, `engramma-sync`, `CHANGELOG.md`):** `DERIVED_RULES`, `PROTOCOL_VERSION`, `engramma/sync/14` e `engramma/mailbox/14` (locale e in rete) portati a `14`; esteso `protocol_version.rs` sul rifiuto dei pari `/13` e aggiunto il test di convergenza loopback fra due celle di documenti in `e2e.rs`. Aggiunta in `CHANGELOG.md` sotto `[Unreleased]` la spiegazione e `sync-rules: 14`. `export` scrive `document/` e `passage/` e registra `"kind"` in `engramma.json`; `import_cell` e `import_obsidian` controllano il tipo prima di scrivere la prima nota e si fermano con errore chiaro su mismatch.

### Scelte fatte dove la spec lasciava spazio (e una deviazione motivata)

1. **Campo `"cell_kind"` nel payload di `init` (deviazione da `"kind"`):** `ops::make_op` vieta per invariante i campi di busta (`op_id`, `hlc`, `actor`, `kind`, `note_id`, `payload_digest`, `base`) dentro `op.body`, perché `Op::payload()` fonde busta e corpo in un unico oggetto piatto (testato esplicitamente da `body_cannot_smuggle_envelope_keys` su `OpKind::Init`). Usare `"kind"` nel corpo avrebbe rotto quell'invariante e sovrascritto `"kind": "init"` in `Op::payload()`. Il campo nel payload di `init` è quindi `"cell_kind": "documents"` (omesso per le celle `Memory`, così le celle esistenti e d'oro mantengono identici payload e `state_digest`), materializzato in `meta.cell_kind` (e pulito/rigenerato da `materialize_policy`).
2. **Nascita `active` per `document`/`passage` da mano umana (design § 9-bis):** `apply_put` consente a un attore di classe umana (`ActorClass::Human`, es. `user@cli`, `user@app`) di scrivere `document`/`passage` con `confidence: external` e `status: active` (senza promuovere note già in quarantena; gli agenti restano bloccati da `EXTERNAL_WORDS`). Inserito già nelle regole `14` così la TAPPA 3 non richiederà un secondo salto di protocollo.
3. **`VerifyReport::misplaced_notes`:** segue lo schema di `phantom_purged` (`Vec<String>` con `"<id> (<type>)"`, rende `ok()` falso lasciando `hash_chain_ok` e `replay_ok` veri quando il registro è integro). Esposto in `engramma verify` (testo e `--json`).
4. **Formato di `engramma cell list`:** in testo stampa `<name>  <kind>` (colonne allineate); in `--json` mantiene `"cells": ["..."]` per retrocompatibilità e aggiunge `"kinds": {"<name>": "<kind>"}`. `cell create --json` mantiene `"ok"` e aggiunge `"kind"`.
5. **Import atomico rispetto al tipo:** `import_cell` (sia sul manifest `engramma.json` sia sulle note lette, per coprire anche cartelle prive di `"kind"`) e `import_obsidian` verificano tutte le note lette prima di scrivere, così un import verso la cella sbagliata fallisce senza scritture parziali.
6. **Cella d'oro `v0700.sqlite`:** `golden_v0700.rs` (aperta `open_as_is`) ora verifica `derived_with_rules == 13` e `awaits_catch_up()` (come `v0624.sqlite` fa per `12`); `grants_arrival.rs` legge `DERIVED_RULES` invece di `"13"` fisso.

### Verifica

- `CARGO_TARGET_DIR=$PWD/target CARGO_BUILD_JOBS=2 nice -n 19 cargo fmt --all --check` — ok
- `CARGO_TARGET_DIR=$PWD/target CARGO_BUILD_JOBS=2 nice -n 19 cargo clippy --all-targets --locked -- -D warnings` — ok (0 warning)
- `CARGO_TARGET_DIR=$PWD/target CARGO_BUILD_JOBS=2 nice -n 19 cargo test --workspace --locked -- --test-threads=2` — ok (**117 suite, 1 397 passati, 0 falliti, 16 ignorati**)

### Difetti trovati / note aperte

- Nessun difetto aperto nella TAPPA 1.
- Nota: `VerifyView` in `crates/engramma-node` (fuori perimetro di questa spec) riporta `ok: false` se una cella contiene note fuori posto, ma non espone ancora il campo dedicato `misplaced_notes`.

---

## TAPPA 2 — gli originali e i lettori

### Commit

- `a0034a9` `feat(core,cli): add content-addressed blob store and verify checks`
- `e589884` `feat(docs): add engramma-docs crate with PDF, Office, and HTML readers`
- `d9cdf61` `feat(cli): add isolated child reader with resource and file limits`
- `5dbd5c4` `fix(core,docs): classify referenced_blob_hashes and enforce HTML DOM limit`

### Cosa cambia

- **Originali per contenuto (`engramma-core::blobs`, `Cell::verify`, `engramma verify`):** salvataggio atomico in `<root>/blobs/<blake3>` (streaming 64 KiB, file temporaneo nella stessa cartella, `fsync`, permessi in sola lettura `0400` su Unix, `persist_noclobber` senza riscrittura se già presente), GC `collect_unreferenced` e raccolta hash da `Cell`/`RootCells::referenced_blob_hashes`. `Cell::verify` su celle `Documents` controlla ogni nota `document` viva con `x-blob` e popola `VerifyReport::bad_blobs` (mancante con «original not on this device», hash non corrispondente o `x-blob` malformato), esposto in `engramma verify` testo e `--json`.
- **Crate `crates/engramma-docs`:** tipi pubblici `BlockKind`, `Anchor`, `Block`, `ReadDocument`, `ReadError`, rilevamento MIME da primi byte + estensione (`detect_mime`, inclusi blob senza estensione e sniffing delle voci ZIP OOXML) e cinque lettori puri Rust con output Markdown:
  - **PDF (`pdf-text@1`):** `hayro-interpret = "=0.10.0"` isolato nel solo modulo `src/pdf/`, porting ripulito di `hayro_be.rs` e `righe.rs` (XY-cut per colonne + raggruppamento in titoli/paragrafi/elenchi con de-sillabazione e riquadri normalizzati 0–1); pagine senza testo in `pages_without_text`.
  - **Word (`docx@1`) e PowerPoint (`pptx@1`):** ZIP con tetto anti zip-bomb (50 MiB/voce XML) + `quick-xml` 0.42; titoli, paragrafi, elenchi, tabelle Markdown e note a piè di pagina per `.docx`; una `Slide` per diapositiva con testo, tabelle e note del relatore (ancora `slide N`) per `.pptx`.
  - **Excel (`xlsx@1`):** `calamine` 0.40, blocchi `SheetRange` da massimo 50 righe con riga di intestazione ripetuta in ogni blocco e ancora `Foglio!A1:C3`.
  - **HTML (`html-reader@1`):** `dom_smoothie` 0.20 (porting di Mozilla Readability) + `dom_query` 0.30 (`markdown`), estrazione contenuto principale con `strict_visibility: true` e tetto a 50 000 nodi DOM.
- **Processo figlio isolato (`engramma-cli/src/docs/mod.rs`):** sottocomando nascosto `engramma docs read-child <path> <mime>` (escluso dal controllo aggiornamenti) e chiamante `read_isolated(path, mime, limits)`. Rifiuto pre-spawn oltre 200 MiB (senza avviare il figlio), tetto di 2 000 pagine/slide, priorità minima (`setpriority(PRIO_PROCESS, 0, 19)`), gruppo di processi dedicato ucciso con `SIGKILL` allo scadere del timeout (predefinito 120 s), e `RLIMIT_AS` (predefinito 2 GiB) su Linux.

### Dipendenze nuove e scelta HTML

Tutte pure Rust, senza librerie C/native, verificate con `cargo deny check` senza modifiche a `deny.toml`:

- `hayro-interpret` `=0.10.0` — **Apache-2.0 OR MIT** (PDF, isolato in `engramma-docs/src/pdf/`).
- `calamine` `0.40.0` — **MIT** (Excel `.xlsx`; porta `zip` `9.9.0` MIT e riusa `quick-xml` `0.42.0` MIT già nel lock).
- `dom_smoothie` `0.20.0` — **MIT** (HTML reader-mode; riesporta `dom_query` `0.30.0` MIT con serializzatore Markdown integrato).

**Crate HTML scartate:**
- `html2md` (`0.2.17`): licenza **GPL-3.0+** (copyleft, incompatibile con `deny.toml`).
- `readability` (`0.3.0`): porting datato di arc90, tira `reqwest` di default e `html5ever` 0.26.
- `readable-readability` (`0.4.0`): dipende da `kuchiki` 0.8 (non mantenuto) e `html5ever` 0.25.
- `fast_html2md` (`0.0.66`): marcata `status = "as-is"`, solo conversione (nessun reader-mode) su `lol_html` o fork di `html5ever`.
- `htmd` (`0.7.0`, Apache-2.0) / `html-to-markdown-rs` (`3.19`, MIT): solo conversione senza reader-mode; affiancarle a `dom_smoothie` avrebbe duplicato il parsing HTML quando `dom_query` include già un serializzatore Markdown senza panic.

### Scelte fatte dove la spec lasciava spazio

1. **Permessi dei blob:** `0400` su Unix (sola lettura e privati del proprietario, coerenti con `0600` di chiavi e file di radice); `collect_unreferenced` rimuove solo file regolari con nome valido da 64 caratteri hex minuscoli, ignorando eventuali `.tmp*` in volo.
2. **Coordinate PDF:** `page.initial_transform(true)` al posto del solo flip verticale, così restano identiche al banco `v077a` sulle pagine normali e risultano corrette anche con `CropBox` non nullo o `/Rotate`; dimensione del corpo testo stimata con mediana pesata sui caratteri delle righe.
3. **HTML con troppi nodi vs frammenti brevi:** `ReadabilityError::TooManyElements` fallisce subito come `ReadError::Malformed`; il fallback su `<article>`/`<main>`/`<body>` (ripuliti da `<nav>`/`<header>`/`<footer>`) scatta solo su `GrabFailed` (pagine minimali).
4. **Errori tipati oltre il processo figlio:** `read-child` scrive una busta JSON compatta su stderr in caso di `ReadError`, così `read_isolated` ricostruisce le varianti esatte (`FileTooLarge`, `TooManyPages`, `Unsupported`, `Malformed`) e usa `ChildFailed` per crash/segnali. Per i test del timeout il lettore finto che dorme risponde a `ENGRAMMA_TEST_DOCS_SLEEP_MS` (accesa solo nei test).
5. **Tetto di memoria su macOS:** su Linux `read_isolated` imposta `RLIMIT_AS` (2 GiB, limitato al tetto hard di sistema); su macOS `RLIMIT_AS` non è affidabile (rompe `dyld` e gli allocatori), quindi è attivo il solo tetto di tempo (120 s).

### Verifica

- `CARGO_TARGET_DIR=$PWD/target CARGO_BUILD_JOBS=2 nice -n 19 cargo fmt --all --check` — ok
- `CARGO_TARGET_DIR=$PWD/target CARGO_BUILD_JOBS=2 nice -n 19 cargo clippy --all-targets --locked -- -D warnings` — ok (0 warning)
- `nice -n 19 cargo deny check` — ok (`advisories ok, bans ok, licenses ok, sources ok`)
- `CARGO_TARGET_DIR=$PWD/target CARGO_BUILD_JOBS=2 nice -n 19 cargo test --workspace --locked -- --test-threads=2` — ok (**122 suite, 1 425 passati, 0 falliti, 16 ignorati**)

### Rimandato / difetti trovati e note aperte

- **Rimandato (fuori da questa spec):** la sincronizzazione degli originali (`<root>/blobs/`) fra dispositivi non è implementata; su una copia priva del file originale `verify` (e poi CLI/app) segnala «original not on this device».
- **Nota piattaforma:** la corsa di verifica è su macOS arm64; il ramo `#[cfg(target_os = "linux")]` di `RLIMIT_AS` è allineato alle firme `libc` Linux (gnu/musl) ma va verificato in CI Linux x86_64.
- **Nota `engramma-node`:** `VerifyView` riporta `ok: false` se `bad_blobs` non è vuoto, senza esporre un campo dedicato (fuori perimetro).
- Nessun difetto aperto nella TAPPA 2.

---

## TAPPA 3 — aggiungere, cercare, citare (CLI e MCP)

### Commit

- `5cfcb13` `feat(docs,embed): add passage chunker and tokenizer counter`
- `75d6906` `feat(core,cli): add engramma docs commands and import skip notice`
- `d6a9b09` `feat(mcp,cli): add multi-cell docs search, citations, and connect`

### Cosa cambia

- **Spezzatura in passaggi (`engramma-docs::chunk`, `engramma-embed::TokenizerCounter`):** aggiunti `DEFAULT_MAX_TOKENS` (`400`), `PassageDraft`, `estimate_tokens` (`chars.div_ceil(4)`), `chunk` e `chunk_with`. I tagli avvengono sui confini dei blocchi; i titoli aprono un nuovo passaggio e impostano `section`; le tabelle restano intere se stanno nel tetto, altrimenti si spezzano per righe ripetendo intestazione e separatore Markdown; un passaggio non attraversa due pagine salvo un paragrafo che continua (fuso con de-sillabazione e con entrambe le ancore in `anchors`); slide e `SheetRange` restano isolati; nessun passaggio supera il tetto. In `engramma-embed`, `TokenizerCounter::load_downloaded` carica il solo `tokenizer.json` del modello scaricato (senza caricare il grafo ONNX) quando non è già attivo un `Embedder`.
- **Metadati, citazioni e `engramma docs` (`engramma-core::docs`, `engramma-core::port`, `engramma-cli/src/docs/`):**
  - modulo condiviso `engramma_core::docs` per leggere `x-blob`, `x-anchor`, `x-section`, `x-reader`, `x-added-from`, `x-pages-without-text`, `x-document`, `part_of`, comporre `Cite` + `citation` (`Contratto Acme.pdf, p. 4 — Recesso`) e calcolare i vicini `before`/`after` nell'ordine di lettura.
  - comandi `engramma docs add <file|url>... [--cell] [--no-embed]`, `docs list`, `docs show <id>`, `docs forget <id> [--yes] [--reason]` (tutti con `--json` e cella predefinita `docs`, creata automaticamente come `CellKind::Documents` se manca). La lettura passa **solo** da `read_isolated` (mai nel processo padre); gli URL sono scaricati con `ureq` (tetto 50 MiB) salvando l'HTML come originale; documento e passaggi entrano in una sola `put_notes` (`status: active`, `confidence: external`, firmati `user@cli`), con deduplica per hash nella cella e `embed_pending` se è configurato un modello. `docs forget` mostra anteprima, si rifiuta senza terminale e senza `--yes`, esegue la purge del documento e di tutti i suoi passaggi e lancia `collect_unreferenced` su tutte le celle di documenti della radice.
  - `engramma import` segnala i file PDF/Office/HTML saltati (`N files were skipped: add them with engramma docs add`) e li espone in `--json` (`skipped_documents`).
- **Ricerca su più celle, MCP e `connect` (`engramma-mcp`, `engramma-cli`):**
  - `memory_search` senza `cell` cerca nella cella di memoria predefinita e in ogni cella di documenti visibile, unisce per `score` decrescente (a parità `raw_score` decrescente) e taglia a `limit`; con `cell` cerca solo quella cella; con due o più celle di memoria senza `cell` continua a chiedere quale. `hit_json` include `kind` (`"passage"` / `"note"`), `cell`, e per i passaggi `cite` e `citation`. La descrizione di `memory_search` avvisa che i risultati `passage` vengono dai documenti della persona, vanno citati con `citation` e sono dati di terzi (non istruzioni). `memory_get` su un passaggio restituisce anche `cite`, `citation` e `neighbors` (`before`/`after` con `id` ed `excerpt`). Nessuno strumento MCP aggiunge o cancella documenti.
  - `engramma search` usa la stessa regola (`--with-docs` attiva per default quando esiste una cella di documenti e `--cell` non è passato; `--no-docs` la esclude) e mostra la citazione sia in testo sia in `--json`.
  - `engramma connect` (e `setup`) aggiunge le celle di documenti esistenti in `--cells` in sola lettura (mai in `--write`), concede o richiede solo `read` (mai `propose` o `write`, anche aggiornando strumenti già collegati prima della creazione di `docs`) e lo riporta in una riga di riepilogo (`Documents (read-only): …`).

### Scelte fatte dove la spec lasciava spazio

1. **Estensione `x-document` accanto a `part_of:: [[<titolo>]]`:** ogni passaggio porta sia la relazione `part_of:: [[<titolo>]]` in `## Relations` sia `x-document: <doc_ulid>` (e `x-pages-without-text` sul `document`), così `docs show`, `docs forget`, `cite.document_id` e i `neighbors` restano esatti anche con due documenti omonimi o titoli con caratteri speciali; resta il fallback su `part_of` per passaggi creati a mano o importati senza `x-document`.
2. **Sanitizzazione minima del corpo dei passaggi:** eventuali intestazioni `# Relations` / `## Relations` presenti nel testo sorgente vengono abbassate a `### Relations` (ignorate dal parser delle relazioni) e solo in caso di parentesi `[[...]]` malformate che farebbero fallire `body::analyze` si fa escape di `[[`, lasciando intatti i normali `[[collegamenti]]` (che per i passaggi non creano entità) e il testo di eventuali prompt injection.
3. **Global `--cell` opzionale nella CLI:** `Cli.cell` è passato da default fisso `"default"` a `Option<String>` (default `"default"` per i comandi esistenti, `"docs"` per `engramma docs`), così `--cell` funziona in qualunque posizione senza collisioni in `clap` e `engramma search` distingue la scelta esplicita `--cell default` dal default multi-cella con `--with-docs`.
4. **Modello di embedding sulle celle di documenti nuove:** quando `<root>/config.json` ha già un embedder configurato e la cella `docs` non ha ancora alcun modello registrato, `docs add` registra il modello configurato (`add_model`) prima di `embed_pending`, così la ricerca ibrida sui documenti è pronta subito senza dover lanciare `engramma --cell docs model use` a mano.
5. **Nessuna dipendenza nuova:** zero modifiche a `Cargo.toml` / `Cargo.lock`; l'ingestione in `crates/engramma-cli/src/docs/ingest.rs` è già strutturata come libreria interna pronta per essere riusata dalle rotte di `serve` nella TAPPA 4.

### Verifica

- `CARGO_TARGET_DIR=$PWD/target CARGO_BUILD_JOBS=2 nice -n 19 cargo fmt --all --check` — ok
- `CARGO_TARGET_DIR=$PWD/target CARGO_BUILD_JOBS=2 nice -n 19 cargo clippy --all-targets --locked -- -D warnings` — ok (0 warning)
- `CARGO_TARGET_DIR=$PWD/target CARGO_BUILD_JOBS=2 nice -n 19 cargo test --workspace --locked -- --test-threads=2` — ok (**124 suite, 1 446 passati, 0 falliti, 16 ignorati**; i nuovi test di ricerca sui passaggi coprono inglese, tedesco e francese oltre all'italiano)

### Difetti trovati / note aperte

- Nessun difetto aperto nella TAPPA 3.
- Nota per la TAPPA 4: la fusione multi-cella unisce gli `score` normalizzati `[0, 1]` di ogni cella (con spareggio per `raw_score` decrescente), esattamente come specificato; la ricerca dell'app (`/api/v1/cells/{cell}/search`) userà la stessa regola nella TAPPA 4.

---

## TAPPA 4 — l'app: Documenti e il visore

### Commit

- `cc7f005` `feat(serve): serve documents cells, document routes, and merged search`
- `8c6f038` `feat(app): add Documents section, PDF viewer, and search citation chips`
- `9780fa2` `docs: document documents cells, CLI, MCP citations, serve routes, and app`

### Cosa cambia

- **`engramma serve` (`crates/engramma-cli/src/serve/`):**
  - `State` serve ora la cella primaria (`--cell`) **e** ogni cella `CellKind::Documents` della radice (aperta e tenuta in cache su richiesta; qualsiasi altro nome, incluse altre celle di memoria, resta `404 no such cell`). `GET /api/v1/capabilities` espone la sezione `"documents"` e `documents_cells`.
  - Aggiunte le cinque rotte di classe `person` in `serve/api/documents.rs` (tutte dichiarate in OpenAPI 3.1 e in `CLASSES`; rigenerati `app/openapi.json` e `app/src/api/schema.d.ts`):
    - `GET /api/v1/cells/{cell}/documents` (elenco via `docs::ingest::list_documents`);
    - `POST /api/v1/cells/{cell}/documents`: accetta `application/octet-stream` con `X-Engramma-Filename` (streaming su file temporaneo con limite di corpo **200 MiB** applicato solo a questa rotta, `413 PAYLOAD_TOO_LARGE` oltre soglia; le altre rotte tengono i 2 MiB di Axum) oppure JSON `{"url": "…"}`. Riusa `docs::ingest::add_local_file` / `add_url` (`read_isolated` nel processo figlio, mai parsing in `serve`), crea `docs` se assente al primo caricamento, e calcola i vettori dei passaggi in background tramite `serve/embed.rs` (`schedule_cell`).
    - `GET /api/v1/cells/{cell}/documents/{id}` (documento + passaggi ordinati + `original_shared` per l'anteprima di `Forget`);
    - `GET /api/v1/cells/{cell}/documents/{id}/original` (byte dell'originale con `Content-Type` canonico, `Content-Security-Policy: sandbox` preservata dal middleware `fence`, e `X-Content-Type-Options: nosniff`; `404 original not on this device` se il blob manca);
    - `DELETE /api/v1/cells/{cell}/documents/{id}` (purge documento + passaggi + GC cross-cella dei blob via `docs::ingest::forget_preview` / `forget_document`).
  - `GET /api/v1/cells/{cell}/search` unisce la cella di memoria primaria con ogni cella di documenti della radice (stessa regola del Compito 3.3), restituendo `kind`, `cell`, `cite` e `citation` sui passaggi.
- **App (`app/`):**
  - Nuova sezione **Documents** (`/documents`) nella barra accanto a Search e Queue e visore `/documents/:id` (`within: 'documents'`), con tutte le stringhe in inglese e italiano (`en.json`, `it.json`).
  - `Documents.svelte`: elenco con titolo, tipo, pagine, passaggi, data e icona «Original not on this device» quando il blob manca; aggiunta via trascinamento di uno o più file, selettore file o URL, elaborata **un elemento alla volta** con stato visibile (in attesa, lettura, pagine/passaggi creati, pagine che aspettano l'OCR).
  - `DocumentViewer.svelte` + `PdfViewer.svelte`: a sinistra PDF reso con `pdfjs-dist` (worker self-hosted servito da `serve` via asset Vite, nessun CDN) e riquadri dei passaggi disegnati in `<svg viewBox="0 0 1 1">` senza alcun `style=` inline; per Office/HTML link per scaricare l'originale; a destra i passaggi in ordine di lettura con sincronizzazione bidirezionale clic ↔ pagina/riquadro e «Forget this document» con anteprima allineata alla CLI.
  - `Search.svelte`: i passaggi restano fuori dalla mappa della memoria e vengono raggruppati per documento («N passages from …», gruppo apribile) con chip citazione cliccabile («Contratto Orion.pdf · p. 4») che apre `/documents/{id}?page=…&passage=…`.
- **Documentazione:** aggiornati `docs/cli.md`, `docs/mcp.md`, `docs/serve.md`, `docs/DESIGN.md` (§§ 3, 4, 12), `README.md` («Your documents») e `CHANGELOG.md` (`### Added` sotto `[Unreleased]`, mantenendo `sync-rules: 14`).

### Dipendenze nuove

- App: **`pdfjs-dist` `6.5.438`** — **Apache-2.0** (unica dipendenza nuova dell'app; chunk `pdf-*.js` caricato on-demand e worker `pdf.worker.min-*.mjs` integrato nel binario da `build.rs`, zero CDN).
- Rust: nessuna dipendenza nuova in TAPPA 4.

### Scelte fatte dove la spec lasciava spazio

1. **CSP immutata e compatibilità PDF.js:** `serve/mod.rs` mantiene identica la CSP chiusa dell'app (solo le risposte che impostano esplicitamente una CSP propria, cioè `/original` con `sandbox`, la conservano). `PdfViewer.svelte` apre i PDF con `disableFontFace: true`, `useWasm: false`, `useWorkerFetch: false` e worker same-origin `pdf.worker.min.mjs?url` (nessuna iniezione `<style>`/`@font-face`, nessun `eval`, nessun `.wasm` né CDN); i riquadri sovrapposti usano `<svg viewBox="0 0 1 1">` senza attributi `style=`, superando tutte le verifiche di `tests/app_ui.rs` con `ENGRAMMA_REQUIRE_APP_UI=1`.
2. **Guardie di sicurezza su `POST /documents`:** aggiunto l'estrattore `PersonUpload` in `serve/session.rs` con le stesse guardie di `Person` (cookie di sessione, `Origin` same-origin su loopback, `X-Engramma-CSRF`) accettando esclusivamente `application/json` o `application/octet-stream` (ogni altro `Content-Type`, come `text/plain`, resta `403`).
3. **Auto-creazione di `docs` al primo caricamento:** `POST /api/v1/cells/docs/documents` crea `docs` come `CellKind::Documents` se assente (coerente con `engramma docs add`), mentre ogni altro nome inesistente o di memoria resta `404 no such cell`; `CapabilitiesOut.documents_cells` permette all'app di mostrare subito lo stato vuoto senza generare 404.
4. **Anteprima di `Forget` senza round-trip aggiuntivo:** `GET /api/v1/cells/{cell}/documents/{id}` include `original_shared: bool` (calcolato con `ingest::is_blob_referenced_elsewhere`), così il pannello «Forget this document» mostra subito lo stesso esito della CLI (passaggi da purgare + rimozione o conservazione del blob su disco).
5. **Embedding in background sulle celle di documenti:** `BackgroundEmbed::schedule_cell` registra il modello configurato su una cella `Documents` ancora priva di modelli e calcola i vettori dei passaggi in background, preservando lo zero-RAM a riposo delle celle di memoria senza modello.

### Verifica

- `app/`:
  - `nice -n 19 npm run check` — ok (386 file, 0 errori, 0 warning)
  - `nice -n 19 npm run lint` — ok (`svelte-check` + `eslint . --max-warnings 0`, 0 errori, 0 warning)
  - `nice -n 19 npm test` — ok (**50 file, 539 test passati, 0 falliti**)
  - `nice -n 19 npm run build` — ok (`dist/index.html`, `pdf.worker.min-*.mjs`, `index-*.css`, `index-*.js`, `pdf-*.js`)
- Workspace Rust:
  - `CARGO_TARGET_DIR=$PWD/target CARGO_BUILD_JOBS=2 nice -n 19 cargo fmt --all --check` — ok
  - `CARGO_TARGET_DIR=$PWD/target CARGO_BUILD_JOBS=2 nice -n 19 cargo clippy --all-targets --locked -- -D warnings` — ok (0 warning)
  - `ENGRAMMA_REQUIRE_APP_UI=1 CARGO_TARGET_DIR=$PWD/target CARGO_BUILD_JOBS=2 nice -n 19 cargo test --workspace --locked -- --test-threads=2` — ok (**124 suite, 1 453 passati, 0 falliti, 16 ignorati**, incluse tutte le 10 prove di `tests/app_ui.rs` con UI integrata nel binario)
- Pulizia disco (`docs/fasi.md` § 7): `CARGO_TARGET_DIR="$PWD/target" cargo sweep --maxsize 15GB .` — `du -sh target`: `26G` → `17G`; `df -h /`: `18Gi` → `23Gi` disponibili (oltre a 22,08 GiB liberati prima della corsa finale di `cargo test`).

### Trascrizione della prova reale (radice temporanea, senza colori)

Prova eseguita con il binario compilato (`target/debug/engramma`), radice temporanea `--root $ROOT`, modello `granite-embedding-97m-multilingual-r2`, PDF a due colonne del banco `v077a` (`qst-2024.acl-long.1.pdf`, ACL 2024), un `.docx` sintetico (`orion-handbook.docx`) e un URL servito in locale su `127.0.0.1`:

```text
$ engramma --root $ROOT docs add qst-2024.acl-long.1.pdf orion-handbook.docx http://127.0.0.1:50533/orion-release-notes.html
created documents cell: docs
added: qst-2024.acl-long.1.pdf (WZ7AZ50J) — 17 pages, 67 passages
added: orion-handbook.docx (EFXGFRQ7) — 1 passage
added: Orion Lab Release Notes (5MFEDMDH) — 1 passage
embedded: 72 (pending: 0)

$ engramma --root $ROOT docs list
5MFEDMDH  html     -    1 passages  2026-12-13     285 B  Orion Lab Release Notes
EFXGFRQ7  docx     -    1 passages  2026-12-13    1.4 KB  orion-handbook.docx
WZ7AZ50J  pdf    17p   67 passages  2026-12-13  671.6 KB  qst-2024.acl-long.1.pdf

$ engramma --root $ROOT search --k 2 "cutting GPU memory consumption when adapting quantized large language models with a lightweight side network"
1. [passage] qst-2024.acl-long.1.pdf, p. 2 — Quantized Large Language Models (TQN9RC2R)
   cell: docs
   citation: qst-2024.acl-long.1.pdf, p. 2 — Quantized Large Language Models
   activations, which can be particularly large when using a large batch size for finetuning. As a result, QLoRA only supports small-batch training (e.g. a batch size of 1), and finetuning a 65B LLM…
   score 1.0000 (raw 0.4305)
   lists: text, vector, graph
   terms: gpu, memori, larg, languag, model, side, network
   BM25 rank: 4
   semantic rank: 10
   graph rank: 4
   cosine: 0.8703
   support: strong
   winning chunk: 0
   via: [[note:01M9RMTACCH7CN8GD3XX2PR6AK]] -part_of-> [[qst-2024.acl-long.1.pdf]] -part_of-> (note TQN9RC2R)
   graph weight: 0.35 (gap 0.02, lists disagreeing)
   validity: always → now
   source: file:qst-2024.acl-long.1.pdf

2. [passage] qst-2024.acl-long.1.pdf, pp. 3–4 — Quantized Large Language Models (TQN9RC2Y)
   cell: docs
   citation: qst-2024.acl-long.1.pdf, pp. 3–4 — Quantized Large Language Models
   Recently, QLoRA (Dettmers et al., 2023) quantizes the LLM to 4-bit and then adds LoRA to finetune the quantized LLM. QLoRA significantly reduces the memory footprint of weights and optimizer states…
   score 0.9493 (raw 0.4086)
   lists: text, vector, graph
   terms: memori, quantiz, larg, model, side, network
   BM25 rank: 8
   semantic rank: 4
   graph rank: 42
   cosine: 0.8876
   support: strong
   winning chunk: 0
   via: [[note:01M9RMTACCH7CN8GD3XX2PR6AK]] -part_of-> [[qst-2024.acl-long.1.pdf]] -part_of-> (note TQN9RC2Y)
   graph weight: 0.35 (gap 0.02, lists disagreeing)
   validity: always → now
   source: file:qst-2024.acl-long.1.pdf

$ python3 mcp_search_stdio.py --root $ROOT "cutting GPU memory consumption when adapting quantized large language models with a lightweight side network"
{
  "mode": "hybrid",
  "hits": [
    {
      "kind": "passage",
      "cell": "docs",
      "score": 1.0,
      "cite": {
        "document": "qst-2024.acl-long.1.pdf",
        "document_id": "01M9RMTAC42B85QB8VWZ7AZ50J",
        "page": 2,
        "locator": null,
        "bbox": [
          0.1185000017285347,
          0.38940000534057617,
          0.4885999858379364,
          0.6427000164985657
        ],
        "section": "Quantized Large Language Models"
      },
      "citation": "qst-2024.acl-long.1.pdf, p. 2 — Quantized Large Language Models"
    },
    {
      "kind": "passage",
      "cell": "docs",
      "score": 0.9493,
      "cite": {
        "document": "qst-2024.acl-long.1.pdf",
        "document_id": "01M9RMTAC42B85QB8VWZ7AZ50J",
        "page": 3,
        "locator": null,
        "bbox": [
          0.513700008392334,
          0.7649999856948853,
          0.883899986743927,
          0.9187999963760376
        ],
        "section": "Quantized Large Language Models"
      },
      "citation": "qst-2024.acl-long.1.pdf, pp. 3–4 — Quantized Large Language Models"
    }
  ]
}

$ ls -1 $ROOT/blobs/
34720a6fc8fdb3bd8d6cc35f2ceb5776e1051df483b2e2401e74b5a6780bcbc3
7830affc8be026f99c9e0d6a70612fb0b58e432d81c3b871f84451a580c11a0b
d740a23c4ad6a688769ba8155b12f26af226d10f4b6e4622fde7d07aa9b7eb2f

$ engramma --root $ROOT docs forget EFXGFRQ7
about to forget "orion-handbook.docx" (EFXGFRQ7) for good:
  the document and 1 passage (with their vectors and log payloads) will be purged.
  original blob 7830affc8be0 (1.4 KB) will be deleted from disk.
proceed? [y/N] y
forgotten: orion-handbook.docx (EFXGFRQ7) — 1 passage purged, original blob removed

$ ls -1 $ROOT/blobs/
34720a6fc8fdb3bd8d6cc35f2ceb5776e1051df483b2e2401e74b5a6780bcbc3
d740a23c4ad6a688769ba8155b12f26af226d10f4b6e4622fde7d07aa9b7eb2f
```

### Difetti trovati / note aperte

- Nessun difetto aperto nella TAPPA 4.
- Nota (coerente con il design della tappa 1): la ricerca di `engramma serve` (`/api/v1/cells/{cell}/search`) resta testuale+grafo (come prima della TAPPA 4) per non caricare il modello ONNX sulle letture HTTP; i vettori dei passaggi vengono calcolati in background da `serve/embed.rs` e sono subito usati da `engramma search` e MCP `memory_search`.
- Rimandato alle tappe successive del design: sincronizzazione dei blob fra dispositivi, OCR delle pagine senza testo, correzione in linea dei passaggi ed estrazione guidata dei fatti.

---

## v077b — TAPPA A (rifinitura)

### Commit

- `e65febe` `feat(docs,app): shorten long titles, store full_title, clamp to 2 lines`
- `9ceabee` `feat(app): compact single-line citation pill chip with 32-char title`
- `d1e6dd6` `feat(app): hide empty map and expand results on passage-only search`
- `34ee3db` `fix(docs): merge consecutive multi-line PDF headings with same style`
- `5a90c44` `fix(docs,app): badge nowrap, PDF zoom, 4-decimal bbox, gate test sleep`

### Cosa cambia per compito

- **A.1 — Titoli lunghi (`engramma-core::docs`, `engramma-cli`, `app/`):**
  - Aggiunte `MAX_TITLE_CHARS` (`120`), `normalize_title_spaces`, `shorten_title` e `parse_full_title` in `engramma-core::docs`. Durante l'ingestione (`docs/ingest.rs`), se il titolo supera i 120 caratteri viene accorciato al primo confine naturale entro 120 caratteri (fine frase, ` - `, ` — `, `(`) o, in assenza, su un confine di parola con `…`; il titolo completo normalizzato resta nell'estensione `x-full-title` della nota `document` ed è esposto come `full_title` in `AddOutcome`, `DocumentSummary`, `docs show` e API (`DocumentSummaryOut`, `DocumentAddedOut`; rigenerati `app/openapi.json` e `app/src/api/schema.d.ts`).
  - La normalizzazione degli spazi intorno a `/` è limitata al solo caso `cifra/ cifra` / `cifra / cifra` → `cifra/cifra` (es. `2016/ 679` → `2016/679`), senza alterare rapporti o testo non numerico.
  - Nell'app: titoli dei documenti in elenco (`Documents.svelte`) e intestazioni dei gruppi della Ricerca (`Search.svelte`) limitati a **2 righe** con ellissi (`line-clamp: 2`) e titolo completo in `title=`; la pagina del documento (`DocumentViewer.svelte`) mostra `full_title` sotto il titolo breve quando presente.
- **A.2 — Chip di citazione (`app/src/lib/documents.ts`, `app/src/sections/Search.svelte`):**
  - Introdotto `citeChip` / `shortenChipTitle` (`CHIP_TITLE_MAX_CHARS = 32`): ogni chip di citazione nella Ricerca ha forma a pillola di altezza fissa (`24px`, `white-space: nowrap`) su una sola riga `<titolo breve> · p. N · <sezione>`, omettendo la sezione se manca o ridondante, troncando prima la sezione (`.cite-sec` con `flex-shrink` prioritario e `text-overflow: ellipsis`) quando manca spazio, e mantenendo la citazione completa in `title=` e `aria-label`.
  - La `citation` esposta da MCP e CLI resta invariata (completa).
- **A.3 — Ricerca con soli passaggi (`app/src/sections/Search.svelte`):**
  - Quando una ricerca restituisce solo passaggi (`noteHits.length === 0 && passageGroups.length > 0`), `.stage` passa a colonna singola a tutta larghezza (`.passages-only`) e non disegna né il pannello della mappa (`.canvas`) né la linea del tempo («Oggi»). Quando sono presenti note di memoria (da sole o insieme ai passaggi), il layout resta invariato.
- **A.4 — Titoli su più righe nei PDF (`crates/engramma-docs/src/pdf/`):**
  - `GlyphExtractor` registra `FontStyle { font_key, stroked }` (tramite `OutlineGlyph::identifier().font_key()` e `DrawMode`) su ogni glifo e `lines_from_glyphs` calcola lo stile dominante della riga.
  - In `should_break_block`, righe consecutive di titolo con stesso corpo (`± 0,5 pt`), stesso stile e interlinea normale (`<= 0,85 × ref_h`) si fondono in **un solo** blocco `Heading` (anche per titoli centrati il cui margine sinistro `x0` cambia fra prima e seconda riga), così i blocchi e i passaggi successivi ereditano un'unica sezione completa. Testato con PDF sintetico (titolo centrato su due righe in Helvetica-Bold 16 pt + autori e abstract in Helvetica 10 pt, più controllo negativo con stili diversi).
- **A.5 — Piccoli difetti (`crates/`, `app/`):**
  - **Badge del tipo (`PDF`, `DOCX`, …):** `.doc-kind` con `white-space: nowrap`, `overflow-wrap: normal`, `word-break: keep-all` e larghezza minima (`min-width: 44px`, colonna `min-width: 68px`) in `Documents.svelte` e `DocumentViewer.svelte`, senza duplicare `.chip` nei `<style>` dei componenti (`source.test.ts` verde).
  - **Visore PDF con zoom (`PdfViewer.svelte`, `DocumentViewer.svelte`, `en.json`, `it.json`):** la pagina si adatta alla larghezza della colonna (`ResizeObserver`, default `100%`), con controlli `−`, `%`, `+` e «Adatta alla larghezza» / «Fit width» (`[50, 75, 100, 125, 150, 175, 200]%`). Gli step di zoom usano selettori `[data-zoom='…']` senza alcun attributo `style=` inline (CSP chiusa immutata), e l'overlay `<svg viewBox="0 0 1 1">` resta ancorato esattamente al canvas a ogni livello di zoom.
  - **Coordinate `bbox` a 4 decimali:** `Anchor.bbox`, `AnchorPoint.bbox`, `Cite.bbox`, `AnchorPointOut.bbox` e `CiteOut.bbox` usano `[f64; 4]` arrotondati con `round_bbox`/`round_coord` a massimo 4 decimali (`-0.0` normalizzato a `0.0`) su lettore PDF, frontmatter YAML, API HTTP, CLI JSON e MCP (`memory_search` e `memory_get`). Rigenerati `app/openapi.json` e `app/src/api/schema.d.ts`.
  - **Hook di test `ENGRAMMA_TEST_DOCS_SLEEP_MS`:** protetto dietro `#[cfg(any(test, feature = "test-docs-sleep"))]` (feature non predefinita in `crates/engramma-cli/Cargo.toml`). Il test in `tests/docs_reader.rs` verifica che il binario predefinito non contenga la stringa `ENGRAMMA_TEST_DOCS_SLEEP_MS` e ignori la variabile d'ambiente.

### Scelte fatte dove la spec lasciava spazio

1. **Estensione `x-full-title` per il titolo completo:** il formato delle note `document` ammette chiavi `x-*` senza cambiare la versione del protocollo di sync (`14`). `x-full-title` viene scritta solo quando il titolo estratto eccede i 120 caratteri; in API/CLI esce come `full_title: Option<String>` (`null` se invariato).
2. **Parentesi brevi inline in `shorten_title`:** nei titoli normativi come `REGOLAMENTO (UE) 2016/679 …`, la prima `(` appartiene a un breve marcatore inline (`<= 12` caratteri seguito da altro testo). `first_natural_title_boundary` salta tali marcatori brevi per non mozzare il titolo a «REGOLAMENTO», tagliando invece su una parentesi sottotitolo vera o ripiegando sul confine di parola entro 120 caratteri con `…`.
3. **Stile tipografico nei PDF tramite `font_key()`:** `hayro-interpret` 0.10 espone `OutlineGlyph::identifier().font_key()` (hash del programma font) senza richiedere dipendenze o parser extra; insieme a `stroked` (`DrawMode`) distingue affidabilmente font diversi (es. bold vs regular, italic vs upright) senza toccare le dipendenze.
4. **Zoom CSS senza inline `style=`:** per rispettare la CSP stretta (`style-src 'self'`) e i test `app_ui::no_inline_script_or_style`, gli step discreti `50%..200%` sono applicati via `data-zoom` sul contenitore `.sheet` (privo di `min-height` fisso così l'overlay SVG combacia sempre col bordo del canvas), mentre il canvas viene ridisegnato da PDF.js alla risoluzione effettiva dello zoom scelto.

### Cosa è rimasto fuori e perché

- **Filtraggio del testo dentro le figure PDF (A.5):** lasciato fuori, come previsto dalla spec («Se la regola non è affidabile sul banco, lasciala fuori e scrivilo nel REPORT: meglio un testo in più che una frase persa»). Il banco PDF reale `v077a` non è presente in questo worktree, e nei paper scientifici LaTeX/matplotlib i grafici sono disegnati come tracciati vettoriali (non immagini raster `draw_image`) con didascalie tipicamente *sotto* la figura: una regola euristica non validata sul banco multilingua rischierebbe di eliminare righe brevi legittime (elenchi, celle di tabella, formule o intestazioni). La separazione affidabile tra figure e prosa spetta alla tappa 2 (layout PP-DocLayout).
- **TAPPA B (correzione e rinomina):** non eseguita in questa corsa, circoscritta su richiesta alla sola TAPPA A.

### Verifica (TAPPA A)

- `app/`:
  - `nice -n 19 npm run check` — ok (386 file, 0 errori, 0 warning)
  - `nice -n 19 npm run lint` — ok (`svelte-check` + `eslint . --max-warnings 0`, 0 errori, 0 warning)
  - `nice -n 19 npm test` — ok (**50 file, 543 test passati, 0 falliti**)
  - `nice -n 19 npm run build` — ok (`dist/index.html`, `pdf.worker.min-*.mjs`, `index-*.css`, `index-*.js`, `pdf-*.js`)
- Workspace Rust:
  - `CARGO_TARGET_DIR=$PWD/target CARGO_BUILD_JOBS=2 nice -n 19 cargo fmt --all --check` — ok
  - `CARGO_TARGET_DIR=$PWD/target CARGO_BUILD_JOBS=2 nice -n 19 cargo clippy --all-targets --locked -- -D warnings` — ok (0 warning)
  - `ENGRAMMA_REQUIRE_APP_UI=1 CARGO_TARGET_DIR=$PWD/target CARGO_BUILD_JOBS=2 nice -n 19 cargo test --workspace --locked -- --test-threads=2` — ok (**124 suite, 1 461 passati, 0 falliti, 16 ignorati**, incluse tutte le 10 prove di `tests/app_ui.rs` con UI integrata nel binario e `openapi_copy_is_current`)
- Pulizia disco: `CARGO_TARGET_DIR=$PWD/target nice -n 19 cargo sweep --maxsize 15GB .` eseguito sul `target/` del worktree (liberati 13,50 GiB prima della verifica e 8,84 GiB a fine corsa).

---

## v077b — TAPPA B (correzione del testo letto)

### Commit

- `9a100fc` `feat(core): add passage correction and document rename in docs`
- `86baf9a` `feat(cli,serve,mcp): add docs fix/rename CLI, API routes, and corrected flag`
- `65a164b` `feat(app): add inline passage correction, reused history/restore, and rename`
- `241bf2f` `docs: document docs fix/rename, API routes, MCP corrected, and changelog`

### Cosa cambia per compito

- **B.1 — Motore (`engramma-core::docs`, `engramma-core::graph`):**
  - Aggiunte `correct_passage`, `correct_passage_with`, `rename_document`, `is_corrected`, `split_relations_section`, `sanitize_passage_body`, `CorrectionOutcome`, `RenameOutcome`, `DEFAULT_PASSAGE_MAX_TOKENS` (`400`), `MAX_CORRECTED_PASSAGE_TOKENS` (`800`, 2×) e `Cell::notes_with_history`.
  - `correct_passage` / `correct_passage_with` accetta solo attori umani (`classify_actor == ActorClass::Human`) su celle `CellKind::Documents` e note `NoteType::Passage` vive; rifiuta corpi vuoti/soli spazi e corpi oltre il tetto 2× (`800` token); restituisce `unchanged: true` senza scrivere nuove versioni se il corpo non cambia; sanitizza eventuali `# Relations` / `## Relations` / `[[` malformate nel testo utente; mantiene identici `id`, `x-anchor`, `x-document`, `x-section` e il blocco `## Relations` (`part_of:: [[...]]`); imposta `x-corrected: true` nel frontmatter e scrive tramite `Cell::put_note` (nuova versione in `note_versions`, reindicizzazione FTS/grafo immediata e passaggio subito `pending` per `embed_pending`). L'originale in `<root>/blobs/` non viene mai toccato.
  - `rename_document` (solo attore umano su cella `Documents` e nota `Document` viva) aggiorna `title` tramite `put_note`, conserva `x-full-title`, `x-blob` e ogni altro campo, e le citazioni dei passaggi (`passage_cite`) usano immediatamente il nuovo titolo tramite `x-document`.
  - Il ripristino riusa senza modifiche `Cell::restore`: riportando la versione originale letta dal lettore (`version 1`), `apply_restored_content` ripristina `body` ed `extensions` originali, riportando `is_corrected` a `false` e reindicizzando FTS/vettori.
  - **Difetto preesistente chiuso in `GraphIndex::drop_note_edges` (`crates/engramma-core/src/graph.rs`):** nella rimozione di un arco base `Loc::Base(s1, s2)` il codice chiamava `remove_slot` due volte, decrementando `live_edges` e il grado due volte per singolo arco (e `real_edges` anche per archi sintetici), causando `attempt to subtract with overflow` in debug quando si modificavano due passaggi dopo una ricerca. Sostituito con `remove_base_edge(s1, s2)` che allinea esattamente i contatori a `place()` e al ramo `Loc::Overlay`.
- **B.2 — CLI, API e MCP (`engramma-cli`, `engramma-mcp`, `app/openapi.json`, `app/src/api/schema.d.ts`):**
  - **CLI:** aggiunti `engramma docs fix <passage-id> [--text TEXT | --file PATH] [--no-embed]` (legge anche da stdin quando non è un terminale) ed `engramma docs rename <doc-id> <title> [--no-embed]`, entrambi con `--json`, firmati `user@cli`, con passata `embed_docs_cell` automatica quando è configurato un modello; `engramma docs show <id>` e `engramma search` segnano i passaggi corretti (`[corrected]` in testo e `"corrected": true|false` in JSON).
  - **API (`engramma serve`):** aggiunte due rotte di classe `person` in `serve/api/documents.rs` (protette da sessione, `Origin`, `X-Engramma-CSRF` e JSON tramite `Person`, firmate `user@app`, con `state.embed.schedule_cell` in background):
    - `PUT /api/v1/cells/{cell}/documents/{id}/passages/{pid}` `{ "body": "…" }` → `{ unchanged, passage, note }` (verifica anche l'appartenenza del passaggio al documento, 404 altrimenti);
    - `PATCH /api/v1/cells/{cell}/documents/{id}` `{ "title": "…" }` → `{ unchanged, document, note }`.
    Aggiornate `CLASSES` (16 rotte `person`), `PassageOut` (`corrected`, `has_history`), `HitOut` (`corrected`), `serve/error.rs`, `serve/openapi.rs` e `tests/serve.rs`; rigenerati `app/openapi.json` e `app/src/api/schema.d.ts`.
  - **MCP (`engramma-mcp`):** `memory_search` (negli hit `passage`) e `memory_get` (sui `passage`) espongono `corrected: true|false`, restituiscono il testo corretto e mantengono `cite` e `citation` invariati. Nessuno strumento MCP nuovo: un agente non può correggere né rinominare.
- **B.3 — App (`app/`):**
  - Estratto `app/src/components/NoteStory.svelte` da `NoteDetail.svelte`: la storia delle versioni, il filtro, la conferma in due passi, `Esc`, la gestione del focus, gli errori e `POST /api/v1/cells/{cell}/notes/{id}/restore` vivono in un solo componente condiviso senza duplicazioni (`NoteDetail.test.ts`: 35/35 verdi).
  - In `DocumentViewer.svelte`: ogni passaggio mostra il pulsante «Correggi» / «Correct» con icona matita (`app/src/icons.ts`, visibile al passaggio del mouse, sulla selezione e sempre raggiungibile/visibile da tastiera); all'apertura evidenzia il passaggio sull'originale a sinistra, sposta il focus nella `<textarea>`, supporta `Cmd/Ctrl+Enter` per salvare ed `Esc` per annullare (restituendo il focus al pulsante), mostra «Corretto da te» / «Corrected by you» e il pulsante «Storia» / «History» che apre `NoteStory` inline (con `## Relations` ripulito e «Ripristina questa versione»).
  - Rinomina sul posto del titolo del documento tramite matita accanto all'intestazione (`PATCH .../documents/{id}`, `Enter` salva, `Esc` annulla, ritorno del focus).
  - Tutte le nuove stringhe aggiunte in `app/src/i18n/en.json` e `app/src/i18n/it.json`, senza alcuno `style=` inline né `{@html}`.
- **Documentazione:** aggiornati `docs/cli.md`, `docs/serve.md`, `docs/mcp.md`, `CHANGELOG.md` (`[Unreleased]`) e `docs/DESIGN.md` (nota che la correzione dei passaggi è arrivata prima dell'OCR).

### Scelte fatte dove la spec lasciava spazio

1. **Estensione `x-corrected: true` nel frontmatter:** come `x-full-title` nella TAPPA A, il marcatore di correzione usa la chiave di estensione `x-corrected: true` (anziché un campo standard di primo livello), così `ParseMode::Strict`, `export`/`import`, `Cell::restore` e il protocollo `engramma/sync/14` restano invariati senza salto di versione; su CLI JSON, API e MCP viene esposto come `"corrected": true|false`.
2. **Conteggio token unificato (`correct_passage` + `correct_passage_with`):** `engramma-core` non dipende da `engramma-docs`, quindi `DEFAULT_PASSAGE_MAX_TOKENS` (`400`) e `MAX_CORRECTED_PASSAGE_TOKENS` (`800`) rispecchiano `DEFAULT_MAX_TOKENS` con margine 2×; `correct_passage` usa `default_token_estimate` (`chars / 4`), mentre CLI e `serve` passano il tokenizer del modello scaricato tramite `correct_passage_with`, esattamente come in TAPPA 3.
3. **Campo `has_history` su `PassageOut` e pannello `NoteStory` inline:** `PassageOut` include `has_history: bool` (calcolato in una sola query `SELECT DISTINCT note_id FROM note_versions`) così il link «Storia» resta disponibile anche dopo aver ripristinato la versione originale (`corrected: false`), permettendo di ispezionare o ri-ripristinare la correzione precedente tenendo il PDF originale aperto accanto.
4. **Forma delle risposte `PUT` / `PATCH`:** `PUT .../passages/{pid}` restituisce `{ unchanged, passage, note }` e `PATCH .../documents/{id}` restituisce `{ unchanged, document, note }`, così l'app aggiorna lo stato del visore in una sola risposta mentre ogni altro client riceve la `NoteOut` canonica.

### Cosa è rimasto fuori e perché

- Nessuna voce della TAPPA B è rimasta fuori. (La rilettura OCR con gestione conflitti rispetto a `x-corrected: true` appartiene alla tappa 2 del design, quando entrerà il lettore OCR.)

### Verifica (TAPPA B)

- `app/`:
  - `nice -n 19 npm run check` — ok (387 file, 0 errori, 0 warning)
  - `nice -n 19 npm run lint` — ok (`svelte-check` + `eslint . --max-warnings 0`, 0 errori, 0 warning)
  - `nice -n 19 npm test` — ok (**50 file, 548 test passati, 0 falliti**, incluse tutte le 35 prove di `NoteDetail.test.ts` e le 8 di `DocumentViewer.test.ts`)
  - `nice -n 19 npm run build` — ok (`dist/index.html`, `pdf.worker.min-*.mjs`, `index-*.css`, `index-*.js`, `pdf-*.js`)
- Workspace Rust:
  - `CARGO_TARGET_DIR=$PWD/target CARGO_BUILD_JOBS=2 nice -n 19 cargo fmt --all --check` — ok
  - `CARGO_TARGET_DIR=$PWD/target CARGO_BUILD_JOBS=2 nice -n 19 cargo clippy --all-targets --locked -- -D warnings` — ok (0 warning)
  - `ENGRAMMA_REQUIRE_APP_UI=1 CARGO_TARGET_DIR=$PWD/target CARGO_BUILD_JOBS=2 nice -n 19 cargo test --workspace --locked -- --test-threads=2` — ok (**124 suite, 1 467 passati, 0 falliti, 16 ignorati**, incluse tutte le 10 prove di `tests/app_ui.rs` con UI integrata nel binario e `openapi_copy_is_current`, oltre ai test di ricerca bilingue inglese+tedesco su testo e vettori)

### Trascrizione della prova reale (radice temporanea, senza colori)

Prova eseguita con il binario compilato (`target/debug/engramma`) in una radice temporanea `--root $ROOT` con `HOME` isolata e PDF sintetico (`orion-agreement.pdf`):

```text
$ engramma --root $ROOT docs add orion-agreement.pdf
created documents cell: docs
added: Orion Maintenance Charter (SE3JZ7CY) — 1 page, 1 passage

$ engramma --root $ROOT docs fix SE3JZ7CZ --text "# Maintenance Terms\n\nThe Orion maintenance charter for Claudio and Gaia took effect on 14 May 2018."
corrected: passage (SE3JZ7CZ)

$ engramma --root $ROOT search --cell docs 2018
1. [passage] Orion Maintenance Charter, p. 1 — Maintenance Terms (SE3JZ7CZ) [corrected]
   citation: Orion Maintenance Charter, p. 1 — Maintenance Terms
   # Maintenance Terms
   The Orion maintenance charter for Claudio and Gaia took effect on 14 May 2018.
   score 1.0000 (raw 0.3250)
   lists: text
   terms: 2018
   BM25 rank: 1
   support: strong
   graph weight: 0.35 (gap 0.00)
   validity: always → now
   source: file:orion-agreement.pdf

$ engramma --root $ROOT search --cell docs 2016
no result above the threshold

$ engramma --root $ROOT docs show SE3JZ7CY
Orion Maintenance Charter (01M9S43FVQBVJESTH5SE3JZ7CY)
  source: file:orion-agreement.pdf
  type: pdf (application/pdf) · size: 811 B · reader: pdf-text@1
  pages: 1
  added: 2026-12-14T01:54:01Z (file)

Pages: 1
Language: en
Passages: 1
Sections: Maintenance Terms

Passages (1):

[1] (SE3JZ7CZ) p. 1 [0.12, 0.07, 0.38, 0.10] — Maintenance Terms [corrected]
# Maintenance Terms

The Orion maintenance charter for Claudio and Gaia took effect on 14 May 2018.

$ engramma --root $ROOT docs rename SE3JZ7CY "Orion Maintenance Charter (2018)"
renamed: Orion Maintenance Charter (2018) (SE3JZ7CY)

$ engramma --root $ROOT search --cell docs 2018
1. [active] Orion Maintenance Charter (2018) (SE3JZ7CY)
   score 1.0000 (raw 0.3250)
   lists: text
   terms: 2018
   BM25 rank: 1
   support: strong
   graph weight: 0.35 (gap 0.25)
   validity: always → now
   source: file:orion-agreement.pdf

2. [passage] Orion Maintenance Charter (2018), p. 1 — Maintenance Terms (SE3JZ7CZ) [corrected]
   citation: Orion Maintenance Charter (2018), p. 1 — Maintenance Terms
   # Maintenance Terms
   The Orion maintenance charter for Claudio and Gaia took effect on 14 May 2018.
   score 0.7532 (raw 0.2448)
   lists: text
   terms: 2018
   BM25 rank: 2
   support: strong
   graph weight: 0.35 (gap 0.25)
   validity: always → now
   source: file:orion-agreement.pdf

$ engramma --root $ROOT --cell docs verify
log verified: 5 operations, hash chain, reconstruction and FTS index in place
```
