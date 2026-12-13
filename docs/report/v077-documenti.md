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
