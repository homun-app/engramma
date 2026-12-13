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
