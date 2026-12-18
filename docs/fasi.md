# Le fasi leggere (v0.6.15)

Scritto nella v0.6.15, dopo sei fasi di fila sulla compattazione: ogni caccia
trovava un difetto sotto, e la compattazione — un'**ottimizzazione** — teneva
bloccata la release locale di una memoria che, per una persona, cresce di
poco. Da qui la rotta: la compattazione esce dal percorso critico (dietro
l'opzione `experimental: ['compaction']` del binding e `--sperimentale`
della CLI), il suo lavoro continua in un filone a parte, e le fasi diventano
leggere. Le regole:

1. **Il REPORT è una pagina per fase** (al massimo ~120 righe): cosa cambia,
   i numeri misurati, i difetti trovati, il verdetto. Le analisi lunghe
   vanno in DESIGN (se restano vere) o non vanno da nessuna parte. La storia
   fino alla v0.6.14 sta in `docs/storia/REPORT-fino-alla-v0.6.14.md`.
2. **I commit:** titolo di al massimo 72 caratteri, corpo di al massimo 5
   righe. Il dettaglio sta nel REPORT o nel codice.
3. **Le misure** si fanno solo se la fase tocca un percorso caldo
   (inserimento, ricerca, `verify`, sync, apertura della cella), contro il
   tag precedente, col doppio cancello della v0.6.14. Se la fase non lo
   tocca, niente misure.
4. **La caccia, a livelli:**
   - a ogni push, il CI (livello 1, `.github/workflows/ci.yml`) — dal
     v0.6.16 deterministico col seme fisso `PROPTEST_RNG_SEED`: un rosso
     del cancello è sempre una regressione;
   - il cancello di `scripts/caccia.sh` **solo** se la fase tocca codice
     coperto da una proprietà della suite — l'inventario
     `crates/engramma-core/tests/properties.txt` — e solo sulle
     proprietà toccate: il binding e la CLI non fanno partire il
     cancello (v0.6.16; prima la regola diceva «crates/*/src»);
   - il cancello intero prima di una release che cambia il motore;
   - la caccia notturna resta com'è (l'installazione è dell'utente).
5. **Un tema per fase, scelto dal prodotto:** cosa serve a Homun. Un difetto
   che una caccia trova in una funzione sperimentale va dichiarato, non
   inseguito.
6. **Il triage dei difetti** (v0.6.16). Un difetto si corregge nella
   fase in cui si trova solo se è raggiungibile dall'API stabile di
   Homun — la sezione «Cosa Homun può usare» di `docs/node.md` — **e**
   perde dati, oppure lascia uno stato che `verify` non vede. Tutti gli
   altri si dichiarano in `open-defects.txt`, con chi li raggiunge e
   cosa succede, e la fase va avanti.
7. **La pulizia del disco a fine fase** (v0.6.19). Ogni fase lascia in
   `target/` i binari di tutte le sue build: circa 25 GB in due giorni,
   perché cargo non toglie mai quelli vecchi. A fine fase, **sempre con
   la cartella esplicita** (una shell con `CARGO_TARGET_DIR` nell'ambiente
   pulirebbe un'altra cartella):
   ```sh
   CARGO_TARGET_DIR="$PWD/target" cargo sweep --maxsize 15GB .
   rm -rf "$TMPDIR/engramma-cli-plain" "$TMPDIR/engramma-cli-relay"
   ```
   Il primo comando tiene i 15 GB più recenti, così la build dopo non
   riparte da zero. Il secondo toglie le cartelle di build di
   `relay_cli.rs`, che il test ricrea. Nel REPORT vanno `df -h /` e
   `du -sh target`, prima e dopo.
   **Mai `cargo clean` senza `--profile` o `-p`** (v0.6.22): in cargo 1.95
   anche `cargo clean --target <triple>` senza profilo svuota `target/`
   per intero. I registri delle cacce, per questo, dalla v0.6.22 stanno
   in `.caccia/` alla radice, fuori da `target/` (`CACCIADIR` li mette
   altrove). Le due cartelle di `relay_cli.rs` si tolgono anche con
   `CARGO_TARGET_DIR="$TMPDIR/engramma-cli-plain" cargo clean`, quando la
   shell non lascia cancellare a mano.

## La release (v0.7.0.1)

**Le note di ogni release portano la riga a macchina `sync-rules: <n>`**,
con la `PROTOCOL_VERSION` di quella versione (oggi `14`, ALPN `sync/14`):
una riga sola, così com'è — niente elenco, niente blocco di codice, niente
altre parole dopo il numero. La legge la CLI: `engramma` la confronta con
la `PROTOCOL_VERSION` del suo binario e, se è diversa, l'avviso di
aggiornamento porta la riga `this version changes the sync rules: update
every device` (sotto `engramma <nuova> is out …`), e `engramma self update`
la dice prima di installare. Chi non la porta è letto come «non dice»:
l'avviso non inventa nulla — ma se una release più nuova del binario ne
porta una diversa dalla sua, l'avviso c'è lo stesso (meglio un avviso in
più che dispositivi che smettono di parlarsi).

La riga va nel corpo della release di GitHub, scritta dal processo di
release PRIMA di pubblicarla: l'aggiornamento automatico della versione
precedente la legge dalle note già al primo controllo.

## Verifica macOS prima del tag (0.8.0-beta.1)

Dalla beta.4, durante lo sviluppo eseguire le prove interessate sul modulo
compilato, ad esempio in crates/engramma-node con
`node --test __test__/archive.test.js`. Per diagnosticare la sincronizzazione
usare `ENGRAMMA_VERIFY_CONVERGENCE=1 node --test --test-name-pattern='C5[.]4:' __test__/sync-pair.test.js`.
Il confronto finale include ID, stato e testo di 20.001 note. Rimane
obbligatoria la ricezione già al primo tentativo.

Riservare il giro completo al commit candidato. Se fallisce la fase Node
dopo il successo di Rust e della CLI, usare `scripts/check-macos.sh --retry-js`
nello stesso checkout e ambiente entro 24 ore. Verifica commit pulito,
strumenti, impostazioni di build, CLI e file dell’interfaccia, poi reinstalla
le dipendenze Node, ricompila il modulo e riesegue l’intero contratto JS.
Un cambio di revisione o input richiede un giro completo. La tappa parziale
non vale per `--check`. Conservare il log originale e quello del nuovo
tentativo. Serve Python 3 con la libreria standard.

Usare un checkout pulito su Apple Silicon del commit esatto da pubblicare.
Con Node della versione in `app/.nvmrc` eseguire `scripts/check-macos.sh`.
Con fnm si può usare `fnm exec --using="$(cat app/.nvmrc)" bash scripts/check-macos.sh`.
La verifica costruisce l'app, esegue Clippy e i test dell'intero workspace
con seme e numero di casi della CI, poi compila CLI e addon in release e
verifica il contratto JS. Come nella CI, i test dipendenti dai modelli
incorporati sono esclusi. Log e risultato restano in `target/macos-check/`.

Subito prima del tag eseguire `scripts/check-macos.sh --check`. Se manca
l'esito, il checkout è sporco o il commit è cambiato (anche per un merge),
ripetere la verifica. Annotare SHA e durata nella verifica della release.
La procedura per il tag è [release macOS](macos-release.md). Il Mac
firma l'archivio e lo carica in bozza prima di inviare il tag. Il workflow
si ferma se mancano la bozza o una firma valida per quel commit.

La CI Linux arm64 resta sulle PR. Anche x86_64 è richiesto sulle PR
`release/*` e su main. Le verifiche Mac si eseguono solo in locale.
