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
