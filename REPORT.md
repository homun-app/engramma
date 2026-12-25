# REPORT — Engramma

Una pagina per fase (docs/fasi.md). La storia fino alla v0.6.14, fase per
fase, sta in [docs/storia/REPORT-fino-alla-v0.6.14.md](docs/storia/REPORT-fino-alla-v0.6.14.md).

## Sviluppo locale 0.8.0-beta.7 · 23 dicembre 2026

Interfaccia basata sulla sesta proposta. Grafo a livelli e ricerca condividono
i collegamenti reali. La vista completa resta raggiungibile. Le origini
documentali sono riferimenti di navigazione e non creano archi in memoria.
La lettura per cella in Gestione mostra la disponibilità e i conteggi della
sessione. Le impostazioni distinguono salute e preferenze.

Il nuovo POST delle note è riservato alla persona sulla memoria attiva.
L’identità è assegnata dal server. Nessuna variazione al protocollo MCP,
alle autorizzazioni, allo schema dell’archivio o al contratto Node.

## Sviluppo locale 0.8.0-beta.4 · 18 dicembre 2026

Il controllo Node manca nella beta.3. Il modulo in sviluppo riconosce
un archivio sintetico della 0.7.7-beta.4, rifiuta l’apertura prima di
creare file e apre una copia aggiornata con le autorizzazioni sospese.
Per ripetere usare `scripts/check-node-archive.sh` con i percorsi
assoluti delle due CLI dopo la build del modulo. Il test copre anche
due agenti distinti e la revoca da un altro processo mentre il risultato
attende la consegna. L’integrazione dell’host richiede prove proprie.

La prova estesa C5.4 confronta la replica dopo un’interruzione durante
20.000 scritture. Sul primo modulo di sviluppo il primo tentativo si
è fermato dopo 45 s senza ricevere operazioni. Verificare separatamente
lo stop, la prima ripresa e la convergenza. Separare il trasporto
dal lavoro locale ha permesso al primo tentativo di ricevere 4.081
operazioni. Dopo sedici passate su una prova mancavano ancora 68 note.
Il confronto si fermava a due scambi anche quando richiedeva di proseguire.
La beta.4 permette fino a sedici scambi per cella con un dispositivo che
dichiara il supporto. A partire da 2.048 differenze già individuate si
passa al trasferimento. Il limite precedente resta per altri dispositivi.
Le prove di sviluppo non qualificano la distribuzione.

## Candidato locale 0.8.0-beta.1 · 17 dicembre 2026

Riprodotto su due archivi sintetici il passaggio da A a B. La nuova voce
cercava in B ma SessionStart inseriva una nota di A nel contesto. Ora
connect confronta i comandi riconosciuti con quelli generati per la
configurazione richiesta, senza eseguirli. Prima della sostituzione
rimuove gli hook incompatibili. Una voce già aggiornata può ancora
richiedere questa pulizia. Gli hook compatibili restano attivi.
Per abilitare l’indice su B occorre una scelta esplicita.

Prova su macOS con client simulato, cambio di radice, celle e chiave,
anteprima, hook di terzi e impostazioni illeggibili. 19 test connect_hooks,
61 serve, 12 update_check, 585 app e 4 strumenti di rilascio superati.
Il primo collaudo con ENGRAMMA_NO_UPDATE_CHECK impediva anche il contatto
con il simulatore locale degli aggiornamenti. Rieseguito senza la variabile.
Clippy workspace con avvisi bloccanti superato.

Il confronto è testuale. Comandi riscritti a mano possono essere rimossi
anche se equivalenti oppure sfuggire al riconoscimento. La modifica di
due file e il comando del client non sono una transazione. Una sostituzione
fallita può lasciare gli hook rimossi. Chiudere le sessioni prima di
cambiare memoria e verificare le impostazioni. Nessun collaudo con Claude
Code reale. Per la migrazione da v1 e i limiti vedere [MCP](docs/mcp.md).

## B1.7 · Permessi e sessioni locali · 17 dicembre 2026

[Guida e limiti](docs/mcp.md). In Permessi le identità precedono le
concessioni. Solo le anomalie aprono il confronto fra configurazioni
salvate, avvii osservati e azioni disponibili per sessione e per cella.
I tre profili e le personalizzazioni restano facoltativamente espandibili.
La verifica è puntuale, ripetibile senza consumare un uso. Restringi o
revoca porta alla prima concessione attiva senza modificarla.

Il server stdio aggiornato mantiene un record privato con blocco esclusivo
dopo l’inizializzazione. Verifica del codice di autenticazione con la
credenziale corrente e del legame nel registro. Riutilizzati i controlli
della lettura singola, della proposta singola, della scrittura diretta e
della sorgente PDF. Nessuna esecuzione dei comandi trovati nei file.
GET /api/v1/grants riservato alla persona, campo access facoltativo,
output CLI invariato. Nessuna nuova dipendenza.

**Collaudo locale precommit**, Mac M4 24 GiB, dev offline locked, 4 job.
398 test Rust superati (20 grants, 32 MCP, 329 CLI, 7 serve mirati,
10 app_ui), due ignorati per prerequisiti OCR. 585 test app, lint,
build, copia OpenAPI, Ruff e rustfmt mirati. Corretto un secondo ruolo
status nella pagina. Ricompilato dopo la rigenerazione degli asset.
Aggiornati i controlli della classe e delle chiavi dell’API. Il conteggio
precedente delle risposte di errore era già superato, 201 nel documento
di partenza e in quello corrente. Nessun controllo di forma rimosso.

Chrome italiano su loopback con HOME temporanea, due agenti sintetici,
1360 × 940 chiaro e 390 × 850 scuro. Confronto, identità, cambio profilo
in anteprima con eccezione conservata, navigazione verso la revoca.
[scripts/check-b1.py](scripts/check-b1.py) include copia della voce,
due processi diversi, percorso differente, record manomesso, politica off,
lettura e aggiunta singole, revoca in sessione, rotazione, arresto forzato,
sorgente PDF e configurazione illeggibile. Nessun segreto di lancio
nel risultato verificato.

Due passaggi focalizzati con 64 descrittori, 1,81 e 1,86 s, CPU 1,12 e
1,08 s, RSS sommata 173,4 e 172,6 MiB. B1 completo 18,77 s, CPU 10,49 s,
190,2 MiB. Import locale 4,16 s, CPU 2,73 s, 149,5 MiB. Campioni ogni
25 ms, harness e figli, possibili pagine condivise e picchi persi.
Browser e build fuori dalle misure. Nessuna prova a freddo fisico, RAM
ridotta, Linux, Windows, replica o client reale. Nessuna attribuzione
certa ai bot che usano la stessa identità. Il blocco segnala presenza,
senza garantire reattività. Non rileva server storici o accessi autonomi
ai file. Nessuna pubblicazione.

## B1.6 · Migrazione offline con ritiro verificato · 17 dicembre 2026

Fabio ha autorizzato il ritiro della memoria operativa solo dopo verifica
integrale di nuova memoria e copia di sicurezza. [Procedura e ripresa](docs/mcp.md).
`migrate-archive` mostra il piano. Solo `--apply-and-retire` avvia la copia
privata completa (inclusi i segreti), ripristina da essa nella nuova
radice con accessi sospesi e controlla i due risultati. Percorsi nuovi,
spazio stimato per volume, niente collegamenti né modifiche ai client.
`recover-archive` resta separato e non ritira mai l'origine.

Il registro locale passa a v2, celle a schema 24. Un archivio con celle
che hanno già applicato concessioni non ricrea un registro mancante.
Resta il primo avvio delle celle anteriori alle concessioni. Stato sospeso
verificato, catene, originali, integrità SQLite e impronte BLAKE3. Controllo
dei file aperti con lsof di sistema e transazione esclusiva sul registro
di origine. Verifica finale delle impronte, revoche firmate e versione
di ritiro nella transazione. La nuova radice rimane bloccata dal marcatore
fino al commit. Le vecchie sessioni devono essere chiuse e i riavvii
disabilitati. Nessuna garanzia contro programmi con accesso ai file, copie
ostili, operazioni già in corso o sincronizzazione.

**Collaudo locale precommit**, Mac M4 24 GiB, dev offline locked, 4 job.
20 test core e 147 CLI mirati superati, uno di latenza ignorato.
[Prova mista](scripts/check-migration.py) con due build storiche di lavoro
b33093b-dirty e 1efa761-dirty. Sessione viva, originale corrotto, arresto
del migratore e alterazioni separate della copia e della destinazione
prima del ritiro, sorgente preservata. Successo su percorsi nuovi,
rifiuto delle riaperture storiche sulle due radici anche per anonimo e
nuovo nome, recupero dalla copia e rifiuto dopo alterazione. Errore
iniettato nell'ultima scrittura del registro, transazione annullata.

Con 64 descrittori, prova mista 8,13 s, CPU 4,95 s, RSS sommata 67,5 MiB.
Due passaggi PDF, 5 celle, 2 agenti, verifica di originale, origini,
operazioni, ricevute, citazione dopo riabilitazione esplicita e revoca.
4,19 e 3,83 s, CPU 3,01 e 2,75 s, picchi 142,3 e 137,7 MiB. Campioni
ogni 25 ms compresi harness e figli, possibili pagine condivise e picchi
persi. Regressioni B1 e import locale superate. Nessuna misura a freddo
fisico o limite RAM, prova Linux, Windows, spegnimento fisico, disco
pieno, installer, replica, UI nuova o client reale. L'applicazione della
migrazione richiede Unix con lsof. Configurazioni e identità visibili
nell'app restano un tema distinto.

Rustfmt e Ruff mirati superati. Clippy con avvisi bloccanti si ferma
su collapsible_if in cell/mod.rs:5990. La CLI controllata separatamente
segnala connect/identity.rs:154 e docs/ingest.rs:1040. Tutti e tre i
file erano invariati rispetto alla base db79d53.

## B1.5 · Recupero guidato offline e identità locali · 17 dicembre 2026

Approvati recupero guidato offline, primo avvio senza diritti impliciti e
credenziale per agente. Su c586181 riprodotti ritorno della lettura
revocata, lettura anonima e lettura con un nuovo nome nel preset libero.

**Prova**. Da una copia fidata e chiusa eseguire
`engramma --root ./nuova recover-archive ./copia`. Rivedere le celle e
ripetere con `--apply`. La destinazione deve essere nuova. Procedura e
migrazione in [docs/mcp.md](docs/mcp.md). Il recupero copia il registro
storico, usa un nuovo dispositivo, revoca i diritti anche globali e chiude
le richieste prima di copiare le celle. Controlla la catena del registro,
le celle e gli originali referenziati prima di rinominare la directory.
Configurazione, credenziali di lancio, token OAuth, cartelle, abbinamenti
e consensi alle uscite restano esclusi. La radice originale va conservata.

A recupero concluso, un'unica scelta facoltativa nel terminale propone
letture continuative per agente e cella. Nessuna preselezione, mai scritture
o usi singoli automatici. Conferma legata allo stato del registro.
Senza terminale o con JSON rimane tutto sospeso. Gli altri diritti si
configurano in Permessi. Nessun collegamento viene attivato dal recupero.

Ogni processo stdio richiede nome e file di avvio privato. Verifica
all'avvio e per ogni chiamata, compresi PDF e scrittura diretta. Un hook
senza credenziale valida omette l'indice. Rotazione e disconnessione
invalidano le chiamate successive. Le vecchie voci vanno aggiornate.
Un nuovo collegamento non interattivo nel preset libero deve specificare
client e celle per autorizzare. La scoperta automatica e il preset gestito
lasciano richieste. I bot con una voce in comune restano un unico agente.

**Limiti**. La sostituzione manuale di tutti i file può ancora annullare
revoche e consumi. Nessun isolamento da programmi con accesso alla CLI o
ai file del proprietario. Usare backup integri e fermi, senza file SQLite
di transazione residui. La verifica non autentica un backup ostile.
Un arresto forzato può lasciare una cartella privata .recover-* da
verificare separatamente. Nessuna ripresa della replica collaudata.
Nessuna nuova schermata grafica, prova Linux, memoria fisicamente ridotta,
versioni miste o client reali. Nessuna dipendenza aggiunta.

### Verifiche precommit

Mac M4 24 GiB, dev offline 4 job. 172 test CLI di integrazione (uno di
latenza ignorato), 39 unitari connect, 36 MCP. Compresi selezione e rinvio
in pseudo-terminale, migrazione OAuth, HTTP simulato, setup, hook e
configurazioni WSL simulate. Rustfmt e Ruff mirati. [check-b1](scripts/check-b1.py)
19,80 s, CPU 6,98 + 2,08 s, RSS 53,0 MiB. Chiavi scambiate e ruotate,
ripristino precedente a consumo e revoca, vecchia chiave negata anche
allo stesso percorso, ricerca proprietario, storico e originale, sola
lettura docs riconfermata, errori su WAL, originale assente e destinazione
occupata. Zero POST senza assenso e dopo revoca, controllo positivo su
loopback. [Import PDF](scripts/check-local-import.py) 4,01 s, CPU 1,89 +
0,57 s, RSS 60,4 MiB. Prova separata con 64 descrittori e 22 celle
sintetiche, 7.057.478 byte. Interruzione durante la copia senza destinazione
finale e con hash sorgenti invariati. Due recuperi in 0,366 e 0,370 s.
RSS massima della prova 42,0 MiB. Misure time -l non aggregate.

## B1.4 · Identità e primo avvio · 17 dicembre 2026

**Il ripristino integrale resta aperto.** Con una copia sintetica anteriore
sono tornate sia una scrittura consumata sia una lettura revocata. Revocare
lo strumento prima della riapertura ha bloccato i suoi argomenti, ma nel
preset libero un nome nuovo e l'avvio anonimo hanno letto ancora. Nel
gestito, dopo revoca, vecchio e nuovo nome bloccati, lettura riattivata
solo modificando l'eccezione. Proposta da decidere, recuperare in una
destinazione isolata con accessi sospesi e una sola revisione facoltativa.
Una sostituzione manuale di tutti i file richiede uno stato indipendente
per essere rilevata. Nessun cambio globale di preset o procedura introdotta.

Su 48dce40 riprodotti avvio fallito con identità residua per cella
inesistente e accettazione stdio del nome OAuth. Ora celle e lista di
scrittura si controllano prima del collegamento. Chiave e associazione
sono scritte insieme. Le concessioni iniziali di ogni strumento sono un
secondo gruppo atomico, può restare una chiave inerte. Un altro client
OAuth deve usare un altro nome anche dopo revoca. Stdio e hook verificano
l'origine locale. Liste e chiamate HTTP controllano client e ID OAuth
corrente. Se il collegamento fallisce la CLI revoca il nuovo grant OAuth.
I due database rimangono separati, interruzione fra le scritture da provare.

La migrazione sintetica mantiene celle, azioni e scadenza originali,
ignora la concessione revocata e non duplica quelle migrate. Non copre una
copia precedente alla revoca, registri misti o tutte le identità storiche.
Restano da decidere il primo avvio senza diritti automatici e una prova
di identità per distinguere bot locali con lo stesso nome. Nessuna garanzia
contro chi può accedere ai file del proprietario.

Mac M4 24 GiB, dev offline 4 job. 28 test core, 36 MCP, 124 CLI
(inclusi 48 HTTP locali), 3 configurazione embedding, rustfmt e Ruff mirati.
[check-b1](scripts/check-b1.py) 16,45 s, CPU 6,14 + 1,69 s, RSS 53,1 MiB.
Zero POST senza consenso, arretrati e query ricevuti dal simulatore dopo
assenso, zero POST e ricerca testuale dopo revoca nella sessione aperta.
[Import PDF](scripts/check-local-import.py) 3,14 s, CPU 1,72 + 0,46 s,
RSS 60,7 MiB. Misure time -l non aggregate. Nessuna nuova dipendenza,
prova app, Linux, RAM ridotta, sync o connessione reale. Il controllo
delle uscite riguarda il percorso embedding provato, non i processi locali.

## B1.3 · Lettura singola e permessi avanzati · 17 dicembre 2026

Su 5627b36 una copia integrale successiva al consumo impediva il riuso
dopo cambio profilo. Quella precedente consentiva di scrivere di nuovo.
Conserviamo il consumo nella cella e aggiungiamo una prenotazione esclusiva
per identificativo nella radice, in `.single-use`. In questo modo sostituire
il file della cella con una copia precedente non rinnova i nuovi permessi
consumati. Un errore dopo la prenotazione può costare un uso. I marcatori
locali `direct:*` non fanno parte del confronto di ricostruzione delle note.
Il test di recupero ha riprodotto e corretto anche questo errore di verify.

**Limite riprodotto anche sulla nuova build.** Ripristinare insieme tutti
i file precedenti all’uso riporta indietro anche le autorizzazioni.
Nessuno stato esterno all’archivio, servizio o segreto aggiunto. Una
garanzia contro il ripristino integrale richiede una fonte indipendente
o una procedura che invalidi i permessi prima della riapertura. Le vecchie
spese B1.2 hanno solo il marcatore nella cella.

[Permessi e comandi di recupero](docs/mcp.md). Il registro e Cedar
distinguono add, update, importpdf, readonce, trash, createcell.
Le azioni storiche restano leggibili. La sola write non basta per
importare PDF. Durata singola di proposta e scrittura ancora nella modalità
firmata. Le viste locali list, explain e memory_grants filtrano gli usi
consumati, mentre gli atti storici restano invariati. Il vincolo singolo
vale nel percorso locale testato. Evitare replica e versioni miste.

In Permessi, una ricerca o dettaglio stdio spende un tentativo per cella
anche se non trova nulla. Hook e altri strumenti di lettura non usano
questo permesso. Cestino solo su note attive non external con versione
verificata. Il proprietario usa recover sulla versione immediatamente
precedente. Restore conserva lo stato della nota. Creazione via CLI con
nome esatto, solo celle di note. Entrambi gli strumenti richiedono
--direct. Autonomo da solo non li autorizza.

### Verifica locale precommit

Mac M4 24 GiB, build dev offline quattro job, nessuna dipendenza aggiunta.
65 test core, 32 MCP, 106 CLI e 580 app superati. Lint e build app,
schema OpenAPI, rustfmt e Ruff mirati. Chrome italiano su loopback con
32 celle, ricaricamento e cambio profilo. Archivio sintetico temporaneo,
due chiavi e processi distinti, gara tra ricerca e get, riavvio, hook,
revoca selettiva, permessi PDF, cestino e recupero, verifica di entrambe
le celle, zero POST verso il ricevitore simulato senza consenso.
[check-b1](scripts/check-b1.py) in 17,58 e 14,50 s, CPU 6,95 + 2,20 e
6,36 + 1,90 s, RSS massima 54,0 e 53,8 MiB. [Import](scripts/check-local-import.py)
5,79 s, CPU 1,82 + 0,55 s, RSS 60,6 MiB. Misure time -l non aggregate.
Nessuna prova su RAM limitata, Linux, sync o assistenti reali. Lo stesso
utente della shell può scegliere un’etichetta altrui. B1 resta aperto.

## B1.2 · Eccezioni e scritture locali · 17 dicembre 2026

Riprodotta su 136f3c2 la riapertura di una cella revocata e una esclusa
al cambio di profilo globale. Ora Permessi ricostruisce le scelte dal
registro firmato e confronta i diritti con il piano, compresa la politica
delle proposte. La chiave dello strumento è visibile. I diritti di una
sessione dipendono anche dai suoi argomenti statici, che l’app non legge.
L’anteprima scade se cambiano piano, registro o stato mostrato.
Il profilo completo sostituisce l’ambito e chiude le richieste pendenti.
Le eccezioni esplicite restano anche quando coincidono con il profilo.
Per i vecchi profili senza indicazione di ereditarietà, le concessioni
nominative di profilo sono trattate prudenzialmente come eccezioni.

[CLI](docs/cli.md) e [MCP](docs/mcp.md) spiegano le scelte per cella.
Il registro conserva le azioni generali per compatibilità. La nota firmata
della concessione contiene profilo, eccezione e modalità. L'applicazione
dei limiti aggiuntivi avviene nel percorso locale. Il profilo stdio
dedicato --direct deve essere attivato esplicitamente. Una scrittura
singola impegna il suo identificativo nella transazione della nota.
Un tentativo di proposta lo impegna prima dei duplicati e del revisore.
Il registro generale può ancora riportare write o propose dopo il consumo.
La schermata del profilo controlla anche il consumo locale. Un permesso
singolo ancora valido conserva il primo identificativo al cambio profilo.

### Collaudo precommit

Mac M4 24 GiB, build dev offline a quattro job, dati sintetici e HOME
temporanea. Nessuna nuova dipendenza. Chrome in italiano, 30 progetti più
default e docs, passaggio da tutte le future alle attuali, esclusione,
ricaricamento e passaggio da Autonomo a Collaborativo. Confermato il blocco
anche su una nuova cella. [check-b1.py](scripts/check-b1.py) controlla
anche cambi di profilo dopo revoca selettiva, permessi con riavvio,
due etichette, due processi concorrenti con un solo successo, proposta
singola, modifica di una nota altrui, rifiuto della versione superata,
due versioni storiche e testo attuale, revoca a sessione aperta.
Riusciti 106 test CLI mirati, 32 MCP, 580 app, lint e build app, Ruff
e rustfmt sui file modificati. B1 9,81 s, CPU 4,19 + 1,15 s, RSS 52,1 MiB.
[check-local-import.py](scripts/check-local-import.py) 3,02 s,
CPU 1,61 + 0,47 s, RSS 60,6 MiB. RSS da time, non aggregata.
Nessuna misura distinta freddo/caldo o prova su RAM ridotta, Linux,
replica o assistenti reali. Target da 4,9 a 4,7 GiB dopo pulizia con
blocco Cargo. df -h / segnava 49 GiB liberi prima e dopo.

### Ancora aperto

Lettura continuativa anche per le scritture singole. Restano da estendere
il consenso singolo alle letture e la granularità oltre i modi disponibili,
compreso il diritto dedicato per import. Verificare identità condivise,
ripristino e replica del consumo, compatibilità con vecchie versioni,
altre vie di uscita e restrizioni oltre il percorso locale. Nessuna
cancellazione o creazione di celle in questi strumenti. B1 ancora in corso.
Collegamenti reali e distribuzione sospesi.

## B1.1 · Permessi degli assistenti locali · 17 dicembre 2026

Primo incremento sul ramo M1/M2. Prova con dati sintetici e assistenti
simulati. Collegamenti reali e distribuzione ancora sospesi.

In Permessi → Gli strumenti → Configura profilo si sceglie Consultazione
(lettura), Collaborativo (anche proposte) o Autonomo (anche scrittura).
Il registro associa la scelta alla chiave locale dello strumento. Si può
scegliere un insieme di celle, tutte le attuali o anche le future e cambiare
profilo o escludere singole celle. L'app sostituisce l'intero ambito e chiude
le richieste pendenti dello strumento. Rivedere le eccezioni a ogni nuova
configurazione. La conferma è legata al piano, alla chiave e allo stato del
registro. Le modifiche sono firmate e applicate insieme. Per modificare
solo alcune celle usare [grants profile con --on](docs/cli.md).
Il promemoria in Home usa la memoria locale del browser per origine,
ogni 90 giorni con rinvio di 7 o disattivazione. Nessuna scadenza associata.

I nuovi collegamenti guidati partono da default in lettura. Indicare le
altre celle con --cells. Proposte e hook richiedono scelte distinte.
Una configurazione fallita può lasciare un'identità inerte. Per riabilitarla
servono permessi espliciti. La riconnessione può restringere i diritti.
La disconnessione revoca prima di rimuovere la voce. Le sorgenti precedenti
vanno riautorizzate. [Import PDF](docs/mcp.md) continuativo fino a revoca
o --once per un tentativo su un nome. Le vecchie scadenze restano valide.

Per gli embedding HTTP e Ollama la sola configurazione preesistente non
basta. In config.json la chiave di primo livello
`allow_local_embedding_for_all_cells_queries_drafts_and_backlog` deve
ripetere esattamente l'indirizzo approvato `http://127.0.0.1:PORTA`.
È un'autorizzazione per tutto l'archivio, inclusi arretrati e bozze.
Rilettura prima delle chiamate del modello conservato in memoria.
I revisori OpenAI caricati da file sono disattivati. I comandi locali,
gli assistenti che ricevono il testo e i servizi sulla porta autorizzata
possono inoltrarlo. Nessun isolamento generale dei processi o della replica.

### Verifica locale

Mac M4, 24 GiB, build dev offline, quattro job, nessun modello scaricato.
Eseguire con Python 3 senza -O e percorso del binario come unico argomento
[scripts/check-b1.py](scripts/check-b1.py) e
[scripts/check-local-import.py](scripts/check-local-import.py).
Archivi e HOME temporanei, rete negata o limitata al loopback.
Verificati vecchia sessione, riavvio, errore del client, 30 celle, tre profili,
revoca selettiva, PDF nuovo, ricevuta, revoca durante la copia e zero POST
senza consenso al ricevitore sintetico. Chrome in italiano ha applicato
Autonomo escludendo docs dopo un profilo globale. Verificata anche la
revoca di default e l'assenza di accesso a una cella successiva.

Test mirati, 186 integrazione CLI (uno di latenza ignorato), 39 unitari
connect, 53 core, 3 configurazione embedding, 580 app. Lint e build app,
rustfmt e Ruff riusciti. Test del binario dev prima del commit.
B1 in 8,67 s (3,23 utente, 0,94 sistema), M1/M2 in 3,14 s (1,57 e 0,47).
RSS indicata da time rispettivamente 52,6 e 60,7 MiB, non aggregata.
Nessuna misura separata a freddo e a caldo. Prima e dopo la pulizia
df -h / indicava 54 GiB liberi, du -sh target è sceso da 4,5 a 4,1 GiB.
Rimossi eseguibili dei test e intermedi propri sotto blocco esclusivo.
Conservati binario di sviluppo, dipendenze offline e anteprime.

### Limiti prima dei collegamenti reali

- Il profilo cambia il registro. La voce MCP ha celle e operazioni statiche.
  La politica della cella può rifiutare o accettare automaticamente proposte.
  L'identità ordinaria identifica il client, non ogni bot che lo condivide.
- Mancano la modifica diretta versionata via MCP, la distinzione tra
  aggiungere e aggiornare, il consenso singolo generale, la cancellazione
  recuperabile e la creazione di celle come opzioni avanzate.
- Servono riapertura con eccezioni salvate e confronto dei diritti effettivi,
  controllo delle altre vie di uscita e collaudo con identità separate.
  Nessuna prova su Linux, hardware ridotto o con assistenti commerciali.

## M1 e M2 · Un PDF, due assistenti locali · 17 dicembre 2026

[Profilo e limiti](docs/mcp.md#collaudo-locale-m1-e-m2) · [Test macOS](scripts/check-local-import.py).
Dalla radice del repository, con binario compilato e Python 3 senza -O,
eseguire `python3 scripts/check-local-import.py /percorso/engramma`.
Il test usa HOME temporanea, due client stdio simulati e sandbox-exec
con rete negata a Engramma. Niente account, modelli o collegamenti reali.

Il proprietario abilita esplicitamente l'indicizzazione di PDF da una
cartella per una coppia strumento e cella. Serve anche read + write.
Il registro conserva quattro put_note di mcp:mittente in quarantena
con confidenza external e quattro confirm distinti di user@local-source.
Questa seconda identità indica la preautorizzazione del proprietario,
senza revisione umana del singolo file. Nella stessa transazione si
confermano solo gli ID appena creati. Nessun cambio alle regole di
replica, alla classificazione delle fonti o alle proposte. La revoca
e il commit si ordinano con BEGIN IMMEDIATE sul registro. Il blocco
sui blob coordina import e raccolta dei file non referenziati.

Misto sintetico con due nomi, un documento, un blob, tre passaggi e
due origini. Dopo cancellazione dei file e riavvio il lettore cerca
Larice e trova due note e un passaggio. Pagina 1, riquadro MCP e SVG
[0.0833, 0.1065, 0.3271, 0.1232] coincidenti in Chrome su loopback.
SHA-256 del PDF servito identico. Nessuna sentinella riservata nelle
risposte o nei log controllati. Revoche indipendenti, anche durante
la copia, rifiuto link e FIFO, ripetizioni, conflitto, ripristino di un
originale mancante con una nuova richiesta e oblio verificati.
Verify sulle cinque celle e sulla cella dopo oblio.

Mac M4 24 GiB, build dev offline senza simboli e con UI preesistente
dalla stessa base. Prove singole a carico non controllato. Script completo
3,11 s, CPU 2,04 s, picco RSS sommata 135,8 MiB. Primo scenario seguito
dall'app con Chrome 3,79 s, CPU 3,02 s e 980,3 MiB. Campionamento ogni
25 ms circa su Python e discendenti, possibili pagine condivise contate
più volte e picchi brevi persi. Nessun minimo hardware dedotto.
142 test CLI e 48 core mirati, fmt e Ruff superati. Nessuna suite
completa, Linux, prova di crash o compatibilità con client commerciali.

Prima dei collegamenti ordinari resta B1. Il diritto write nel registro
è più ampio della sola aggiunta. Le origini locali non sono ricostruite
dal log e il blob resta esterno alla transazione SQLite. Un arresto
brusco può lasciare temporanei o blob orfani. Da provare separatamente
recupero dopo crash, copie di sicurezza, replica e carico prolungato.
Nessuna scansione di cartelle, email o importazione remota.

## OCR locale · Revisione semplificata · 17 dicembre 2026

Chiusura del ciclo OCR dopo la fase 23. Seleziona tabella → disegna il
riquadro → Riconosci selezione → controlla → Conferma e salva. La scelta
del metodo usa solo i componenti locali del lettore attivo. Opzioni
avanzate mantiene i comandi manuali. [Dettagli](docs/serve.md).
Testo iniziale in caso di letture alternative, bozze separate, conferma
esplicita. Il sospetto sulle iniziali l/I evidenzia la cella. Nessuna
stima affidabile di confidenza per singolo numero.

579 test app, lint, build e compilazione CLI release offline. Dieci
percorsi in Chrome su archivi isolati con server senza uscite esterne.
Unioni con e senza Plus, Fast nativo e solo testo manuale, Prezzi ai due
margini, Bacini con iniziale sospetta e intestazioni multiple, Misto e
quattro rotazioni di Porti. Ricerca e citazioni dopo conferma. SHA-256
dei sei sintetici verificati. Su Unioni, singola prova inclusa verifica
componenti, 822/633 ms con Plus e 542/531 ms con separatori. Hardware
della [fase 23](docs/report/ocr-prices.md). Nessuna nuova stima dei
minimi, prova Linux, suite Rust o validazione su documenti privati.

## OCR locale · Prezzi in euro

[Prove e limiti](docs/report/ocr-prices.md). Su Prezzi p. 2 la griglia
facoltativa separa Cedro, Olmo e Pino e conserva 7,48, 3,69 e 5,21.
Sedici nuove proposte sui 40 ritagli, due richiedono di unire Riso
e nero. Numerata senza griglie su quattro, 395 risultati invariati.
Date brevi e importi possono avere la stessa forma.

## OCR locale · Tre voci senza valore

[Prove e limiti](docs/report/ocr-triples.md). Riscontro p. 5 propone
Alba, Duna e Onda separate. Si può unire ciascuna coppia o tutte e tre
le linee. Il testo resta preselezionato. Riscontro 10/14 e 14/14 con
revisione, Pendenze 8/14 e 10/14, Terne 28/28, Incroci 6/14 e 14/14.
Per evitare griglie sulla prosa numerata il nuovo recupero richiede
una colonna di interi nelle coppie successive. Restano fuori i decimali.

## OCR locale · Passo su righe inclinate

[Diagnosi e misure](docs/report/ocr-angles.md). Riscontro p. 3 ora
propone Lago e Verde ai due margini. Togliendo una spunta si ottiene
Lago Verde senza valore. A p. 4 Riva e Foce restano separate. La
compensazione deve migliorare ogni coppia completa e rispettare il
passo su tutta la sequenza. Riscontro da 10 a 12/14 con revisione,
8/14 direttamente disponibili. Restano i tre vuoti di p. 5.

## OCR locale · Due voci nella stessa colonna

[Diagnosi e misure](docs/report/ocr-stacked.md). Verifica p. 4 recuperata
ai due margini. Monte e Colle restano separati con valori vuoti. Per una
continuazione come Pane nero si può togliere una spunta. Sui 14 ritagli
di tabelle indipendenti, da 4 a 8 griglie esatte disponibili, 10 con
revisione. Restano quattro astensioni, due per inclinazione e due per
tre voci consecutive. Testo iniziale e conferma esplicita invariati.

## OCR locale · Passo e compensazione angolare

[Prove e misure](docs/report/ocr-offsets.md). Brevi p. 8 offre ora
una griglia da rivedere a entrambi i margini. Per associare Tram a 723
si toglie una spunta. Brevi 10/16 esatte disponibili, da 14 a 16/16
con revisione. Sui nuovi controlli 14/16 come prima, due astensioni
per vuoti nella stessa colonna. Nessuna modifica automatica.

## OCR locale · Primo vuoto e distanze brevi

[Prove e misure](docs/report/ocr-short.md). Su Distanze la griglia con
Cervo senza valore e 256 senza nome è disponibile in 14 ritagli su 14,
prima in due. Su Brevi 10/16, 14/16 con revisione. A pagina 8 restano
testo e colonne. Nessuna unione automatica nella nuova proposta.

## OCR locale · Righe parziali consecutive

[Revisione e misure](docs/report/ocr-partial.md). Le prime righe possono
avere celle vuote. Si può unire una sequenza o scegliere ogni confine.
Parziali passa da 4 a 8 griglie esatte disponibili su 12, poi 12/12
con revisione. Invariate 165 letture precedenti. Su Vuoti p. 3 a 1360
scegliere le righe Latin per tenere separati Lucca e 463.

## OCR locale · Vuoti e continuazioni

[Diagnosi e misure](docs/report/ocr-blanks.md). Conflitti 12/12 con
scelta esplicita, 151 altre letture invariate. Su Vuoti 10/12 esatte
prima di intervenire sulla struttura e 12/12 con revisione. A parità
di spaziatura la persona decide se unire. Nessun nuovo modello.

## OCR locale · Conflitti fra Plus e righe Latin

[Diagnosi e misure](docs/report/ocr-conflicts.md). Due griglie indipendenti
quando Plus e le coppie fisiche divergono. Colonne 4/4 e 16/16 associazioni
con scelta esplicita, Conflitti da 9 a 10 griglie esatte su 12, nessun
avviso sulle sei letture con vere unioni. Restano due righe incomplete
da studiare. Invariati i campi precedenti delle 141 prove.

## OCR locale · Lettura per colonne

[Scelta e misure](docs/report/ocr-columns.md). Su Bordi, sei griglie
descrittive recuperate a richiesta. Quattro prose lette nell'ordine
giusto per colonne. Colonne aggiunge quattro pagine indipendenti.
Resta una riga spezzata su «15 aprile B54» con il margine stretto.

## OCR locale · Bordi tagliati

[Diagnosi e misure](docs/report/ocr-borders.md). Il lettore suggerisce
di ampliare a mano la selezione se più linee raggiungono il limite.
Verticali pp. 1–2, a x1301 tornano sei righe esatte. A x1288 Plus
prevede a p. 2 una testa a tre colonne su un corpo a due.
Bordi aggiunge sei esempi. Restano quattro false griglie su prosa
con numeri e sei astensioni su tabelle descrittive senza chiusura.

## OCR locale · Righe mancanti ed estensioni verticali

16 dicembre 2026, da db2cba9. [Fase 12](docs/report/ocr-vertical.md).
Plus perde la riga di Roma 513, ancora presente nel testo Latin.
Gruppi e Confini 32/32 proposte, Margini conserva 276 con Como.
Testo preselezionato per le alternative basate sulle distanze.
Verticali 10/12 strutture esatte e nessuna griglia su 12 ritagli di prosa.
Due limiti col bordo destro tagliato. Porti 4/4 rotazioni e Unioni
9/9 con 35/35 valori per margine. Picco aggregato su Gruppi 1034 MiB.

## OCR locale · Margini delle selezioni

16 dicembre 2026, da 3f104b7. [Fase 11](docs/report/ocr-margins.md).
Su Gruppi e Confini p. 1 il margine superiore cambia le colonne previste
da Plus a testo invariato. Con due colonne allineate e conteggi concordi
le griglie rivedibili passano da 18 a 31 su 32 selezioni correlate.
Testo preselezionato. In Margini p. 2 un'estensione spostava 276 da Como
a Maggiore. Ora quel ritaglio mantiene il solo testo. Porti 4/4 rotazioni
e Unioni 9/9 con 35/35 valori per ciascuno dei tre margini.
Picco aggregato su Confini 1033 MiB, requisiti minimi ancora aperti.

## OCR locale · Unioni tra singole linee

16 dicembre 2026, da b1120a2. [Fase 10](docs/report/ocr-boundaries.md).
In Confini una continuazione e una voce distinta convivono nello stesso
gruppo. Con una scelta interna per pagina si ricostruiscono 3/3 tabelle,
12 valori e quattro celle vuote. Verificate correzioni, ricerca e citazioni.
Resta disponibile il testo semplice. Nessun cambio al riconoscimento.

## OCR locale · Scelte per gruppo

16 dicembre 2026, da d164a86. [Fase 9](docs/report/ocr-groups.md).
In Gruppi tre tabelle su tre richiedono scelte opposte nella stessa pagina.
Con revisione locale si conservano le celle su tre linee e i tre record
incompleti, fino alla ricerca con citazione. Un ritaglio asimmetrico
aggiuntivo su sei conserva solo il testo. Unioni e Porti invariati.

## OCR locale · Righe senza bordi

16 dicembre 2026, da 0851715. [Fase 8](docs/report/ocr-spacing.md).
Multilinea p. 3 recupera Trasporto locale, 892 e il vuoto di Verifica.
Provenienza in anteprima. Con distanze ambigue si parte dal testo e si
possono confrontare due griglie indipendenti. Turni richiede una scelta
diversa sulle due pagine a parità di distanze. Unioni 9/9 e 35/35 nei
tre margini, Porti 4/4. Nessuna modifica ai dati già indicizzati.

## OCR locale · Celle multilinea e assegnazione

16 dicembre 2026, da 099b230. [Fase 7](docs/report/ocr-multiline.md).
Unioni con Plus, 9/9 tabelle complete e 35/35 valori per ciascun margine
ideale, +40 e −16. Porti 4/4 senza riga aggiunta. Tre griglie multilinea
con bordi corrette, una variante senza bordi resta testuale. Bozze griglia
e testo selezionabili prima della conferma. Bacini richiede ancora la
correzione manuale di lodio in Iodio, ora segnalato. Solo sintetici.

## OCR locale · Gestione di SLANet_plus e revisione

16 dicembre 2026, da 6e36838. [Fase 6](docs/report/ocr-plus.md).
Installazione e riparazione esplicite, verifica e rimozione offline senza cambiare
motore. Anteprima delle unioni, proposta di intestazione e Modifica pagina per
le griglie OCR salvate. Su Unioni due griglie errate lasciano posto al testo
da rivedere. Iodio richiede ancora correzione manuale.

## OCR locale · Struttura delle tabelle

16 dicembre 2026, da 612c3b8. [Integrazione e verifiche](docs/report/ocr-structure.md).
Due percorsi facoltativi per Latin in Rust, separatori e SLANet_plus con RTen.
Celle editabili, unioni semplici, intestazioni a scelta e ricerca con citazione
del rettangolo. Fast e testo semplice restano disponibili. Pesi SLANet_plus
da predisporre localmente. Restano aperti distribuzione, qualità e minimi.

## OCR locale · Selezione di tabelle

16 dicembre 2026, da 62906bf. [Percorso, coordinate e costi](docs/report/ocr-selection.md).
Riquadro modificabile nel lettore, testo revisionabile e ricerca con citazione
sulla selezione. Fast nativo, Fast browser e Latin. La struttura delle celle
rimane separata. Nessun nuovo modello o servizio.

## OCR locale · Latin facoltativo

16 dicembre 2026, da 93f5b45. [Percorso reale, fonti e misure](docs/report/ocr-latin.md).
PP-OCRv5 in Rust con tract, pdftoppm di sistema e due modelli verificati.
Impostazioni, revisione, correzioni, ricerca e citazioni verificate offline.
Seconda lettura 957 MiB aggregati contro 903 Fast nativo, con Granite
configurato picco 2173 MiB. M4 24 GiB, nessun minimo fissato.
Rimangono selezione grafica, struttura delle tabelle e API opzionali.

## OCR locale · Componenti e risorse

16 dicembre 2026, da f6c55dd. [Installazione, prove e costi](docs/report/ocr-components.md).
Impostazioni → OCR locale. Verifica e scelta tra Fast di sistema, Fast
installabile con PDF.js e WebAssembly, oppure OCR disattivato. Installazione
e riparazione solo su richiesta. Provata rimozione conservando testi e
citazioni. Fast nativo rimane il riferimento. Minimi hardware aperti.

## OCR locale · Fast nell'app

16 dicembre 2026, da 45e1303. [Percorso, limiti e prove](docs/report/ocr-fast.md).
OCR facoltativo sulle scansioni PDF, revisione affiancata, accettazione per
pagina, correzioni protette e citazioni verificate nella build ordinaria.
Componenti locali già installati. Nessun modello o eseguibile terzo incluso.

## OCR locale · Unioni

16 dicembre 2026, da 8299a54. [Rapporto e misure](docs/report/ocr-spans.md).
260 pagine sintetiche viste. Nove nuove tabelle, selezione ideale sul testo
6 complete con Table Transformer e zero con SLANet_plus. Prova esplorativa
sull'intero rettangolo, Plus 7 complete, 34/35 valori e zero intestazioni
esatte. Heron con Plus 5 complete, 2/4 moduli scambiati. Latin 54/56
citazioni. Nessun motore scelto.

## OCR locale · Regioni e moduli

16 dicembre 2026, da 5715e2e. [Ricerca e misure](docs/report/ocr-regions.md).
250 pagine sintetiche viste. Nelle dieci nuove, Latin recupera 57/57
citazioni. Localizzatore 3/9 tabelle complete, 22/32 valori associati,
griglie in tutti e quattro i moduli. Selezione ideale simulata 4/9,
27/32 e zero moduli. Nessuna modifica all'estrazione ordinaria.

## OCR locale · Struttura delle tabelle

16 dicembre 2026, da 4821608. [Confronto, ricerca e limiti](docs/report/ocr-tables.md).
Quattro pagine note per sviluppo e dieci nuove Matrici. A parità di lettura
Latin, nelle otto tabelle nuove le righe associano 22/36 valori, i separatori
24 e Table Transformer 36. Tabelle complete 2, 4 e 5. Moduli scambiati per
tabelle 0, 1 e 2 su due. Il modello non distingue i moduli e i separatori
recuperano l'unione. RTen e ORT danno la stessa struttura ma coordinate
diverse. Fast resta il riferimento per i consumi. Nessun automatismo.

Nell'app di prova aprire Documenti → Confronto motori OCR → Matrici →
Latin · separatori → Menta e controllare il prezzo 32,81. A p. 10 confrontare
il modulo con l'originale. Nessuna modifica all'estrazione ordinaria.

## OCR locale · Geometria DB in Rust

16 dicembre 2026, da edcb401. [Ricerca, prove e risorse](docs/report/ocr-db.md).
Rust riproduce 484/486 riquadri del diretto Python, gli altri due entro
un pixel. Sulle 218 pagine note restano 218/242 citazioni. Il riallineamento
delle righe recupera una tabella nota e due oblique nelle 12 nuove pagine
Griglie, senza cambiare i ritagli. In totale 17/23 tabelle, 250/289 celle,
240/264 citazioni, otto errori numerici silenziosi e sei revisioni.
La tabella di due colonne resta interpretata come coppie chiave-valore.

In Documenti → Confronto motori OCR scegliere Griglie p. 2 → Rust · righe
allineate → Rovere. Confrontare anche Prova p. 11 → Bronzo. Il laboratorio
mostra una proposta locale datata e mantiene il simulatore manuale. Fast
resta il riferimento per i consumi. Nessun minimo stabilito, motore
applicato o invio. Estrazione e correzioni ordinarie invariate.

## OCR locale · Ritagli prospettici e tabelle

16 dicembre 2026, da be2ece3. [Ricerca, geometria e misure](docs/report/ocr-crops.md).
218 pagine, comprese 12 nuove. Su 486 ritagli Rust mantiene le 218/242
citazioni di Latin. Cinque trascrizioni diverse, tutte sui negativi.
Tiny selettivo recupera Gesso e Ferro ma introduce anche un errore
numerico sulla prospettiva. 19 revisioni contro 7, sequenze corrette
invariate. L'espansione DB diretta porta da 11 a 13 tabelle su 19.
Le due in più sono rotazioni della stessa fattura. Nessuna scelta definitiva.

In Documenti → Confronto motori OCR provare il simulatore di memoria,
Collaudo p. 11 → Gesso e Prova p. 11 → Ferro. Nel replay confrontare
Base Rust e DB. Originali, estrazione e correzioni ordinarie invariati.
Nessun invio, nessun minimo hardware stabilito.

## OCR locale · Tiny e Latin

16 dicembre 2026, da 186da8d. [Regressione, ibrido, Rust e misure con visore](docs/report/ocr-hybrid.md).
Le due citazioni perse dipendono dalle scale di detection e ritaglio.
In Documenti → Confronto motori OCR scegliere Collaudo p. 11, Tiny → Latin,
Gesso. Verificare anche Riserva p. 11, Faggio. Su 206 pagine l'ibrido
recupera più tabelle di Latin (14 contro 11) ma perde cinque citazioni
e lascia passare due errori numerici in più. Nessun motore scelto.
Solo laboratorio, estrazione e correzioni invariate.

## OCR locale · Runtime e ritagli

16 dicembre 2026, da 8754f82. [Ricerca aggiornata, API facoltative e prove](docs/report/ocr-runtime.md).
Solo laboratorio. Sei configurazioni su 194 pagine ciascuna. A geometria
comune tract e ORT coincidono per entrambi i modelli su testo, passaggi,
decisioni e query citate. Picco worker Tiny 243 contro 318 MiB e Latin
272 contro 382. Fast rimane il più leggero. Nessun requisito minimo fissato.

In Documenti → Confronto motori OCR → Collaudo → p. 11 aprire Gesso.
Tiny recupera la quantità che il detector v5 perde. Latin trova comunque
16/16 citazioni nel collaudo. Sulle 182 pagine note scende da 167 a 165
con entrambe le implementazioni. Provare separatamente preprocessing,
batch e abbinamento Tiny con Latin prima di scegliere. Nessun invio remoto,
nessuna modifica all'estrazione o alle correzioni.

## OCR locale · Confronto tra motori

16 dicembre 2026, da 8e5a6a3. [Ricerca, misure, limiti e riproduzione](docs/report/ocr-engines.md).
Solo laboratorio. In Documenti scegliere campione e pagina, aprire originale,
copia o citazione. Risultati statici. Nessun cambiamento a import, correzioni
o rielaborazione. Archivi separati, blob e passaggi originali verificati.

Sulle stesse 182 pagine per 8 configurazioni, PP-OCRv5 Latin 960 ottiene
167/188 citazioni e Medium 960 166. Sui 16 positivi nuovi entrambi danno
15 testi esatti, Small 14, Tiny 960 11 e i tre Tesseract 8 ciascuno.
Medium e Small centrano 11/13 tabelle intere ma confondono O e zero
in NUVOLA742 già sulla prima fattura. Sulla ricevuta fotografata simulata
Tiny 960 ritrova Vaso e legge 36,90 per Piatto dove Fast produce 0,99.
Tesseract Best e standard correggono il 736132 di Fast su Verifica-2 p. 4.
Con la simulazione comune Best e standard lasciano passare 4 pagine con
numeri errati contro 8 di v5 Latin e 10 di Medium. Nessuna confidenza
calibrata. Non usare il numero di revisioni da solo per decidere.

Fast ha il picco OCR più basso (142 MiB). Ridurre la detection Tiny
porta il picco da 879 a 320 MiB. La prova separata fino alla citazione
con interruzione a 512 MiB ferma Tiny base e Medium. Su una fattura
tract-onnx esegue i sei grafi v6 con forme fisse e scarto massimo
inferiore a 0,00028 rispetto a ORT. Restano da misurare la pipeline Rust
e la distribuzione. Nessuna scelta definitiva.

Proposta per la prossima fase, confrontare v5 Latin e Tiny 960 con
Fast e Best su nuovi impaginati e scatti reali autorizzati. Provare
il riuso di tract end-to-end con ritagli dinamici, dizionari e coordinate.
Misurare a carico controllato, prima di combinare i motori o cambiare soglie.

## OCR locale · Degradazione progressiva

16 dicembre 2026, da cad94bb. Su macOS eseguire
`fnm exec --using=24 scripts/ocr-lab.sh progressiva`. Il comando senza
argomenti conserva il laboratorio precedente. HOME e archivio nuovi,
rete negata durante generazione, OCR, indicizzazione e ricerca. Solo per
il browser si avvia il server locale. In Documenti scegliere campione e
fattore. Il livello apre la scansione, il testo apre la copia TSV e la
citazione porta al passaggio. Misure statiche, non rielaborare le copie.
Per ripetere i conteggi usare
`python3 -B crates/engramma-docs/tests/ocr/progressiva.py < target/lab.XXXXXX/results.json`.

### Protocollo

Otto PDF con 17 pagine ciascuno, base contata una volta. Sviluppo con
Glicine, 582904, Porto 318 e granito. Verifica separata con Quercia,
736152, Faro 926 e rosa. Griglia, strategia e regole identiche fissate
prima di leggere i risultati. La separazione riguarda i contenuti di
questa prova. Rosa e granito erano già noti dal laboratorio precedente.
Le pagine sono varianti correlate, con un solo font Menlo a 38 px e
una sola posizione. Non stimano la frequenza degli errori su dati reali.

Raster in grigio 1500 × 2100, JPEG qualità 95. Ogni volta si riparte
dalla sorgente e si varia un solo fattore. Riduzione al 50/25/15/8%
per lato e ritorno alla dimensione iniziale, sfocatura gaussiana σ
1/2/4/6 px, contrasto residuo nominale 30/10/3/1% miscelando bianco,
qualità JPEG 60/25/10/2. Rendering comune con pdftoppm. Tesseract ita+eng,
PSM 6 poi auto-level e unsharp 0x4+3+0 con PSM 7, scelto per le righe
singole. Nessuna stima di orientamento. Due copie per serie, anche per
risultati vuoti o errati. Nessun aggiornamento del lettore ordinario.

### Proposta senza riferimento

Con testo al primo tentativo vale la decisione iniziale. Mantenere se
almeno un token con lettere o cifre ha confidenza ≥ 70 e altezza ≤ 10%
della pagina, rivedere se almeno un criterio è soddisfatto, altrimenti
astenersi. Solo dopo un vuoto riprovare e inviare ogni nuovo testo in
revisione. Due vuoti comportano astensione. Si forza comunque il secondo
tentativo per misurare il rischio di sostituzione. Le soglie restano
sperimentali. La simulazione non filtra l'indice del laboratorio.

### Misure con riferimento

Esattezza sensibile a maiuscole e cifre, con parole TSV unite da uno
spazio. Recupero se solo il secondo è esatto, peggioramento se solo
il primo è esatto. FP e FN di presenza sono rispettivamente negativi
mantenuti e positivi scartati. Revisioni separate. Anche un positivo
mantenuto può contenere errori. Ricerca testuale dell'intera stringa
attesa tra i primi 50 risultati con documento, pagina e sottostringa
nel corpo del passaggio, ignorando le maiuscole. Nessuna query sui
negativi, per i quali si conta qualsiasi testo grezzo.

Primo tentativo, letture esatte su tre per livello. Base 3/3 in entrambi.

| Fattore da L1 a L4 | Sviluppo | Verifica |
|---|---|---|
| Risoluzione | 3, 3, 2, 0 | 3, 3, 1, 0 |
| Sfocatura | 3, 3, 2, 0 | 3, 3, 1, 0 |
| Contrasto | 3, 3, 3, 3 | 3, 3, 3, 3 |
| Qualità JPEG | 3, 3, 3, 3 | 3, 3, 3, 3 |

Nessun limite trovato per contrasto o JPEG isolati entro la griglia.
Per le altre due serie tutti i positivi sono esatti fino al 25% o σ 2,
nessuno all'8% o σ 6. Non sono soglie operative.

Con σ 6 Glicine ricompare dopo il vuoto, mentre Quercia passa da COZZA
a Quercia. Solo il primo caso attiverebbe il tentativo aggiuntivo.
Con σ 4 si recuperano 582904, 736152 e Faro 926 dopo il vuoto. Al 15%
invece Porto 318 diventa Porto 335 e 736152 viene letto due volte
come 736132 con confidenze 89,0 e 90,7. L'accordo tra tentativi non
protegge da questo errore. Il secondo perde anche 736152 a contrasto
1% e aggiunge un punto a Faro con contrasto 3% o JPEG 2.

| Conteggio | Sviluppo | Verifica |
|---|---:|---:|
| Esatti primo → secondo su 51 | 43 → 43 | 41 → 41 |
| Recuperati / peggiorati forzando | 2 / 2 | 3 / 3 |
| Recuperati tra gli 8 primi vuoti | 2 | 2 |
| Negativi rumorosi primo → secondo su 17 (nuovi) | 16 → 4 (1) | 17 → 1 (0) |
| FP / FN di presenza | 6 / 3 | 1 / 4 |
| Revisioni positive / negative | 6 / 11 | 5 / 15 |
| Errori tra i positivi mantenuti | 0/42 | 1/42 |

I falsi positivi derivano dal primo passaggio, compresa la rosa a
σ 4. Il nuovo rumore del secondo sul granito va in revisione. Queste
varianti usano JPEG 95 e rendering propri, quindi anche la base può
differire dai controlli precedenti.

| Mediana ms / massimo MiB per processo | Sviluppo | Verifica |
|---|---:|---:|
| Rendering | 203,5 / 31,7 | 509,5 / 31,7 |
| Primo | 277 / 103,5 | 844 / 107 |
| Secondo con trasformazione | 1197,5 / 209,6 | 2770,5 / 161,8 |

Una misura per pagina, tre pagine in parallelo e altri test e build in
corso. Le differenze di tempo tra gruppi risentono del carico. RSS
massimo del singolo processo, esclusi import, ricerca e interfaccia.

Tutte e sole le trascrizioni esatte hanno restituito una citazione
verificata, 43/51 per ciascun tentativo in sviluppo e 41/51 per ciascuno
in verifica. I passaggi cambiano tra i tentativi. I risultati non
giustificano una sostituzione automatica. Prima di ampliare il criterio
di recupero servono nuovi controlli indipendenti. Restano aperti scatti
reali, deduplicazione dei livelli parziali, motore e distribuzione.

## OCR locale · Secondo tentativo

16 dicembre 2026, da 4f5d0cc. Laboratorio isolato su macOS con Tesseract
5.5.2 ita+eng. In Documenti scegliere sbiadita.pdf o numeri-degradati.pdf,
poi Secondo tentativo. Espandere una variante per vedere il grezzo,
la proposta, i passaggi e le citazioni. Ogni prova ha una copia TSV-R1
… TSV-R4 distinta anche se produce rumore. Misure statiche, non rielaborare
le copie. L’estrazione ordinaria e le correzioni rimangono invariate.

### Senza riferimento

Riprovare solo se il primo TSV è vuoto. Se anche il secondo è vuoto,
astenersi. Se appare testo, proporre revisione senza accettarlo in automatico.
Sulle pagine già lette conservare la proposta iniziale, compresa la revisione
della rosa. Le prove forzate misurano il rischio di sostituire quel testo.
Nessun voto tra varianti. Punteggio e altezza restano segnali sperimentali.

### Con riferimento

13 controlli sintetici, quattro tentativi ciascuno, 52 copie.
Il conteggio iniziale di 26 pagine distinte non cambia. Riutilizziamo
il rendering orientato. Tempi aggiuntivi per pagina (mediana su 13)
e massimo RSS per singolo processo, inclusa la trasformazione, esclusi
import, ricerca e interfaccia. Una sola esecuzione per variante.

| Variante | Larice | 407215 | Negativi rumorosi (nuovi) | Brevi pulite esatte | ms | MiB |
|---|---|---|---:|---:|---:|---:|
| Riga PSM 7 | de hie | or | 3/6 (2) | 5/5 | 310 | 103,9 |
| Contrasto PSM 6 | vuoto | vuoto | 3/6 (0) | 5/5 | 490 | 137,6 |
| 2× PSM 6 | sar io | vuoto | 3/6 (0) | 4/5 | 1792 | 594,6 |
| Contrasto e nitidezza PSM 7 | Stor fp | ij 4 | 3/6 (2) | 5/5 | 1334 | 161,8 |

TSV identici in due esecuzioni. Costi del secondo ciclo, con altri test
in parallelo durante parte della prova. Valori indicativi.

- Rumore = qualunque testo, simboli inclusi. Nuovo = su bianca, diagramma
  o foglio sporco, prima vuoti. PSM 7 inventa un trattino e un uguale su
  bianca e sporco, con e senza filtro. Diagramma sempre vuoto.
- Nessun recupero esatto. Con la regola prudente zero falsi positivi
  accettati e due mancate trascrizioni su due. Distinguere le astensioni
  dalle revisioni. Su 26 pagine, applicando la sola riga singola ai cinque
  vuoti, avremmo 17 mantenute, 8 revisioni, una astensione negativa e zero
  astensioni positive, ma nessuna nuova lettura corretta. Col contrasto
  restano le due astensioni positive, con l’ingrandimento una.
- Usando invece le vecchie soglie su ogni prova forzata, il granito
  ingrandito passerebbe grazie a «if» (76,1). Anche il 7 pulito diventa
  «Li» (93,4). Con nitidezza il solo «4» (94,2) fa passare «ij 4».
  Una parola plausibile non garantisce né presenza né fedeltà del testo.
- Ricerca testuale verificata per documento e pagina, non solo per
  termine. Larice e 407215 trovano le copie pulite, mai quelle degradate.
  «hie» e «ij» portano a passaggi errati di pagina 1. Il secondo è
  strutturato come «ij: 4». «or» da solo viene escluso dalla ricerca
  perché privo di termini utilizzabili. Nessuna citazione non implica
  assenza di testo. I link riguardano solo le query provate.

Ripetere con `fnm exec --using=24 scripts/ocr-lab.sh` e poi
`python3 -B crates/engramma-docs/tests/ocr/recupero.py < LAB/results.json`
sostituendo LAB con la directory stampata. Opzioni esatte in recupero.py.
Non abilitare il recupero automatico sulla base di questi dati. Prossima
prova proposta, variare gradualmente sfocatura, risoluzione e contrasto
su testi nuovi e misurare quando la seconda lettura è utile. Restano
fotografie reali, livelli parziali, motore e distribuzione.

## OCR locale · Quando astenersi

16 dicembre 2026, da 8ca5aab. **Un TSV vuoto non distingue una pagina
bianca da una scansione illeggibile.** Nessun filtro attivato. In Documenti
scegliere foto.pdf, poi rosa-dettaglio.pdf, cifra.pdf, grande.pdf e
sbiadita.pdf. La proposta riguarda solo l’OCR. Testo grezzo, riquadri,
originale e passaggi rimangono consultabili anche quando propone di astenersi.

### Senza riferimento

Per ogni occorrenza TSV con almeno una lettera o cifra, dopo la rotazione,
consideriamo punteggio parola ≥ 70 e altezza ≤ 10% della pagina. Basta un
riquadro che soddisfi entrambi per proporre di mantenere la pagina. Se
compare almeno un segnale ma mai insieme all’altro, revisione manuale.
Altrimenti astensione. Parametri esplorativi, nessuna calibrazione.
Simboli isolati esclusi dal calcolo, anche se potenzialmente utili.
Una parola convincente può far passare il rumore del resto della pagina.

### Con riferimento

25 originali, 29 pagine, 26 sottoposte a OCR. Per il TSV contiamo una
sola volta ogni pagina anche quando ripetiamo il PDF in modalità automatica.
Positivo significa pagina con testo, indipendentemente dal CER.

| Atteso | Mantieni | Revisione | Astensione |
|---|---:|---:|---:|
| Senza testo | 0 | 3 | 3 |
| Testo breve | 4 | 1 | 2 |
| Fatture e ricevute | 13 | 0 | 0 |

- La rosa produce anche simboli sopra 79 ma il massimo alfanumerico è
  43,1. Nel ritaglio la t spuria arriva a 73,7 e occupa il 47,8% in altezza.
  Entrambe e il granito richiedono revisione. Bianca raster, foglio sporco
  e diagramma non producono testo.
- Passano Larice, Saldo pagato, 407215 e 7. Il 42 corretto ha punteggio
  91 ma altezza 14,86%, quindi va in revisione. Larice sbiadito e 407215
  degradato sfuggono già al motore. La fattura degradata passa.
- Solo punteggio accetterebbe 18/20 positive e 1/6 negative. Solo altezza
  17/20 e 3/6. Insieme, zero falsi positivi accettati e due falsi negativi
  per astensione, quattro revisioni separate. Scartare anche i dubbi
  perderebbe una terza positiva. Nessuna trascrizione corretta scartata
  dalle sole astensioni. Gli errori contabili già noti restano.
- Campione sintetico con risorse ImageMagick, due viste della stessa rosa.
  Nessuna stima su scatti reali. Motore e distribuzione ancora aperti.

Ripetere su macOS con `fnm exec --using=24 scripts/ocr-lab.sh` (prerequisiti
sotto). Nella directory del repository, sostituire LAB con il percorso
stampato e usare `python3 crates/engramma-docs/tests/ocr/astensione.py < LAB/results.json`.
Misure statiche con rete negata, verifica dei blob e dei testi originali.
Nessuna modifica ai PDF digitali, alle correzioni o alla ricerca ordinaria.
Prossima prova proposta, recuperare le due scansioni vuote e misurare
quanto rumore ricompare sui negativi. Restano scatti reali e livelli parziali.

## OCR locale · Errori silenziosi

16 dicembre 2026, da cc55d07. Ripetere con il comando e i prerequisiti
della sezione successiva. In Documenti scegliere ricevuta-foto.pdf,
Blocco unico, TSV diretto. Apri tabella e Apri totale portano ai passaggi
del primo import. Nessuna correzione automatica. Per una riga persa
non esiste un passaggio da evidenziare, confrontare con l’originale.

### Senza valori attesi

Sui passaggi PDF e TSV delle pagine contabili, una tabella Markdown
con una delle due intestazioni note, quantità intere positive, denaro
con virgola e due decimali, nessun altro addebito o sconto. Calcoli in
centesimi. Se struttura, importi o totale non sono leggibili non si
confronta una somma parziale. Un totale coerente non prova completezza.
Solo TSV, punteggio parola sotto 70 su 100 nei campi numerici quando il
token è univoco nella pagina OCR. Soglia esplorativa scelta dopo aver
visto i casi, senza calibrazione. Non è la confidenza di orientamento.

### Riscontro sui valori noti

14 originali sintetici, 18 pagine. 13 pagine contabili distinte,
senza ricontare il TSV quando cambia la modalità PDF.

| Caso TSV | Segnale senza riferimento | Riscontro con riferimento |
|---|---|---|
| 8 pagine senza errori nelle verifiche dei valori attesi | 0 falsi allarmi | 7 fatture e ricevuta pulita |
| Ricevuta con livello | Nessun allarme numerico | Codice duplicato |
| Foto simulata | 18 × 2,05 = 36,90 contro 0,99 (punteggio 0), somma 39,99 contro 158,50 | Manca Vaso, Piatto errato |
| Obliqua | Intestazione e totale illeggibili | Tazza presa come intestazione |
| Capovolta | Matita 4, punteggio 48,2 | Quantità 1 |
| Fattura con livello | Quaderno È, formato e punteggio 65,4 | Quantità 2 |

Il PDF intermedio a blocco unico sulla foto ha cinque colonne e Piatto
fuori tabella. Segnalata la struttura, nessun prodotto calcolato.
Ricevuta pulita senza avvisi aritmetici anche nel PDF, benché l’ordine
dei campi sia sbagliato. Nelle due fatture errate la somma resta 13,90.
Senza prezzi unitari un intero plausibile ad alta confidenza sfugge.
Una parola corretta con punteggio basso può generare un falso allarme.
Test sintetici anche per queste eventualità. Campione piccolo con
trasformazioni delle stesse due pagine, nessuna stima su documenti reali.

Laboratorio macOS isolato con rete negata durante la misura, originali
ricontrollati. Nessun cambio al lettore ordinario o alle modifiche manuali.
Prossima prova proposta, astensione su immagini senza testo con controlli
positivi a testo scarso. Restano scatti reali, livelli parziali, motore
e distribuzione da valutare.

## OCR locale · Secondo formato, ricevuta

16 dicembre 2026, da 6e1e2a3. **La ricerca del totale riesce anche
quando manca una riga intera.** Motore e distribuzione ancora aperti.

Ripetere su macOS con `fnm exec --using=24 scripts/ocr-lab.sh` e i
prerequisiti del laboratorio sotto, inclusi Arial e configurazione tsv.
Test veloci con `python3 -B -m unittest discover -s crates/engramma-docs/tests/ocr`.
In Documenti scegliere ricevuta.pdf e aprire Vaso nella colonna TSV.
Poi confrontare ricevuta-foto.pdf, ricevuta-obliqua.pdf e ricevuta-livello.pdf.
Misure e link statici al primo import. Non rielaborare le copie di prova.

14 originali sintetici, 18 pagine, 15 sottoposte a OCR e altre 7 prove
PDF automatiche. Aggiunta una ricevuta Arial con quattro campi e tabella
di 16 celle, tre articoli con quantità, prezzi unitari e importi.
Due simulazioni da una sola pagina con prospettiva, gradiente di luce,
riduzione, sfocatura e JPEG. Mancano scatti reali. Livello invisibile
con codice ripetuto e metadato esclusivo. OCR forzato solo nel laboratorio.

CER sul grezzo visibile. Sui passaggi, coppie etichetta e valore adiacenti
anche tra blocchi, ordine delle otto etichette, celle per posizione,
righe attese se la struttura salta. Le presenze numeriche contano valori
esatti trovati una sola volta, indipendentemente dalla riga. Ricerca
testuale nei primi 50 risultati con documento, pagina primaria e ora
anche sottostringa nel corpo del passaggio, ignorando maiuscole e relazioni.
Sei prove per ricevuta (LAGUNA583, 17/09/2026, Borea, Vaso, Piatto, 158,50)
più Olmo per il livello invisibile.

| Blocco unico | CER entrambi | Citazioni PDF / TSV | Quantità esatte | Prezzi e importi di riga esatti |
|---|---|---|---|---|
| Pulita | 0% | 6 / 6 | 3 su 3 | 6 su 6 |
| Foto simulata | 14,7% | 5 / 5 | 2 su 3 | 3 su 6 |
| Obliqua | 48,7% | 2 / 3 | 1 su 3 | 0 su 6 |
| Livello | 0% | 6 / 7 incluso Olmo | 3 su 3 | 6 su 6 |

Sulla pulita, entrambi recuperano le 16 celle. Nel PDF le prime tre
etichette precedono tutti i valori. Il TSV conserva le quattro coppie
e l'ordine. Sulla prima foto manca Vaso, Piatto vale 0,99 invece di
36,90 ma il totale resta 158,50. Sull'obliqua il TSV scambia Tazza
per l'intestazione e la data resta cercabile senza l'etichetta Data.
PDF automatico sulle due foto con CER 96% e 100%. Livello parziale
classificato digitale. PDF perde Olmo, TSV lo conserva duplicando
Ricevuta e LAGUNA583. Bianco raster vuoto, rosa ancora con testo spurio
in blocco unico. Nessun filtro introdotto.

Riquadri TSV sulla pulita, 24 parole. Stesso metodo sui pixel della
fattura con finestre indipendenti per le colonne in carattere proporzionale.
IoU media 97,2%, minima 69%. Sulle foto solo sovrapposizione visiva.
L'evidenziazione nel lettore riguarda il passaggio, anche l'intera tabella.

Quattro ricevute PSM 6 su macOS con rete negata e modelli locali.
Rendering 632–1295 ms, PDF 566–1397 ms e 91,9–94,7 MiB, TSV con OSD
574–956 ms e 126,3–131,1 MiB. Picco per processo, esclusi import e
ricerca. Singolo giro con carico variabile, anche compilazioni in parallelo.
Nessuna conclusione sulla velocità relativa. Byte e testi degli originali
ricontrollati. Nessun cambio a import normale, correzioni o rielaborazione.

Prossima prova proposta nel laboratorio, rilevare incoerenze aritmetiche
e righe perse senza correggere automaticamente. Controllare anche le due
quantità errate della fattura, dove manca il prezzo unitario. Restano
aperti scatti reali, astensione e fusione dei livelli parziali.

## OCR locale · Parole TSV e orientamento

16 dicembre 2026, da 34f292a. **Il TSV merita un secondo campione.**
Risolve la frammentazione sulla ruotata. Restano errori di quantità,
testo spurio e dubbi sui livelli incompleti. Motore e distribuzione aperti.

Ripetere come nella sezione precedente sul laboratorio, aggiungendo la
configurazione Tesseract tsv. Test geometrici veloci con
`python3 -B crates/engramma-docs/tests/ocr/test_diretto.py`.
In Documenti scegliere ruotata.pdf, Automatica. Confrontare i due testi
grezzi e i passaggi, aprire NUVOLA742. Provare anche misto pp. 4–5.
La modalità selezionata riguarda solo il PDF. Il TSV è lo stesso nelle
due righe dello stesso caso. I risultati si riferiscono al primo import.

### Esperimento

10 originali sintetici, 14 pagine, 11 con OCR, altre 5 prove PDF PSM 1.
Stesso rendering Poppler, 2100 px. TSV da Tesseract ita+eng PSM 6 dopo
OSD separato e rotazione oraria ImageMagick, 0° se mancano caratteri.
Nessuna soglia OSD, confidenza appena 0,11 sulla degradata. Niente
rettifica della prospettiva. Ordine TSV per blocco, paragrafo e riga.
Euristiche per questa fattura, spazi oltre il 4% della larghezza, coppie
come campi, almeno tre righe con tre o più colonne allineate come tabella.

Solo il binario di test importa le bozze TSV in copie con un commento PDF
finale per distinguerne l'hash. Il testo OCR vive nell'indice, senza PDF
intermedio. Passaggio per campo, tabella o blocco, senza unire pagine.
Il confronto misura insieme orientamento, estrazione e segmentazione.
La diagnosi di scansione nel visore resta quella dell'originale. Rielabora
sulla copia rileggerebbe il PDF senza TSV. Non usare per dati reali.
Verificati byte dei blob e testi degli originali. Nessun cambiamento
all'import ordinario, alla rielaborazione, alle correzioni o al lettore PDF.

### Risultati

CER e quattro ricerche come sotto. Verificati id e pagina primaria in
ricerca testuale. I link aprono direttamente il passaggio trovato.

| Fattura | PDF intermedio | TSV diretto |
|---|---|---|
| Pulita, degradata, misto pp. 2 e 4 | PSM 6 CER 0%, 4/4 | CER 0%, 4/4 |
| 90° e 270° | PSM 1 CER 0%, 0/4 | CER 0%, 4/4 |
| 180° | PSM 1 CER 0,8%, 0/4 | CER 0,8%, 4/4, Matita 4 anziché 1 |
| Prospettiva | PSM 6 CER 0,8%, 1/4 | CER 0,8%, 4/4, cliente minuscolo |
| Livello incompleto | PSM 6 CER 0,8%, 4/4, perso Cedro | CER 0,8%, 4/4 e Cedro, Quaderno È anziché 2 |

Su nove varianti TSV, tre campi e tabella in ordine. 79/81 celle esatte
incluse intestazioni, importi e totale corretti. Un solo formato ripetuto.
La foto della rosa produce rumore con PSM 6 anche via TSV, PSM 1 vuoto.
Bianca raster vuota. Nessuna fotografia reale di un documento.
Livello classificato digitale, OCR forzato solo sul campione. Testo nativo
aggiunto prima del TSV, possibili duplicati in altri casi. Nel misto
Larice resta a p. 1, p. 3 vuota, 13,90 e piè di pagina 4 separati da
Prezzo e 23,00 a p. 5. Verificate le due citazioni nell'app.

Riquadri normalizzati riportati alla pagina originale con rotazione
inversa. Per 17 parole a ciascuno dei quattro angoli, intersezione su
unione fra rettangolo TSV e limiti dei pixel scuri nella cella nota
del sintetico (soglia 50%). Medie a 0/90/180/270° rispettivamente 99,9%,
98,8%, 99,3%, 98,7%, minimo 92,8%. Il laboratorio mostra le parole.
Il lettore evidenzia il campo o la tabella completa, verificato sul
codice ruotato. Nessuna misura geometrica sulla prospettiva.

### Costi e limiti

Come sotto, rete negata con sandbox-exec e modelli locali, HOME nuova.
Browser separato in loopback. TSV 329–698 ms e 119–173 MiB includendo
OSD, eventuale rotazione e riconoscimento, somma tempi e massimo RSS
dei singoli processi. PDF PSM 6 397–1455 ms e 88–106 MiB, PSM 1 246–349 ms
e 167–170 MiB. Rendering, parser Python, import e ricerca esclusi.
Altri test attivi durante parte della prova. Secondo archivio con stessi
esiti TSV, 308–717 ms. Nessuna conclusione di velocità o memoria totale.

Prossima prova proposta su formati diversi e fotografie di documenti
con verità di riferimento, verificando quantità, astensione su immagini
senza testo e duplicati sui livelli parziali prima di scegliere il motore.

## OCR locale · Laboratorio Tesseract

16 dicembre 2026, da f300639. **Tenere aperta la scelta del motore.**
La prova separa gli errori di riconoscimento dalla perdita di struttura
quando il lettore rilegge un PDF con testo invisibile. Nessuna modifica
all’import normale, alla rielaborazione o alle correzioni.

### Ripetere su macOS

Con Node 24, dipendenze app installate e cache Cargo pronta, eseguire
`scripts/ocr-lab.sh` da solo (ricompila app/dist e CLI, poi ripristina
la build normale). Richiede Python 3, ImageMagick 7, Poppler, Tesseract
con ita, eng, osd e configurazioni txt/pdf. Usare il comando serve stampato
e aprire Documenti. Solo la build di prova contiene VITE_OCR_LAB, con i
risultati statici di target/lab.*/results.json. Scegliere pagina e modalità,
aprire originale o copia. Cercare NUVOLA742 in memoria. I link e le misure
si riferiscono all’archivio iniziale, anche dopo modifiche nel lettore.

HOME nuova, aggiornamenti ed embedding disattivati. sandbox-exec nega la
rete a generazione, OCR, CLI, import e ricerca, inclusi i processi figli.
Modelli già presenti, nessun download. Browser verificato separatamente
su loopback. Non è un test di installazione su Mac pulito. Solo esempi
controllati, timeout di 30 s per comando, nessun limite rigido di memoria
o isolamento dei file. Non usare questo script con documenti esterni.

### Risultati

8 PDF, 12 pagine, 8 candidate e 3 ripetizioni in modalità automatica.
Poppler a 2100 px sul lato lungo. Tesseract 5.5.2 ita+eng. CER calcolato
con distanza di Levenshtein sul testo grezzo, spazi normalizzati, maiuscole
significative. Le inserzioni possono portarlo oltre il 100%. Quattro query
testuali con k=50, controllo dell’id documento e della pagina primaria
citata per NUVOLA742, Ginestra, Quaderno e 13,90. Non misura il ranking.

| Caso | Blocco unico (PSM 6) | Automatico con orientamento (PSM 1) |
|---|---|---|
| Pulita, misto pp. 2 e 4, degradata | CER 0%, 4/4 su ognuna | — |
| Prospettiva simulata | 0,8%, solo 13,90 | 52,4%, solo Quaderno |
| Ruotata di 90° | 221%, 0/4 | 0%, 0/4, lettere separate al rientro |
| Foto senza testo (rosa di ImageMagick ingrandita) | Testo spurio | Vuota |
| Bianca raster | Vuota | — |

Quattro occorrenze della stessa fattura restituiscono le due righe
Quaderno 2 12,40 e Matita 1 1,50 come tabella e il totale 13,90.
Cliente e Codice sono separati dai valori, zero campi strutturati.
Un solo formato, degrado simulato con riduzione, sfocatura e JPEG.
Il controllo fotografico è una miniatura, serve un campione più vario.

Nel misto vengono sostituite solo 2 e 4 nella copia. Larice resta a p. 1,
la 3 bianca è esclusa, 23,00 resta a p. 5. Cambiano i confini dei passaggi
nella copia. Larice si unisce al titolo successivo e 13,90 cita pp. 4–5
con «4 Prezzo». Il livello invisibile incompleto Cedro è classificato
digitale e resta ricercabile, ma nasconde la necessità di OCR. Confrontati
byte dei blob e testi degli originali prima e dopo.

### Costi e distribuzione

Mac Apple Silicon, singola esecuzione per caso, processi sequenziali,
tempo reale e picco RSS da /usr/bin/time -l, inclusi avvio e scrittura
TXT/PDF. Nella prova mostrata in app PSM 6 impiega 207–527 ms e 88–104 MiB,
PSM 1 254–347 ms e 156–169 MiB su tre casi diversi. Rendering separato
150–1334 ms e 32–42 MiB. Esclusi import e ricerca. Cache OS non svuotate.
Ripetizione a HOME vuota con stessi esiti testuali. PSM 6 186–881 ms,
PSM 1 523–732 ms, picco 171 MiB, rendering fino a 2242 ms. Campione
insufficiente per una stima stabile.

Installazione Homebrew locale, ingombri su disco arrotondati. Tesseract
33 MiB (LICENSE Apache 2.0), Poppler 26.02 32 MiB (COPYING GPL v2),
tesseract-lang 654 MiB. File ita 2,6 MiB, eng 3,9 MiB, osd 10 MiB.
Non sommare ai pacchetti che già li contengono. Librerie transitive escluse.
ImageMagick serve per i campioni. Prima di distribuire verificare licenze
di modelli e dipendenze, firma, dimensioni e alternativa per il rendering.
Nessuno di questi pacchetti è aggiunto all’app.

Prossima prova proposta con parole e coordinate TSV, rotazione esplicita
e confronto delle citazioni con il PDF intermedio, soprattutto su ruotata
e prospettiva. Mantenere separati i risultati fino alla scelta di Fabio.

## OCR locale · Riconoscimento delle pagine PDF

16 dicembre 2026, base f8412ad. Il lettore pdf-text@5 misura la copertura
delle immagini raster durante la lettura dei glifi. Una griglia 16×16 conta
ogni punto una volta, anche con immagini sovrapposte. La soglia iniziale è
154 punti su 256. Con copertura sufficiente, suggerisce OCR in assenza di
testo o con al massimo 64 caratteri nelle fasce superiore e inferiore del
12%. Senza testo e senza segni grafici la pagina è classificata bianca.
La grafica isolata resta distinta. Nessuna decodifica OCR né motore aggiunto.

Il campo page_kinds segue l’ordine delle pagine ed è salvato in
x-pdf-page-kinds. Per gli import precedenti è vuoto. Rielabora lo aggiorna
solo quando consentito. pages_without_text resta l’elenco delle pagine senza
testo estratto. Blocchi, passaggi e protezione delle correzioni invariati.

Prova ripetibile con crates/engramma-docs/tests/ocr in Documenti.
Su misto.pdf la beta indicava 2 e 3. Ora il visore suggerisce 2 e 4,
spiega il numero digitale sulla 4 ed esclude la 3 bianca. La 1 e la 5
sono digitali. Dopo Rielabora restano tre passaggi, incluso «4 Prezzo»
a cavallo delle pagine 4 e 5. Su scansione.pdf suggerisce la pagina 1,
zero passaggi. SHA-256 dei due originali e delle copie identici.

Limiti da misurare su altri formati. Una foto o un foglio bianco acquisito
come immagine può superare la soglia. Maschere, strisce sottili, ritagli
complessi e scansioni parziali possono sfuggire. Il testo estraibile non
garantisce che il livello testuale sia completo. Prima di scegliere il
motore, confrontare qualità di testo, citazioni e tabelle, tempi, memoria,
licenze, dimensioni dei pacchetti e avvio a rete disattivata.

## v0.7.1-b — l'app di Engramma, prima versione: le dieci sezioni, la mappa, la cornice presa una volta

2026-12-09. Base: la fine della fase prima, `1fd2802` su `feat/v0.7.1-a-serve`; di lì nasce `feat/v0.7.1-app`. Fase
di superficie: schema, formato delle operazioni, sync e contratto MCP **non cambiano**, salvo ciò che i commit
dell'API hanno **aggiunto** (`from`, `title`, `reverted_by`, `root`, le forme tipizzate); il motore riceve una
lettura (`Cell::superseded_by`) e un campo (`Neighbor.from`), e nessuna scrittura. Tre tappe — tredici, quattordici
e ventiquattro commit, questa da `28cb40c` —, **51 commit** dopo `1fd2802`, l'ultimo `82b6e96`: nessun push, nessun
tag, nessuna release. Esce come `0.7.1-beta.1` dopo la revisione delle due fasi, con l'OK dell'utente.

**Che cosa c'è.** L'app sta in `app/` — Svelte 5 + TypeScript, Vite, `d3-force` per le posizioni della mappa,
disegnata in SVG — e parla **solo** con `/api/v1`; `crates/engramma-cli/build.rs` incorpora `app/dist/` nel binario,
e la servono `engramma serve` ed `engramma app` sotto la CSP del server, che non si è mossa. Dieci sezioni in due
lingue e due temi: Home, Ricerca e mappa, Coda, Note, Decisioni, Assistenti, Permessi, Dispositivi, Impostazioni,
Aggiornamenti. **La mappa**: la vista contiene il disegnato; i nomi fuori dalle forme e senza scontrarsi; mai un
filo per un nome, né per il conteggio d'un ponte; i tipi distinti dai tag per **forma e colore**.
La **cornice, presa una volta**: `Read`, `Failed` e «Riprova» su **ogni** lettura fallita, `typing.ts`, `write.ts`,
percorsi e chiavi tipizzati dal documento. Il lettore Markdown a token, mai HTML; le scorciatoie della Coda dette in
pagina, la mappa un solo stop della tastiera. I test: Vitest + Testing Library, senza rete per costruzione; in Rust
`app_ui`, `english` e `serve`. Il job `app` del CI e la build della release non hanno mai corso su un runner.

**Le scelte del revisore.** *1, Svelte 5 e non React* — tenuta: pacchetto piccolo, nessun `eval`, l'interpolazione è
testo. *2, la mappa in SVG con `d3-force`, non WebGL* — tenuta (a queste dimensioni basta); **cambiato il modo**:
`d3-force` dà le forze e basta, l'integratore (`settle.ts`) è nostro; i nomi fuori dalle forme; l'aritmetica solo
`+ − × ÷` e `sqrt`, così lo stesso grafo dà le stesse posizioni in un test e nella pagina, in ogni
motore. *3, i tipi dall'OpenAPI* — tenuta: `app/openapi.json`, copia committata che un test tiene uguale al
documento servito. *4, un client solo* — tenuta, **con un quarto stato**: `unreachable` («il server non risponde»)
con la sua schermata e «Riprova». *5, la History API* — tenuta: `index.html` a ogni `GET` fuori da `/api`, `/enter`,
`/mint`; gli indirizzi sono cresciuti (`/search?island=…`, `?focus=…&depth=…`). *6, il registro delle sezioni* —
tenuta: un solo posto dove una sezione esiste; Documenti, Condivisione, Organizzazione e Cluster non hanno una
voce. *7, il changelog con un lettore fatto in casa* — tenuta: a token, mai HTML; **cambiato** in Aggiornamenti: un
solo `<h1>`. *8, la Coda un componente per due sensi* — tenuta: `QueueList` riceve elementi e azioni, e la Home lo
usa. Il **riallineamento all'API costruita** è tenuto tutto: il Compito 0 c'è (`Cell::superseded_by` dà solo una
sostitutiva **viva**; la pagina della v0.7.1-a la diceva mancante), la CSP è quella del server, gli atti delle
concessioni li firma il dispositivo. **Decisioni lungo la fase:** i nullable dell'OpenAPI restano; la strada 1
dell'aritmetica ha retto, e costa la spaziatura uguale dei primi posti; il conteggio d'un ponte si muove prima, e si
taglia solo dove nessun posto è libero.

**L'API** (`ed1ad19`, `002d0f7`; i minori in `b4b555e`). `NeighborOut` porta `from` (il nome **visualizzato** da cui
parte il passo) e `title` (la nota che dichiara il filo): li usa la mappa, e li stampano motore, binding Node, CLI e
lo strumento MCP. `DecisionOut.reverted_by`: l'operazione che ha annullato una decisione. Tipizzate `DevicesOut`,
`PolicyDoc`, il corpo di `PUT …/policy`, `ModelsOut`, `GrantsView`: i byte della CLI restano gli stessi, salvo
l'ordine delle chiavi di `policy set --json`. `root` su `GET /assistants`: la Home conta come collegato solo chi
punta alla radice servita. Liberi per natura: l'`entry` d'un cliente, la `review` d'una proposta, il vocabolario del
registro.

**I numeri**, sull'albero finale `82b6e96`. L'app: lint 301 file, 0 errori; **460 test in 39 file**; `npm audit` 0
vulnerabilità; JS **248 542 B** (gzip 78 900), CSS **36 871 B** (gzip 6 139); `app/dist`
intera **286 561 B in 4 file**: è ciò che entra nel binario, non compresso (quanto cresca il binario compilato: non
misurato). Rust: `fmt` muto, `clippy` pulito, `deny` verde (tre avvisi che non fermano: due concessioni di
`deny.toml` non incontrate, `pin-project-lite 0.2.17` yanked nel lock, preesistente).
**L'intero workspace: 1175 prove in 110 `test result:`, nessuna rossa, 15 ignorate, 21 minuti** — cli 403 (10 in
`app_ui`), core 578, sync 84, mcp 43, embed 35, vault 29, bench 2, node 0, doc-test 1 —: 48 prove e due bersagli più
della fase prima. La mappa: il passo dei nomi costa mezzo millisecondo sulla passeggiata più grande e 1.6 ms sulla
ricerca di quaranta (il layout intero: 43, 53 e 21 ms); i fili stanno a 3.77 : 1 e 4.62 : 1 (quelli del mockup: 1.55
e 1.96). Il disco alla chiusura: 117.94 GiB liberi prima dei cancelli, 116.47 dopo; `target` 12G; mai sotto i 15. La
pulizia del punto 7, fatta dal controllore con `find … -delete` (niente sweep, niente rimozione forzata ricorsiva su
questa macchina; il `df` attorno a lei: non misurato): le due cartelle che `relay_cli.rs` ricrea (2.1 + 2.2 GiB) e,
in `target/debug/deps`, gli eseguibili superati (21 + 171 file, 1.2 GiB).

**Trovato facendo.** (1) **Due premesse false.** In Svelte 5.60.2 i nodi d'un ramo `{#if}` lasciano il DOM **prima**
che un teardown di un figlio corra (l'avviso chiede al documento in `$effect.pre`, non in `onDestroy`); in Chromium
`blur` e `focusout` partono su un elemento a fuoco **prima** che la sua rimozione lo stacchi, quando la pagina tiene
il fuoco: chi ricordava il fuoco dagli eventi lo perdeva su Chrome, e una prova senza testa deve **emulare** il
fuoco. (2) **Il pavimento del disco è stato attraversato per pochi minuti**, nella build dell'intero workspace prima
del riavvio (11.4 GiB liberi contro i 12: il watchdog del cancello non era partito); il controllore, guardando, ha
lasciato finire la build. (3) **Scivoloni, detti**: un `cargo tree` nudo, due `npx tsc` senza il wrapper, un
`git checkout -- <path>` che ha buttato il lavoro d'un file (rifatto identico), un `pkill -f` per nome che ha
colpito i crash reporter di quattro altre applicazioni del computer — da allora mai un kill per pattern —; e un
riavvio del computer a metà tappa, che ha perso la cartella di lavoro (lo stato, ricostruito da git).

**I limiti dichiarati.** Una cella per server. `demo_reviewer_is_explained` non è costruito: `GET /reviewers` dà un
nome e un tipo, mai gli argomenti d'un comando — servirebbe `demo: bool` su `ReviewerOut`. L'API non dà, e la pagina
lo dice: l'ultima sessione d'un dispositivo e i suoi servizi, quale dispositivo sia «questo», quante note portano il
vettore d'un modello. La mappa: al più grande dell'API (121 nodi) i nomi si disegnano a 5 px — servirebbe un livello
di dettaglio; la stima della larghezza è sotto per le maiuscole del greco e del cirillico e per il devanagari (`Ш`
0.96–1.05 em contro 0.73 stimati); l'eroe della Home è largo quanto la pagina e la mappa 720. `build.rs` rifà a ogni
build (preesistente). Non di questa fase: un nome di battesimo vero nei fixture più vecchi sotto `crates/` e in un
esempio di `docs/cli.md` — il revisore lo tratta a parte.

**Le domande aperte.** (1) **L'asimmetria del motore su `set_status` d'un agente** — trovata e **non toccata**, per
ordine: è di chi possiede il motore. Si riproduce dall'API Rust del nucleo, sull'handle nudo (`Cell::open_unjudged`)
d'una cella fatta con `engramma init`: `set_status` e `confirm` dell'agente, `NotGranted` col giudice, rispondono
`Ok(())`; la nota resta `Active` con la riga in coda `Pending`, e `verify` è rosso (`replay_ok=false`: l'altro lato
tiene `status: quarantined`); la finestra si chiude alla prima operazione pesante sopra il taglio — che forza la
riderivazione, `reconcile_after_local_write` → `materialize` — o a un `restore` della nota: l'operazione viene
replicata e trattenuta, la nota torna `Quarantined`, `verify` verde. Nessuna superficie pubblica ci arriva (la CLI
firma come la persona; l'MCP espone solo `memory_propose` e `memory_request_grant`): per il triage (regola 6) non si
raggiunge dall'API stabile di Homun, non perde testo, e `verify` lo vede; il test minimo, corso e cancellato, non è
mai stato committato. (2) La passeggiata non dice cos'è un'entità né che una nota è la nota dell'entità stessa
(l'arco `mentions` del motore: «Orione» due volte su un fuoco); il centro porta il nome come l'indirizzo lo scrive
(`?focus=claudio`), e `NeighborsOut.entity` ripete la richiesta mentre `from` è il nome visualizzato. (3) L'API deve
ancora dire la `history`, i filtri di `proposals`, un `reason` anche vuoto.

**Dopo la fase.** Tutto ciò che resta, per ordine del revisore (nessun altro commit dopo questa pagina):
- *Dalle tre revisioni della sera.* *R1 (`61cbd92`)*: il tracking d'un `#` perso sotto `Markdown`; l'avviso d'un
  numero rifiutato, assertivo mentre si digita; il test «in volo» che preme Escape su una via disabilitata; la
  guardia «in volo» solo sulle concessioni, e l'README che non lo dice; Escape scritto in tre modi in quattro file
  (un `lib/escape.ts`); `Form` col campo vuoto in due modi; `decimalSign()` oltre ciò che tiene; `numberInWords` che
  scrive cifre; `1e-7` com'è; i campi numerici senza `autocomplete="off"`; il limite inferiore di `level`, e un
  `level` cambiato dopo il montaggio, senza test; «Il suo changelog» letto come inglese; l'README che ripete la via
  chiusa; `Settings.test.ts` (767 righe) e `Grants.test.ts` (817) da dividere. *R2a (`2af7e83`)*: i giri di `part`
  interi dove il CAP tiene la folla, e fermi al pelo mentre i test chiedono zero; il doc di `through` che dice ciò
  che il codice non fa, e `clear` che conta ciò che `gaps` non taglia; `COUNT_BASE` morto, e `lines` scritto tre
  volte; la lingua della confidenza in due pagine; un titolo di test che promette più del corpo; le figure del banco
  in nessun log; l'icona col solo blu chiaro; una doppia riga vuota; `collide.ts` e i due elenchi dell'README sulla
  mappa da dividere. *R2b (`8848442`)*: per `layout()` nessuno vede il moto d'un conteggio né un taglio al
  conteggio; tre letterali di `settle.ts` senza test, e `GOLDEN` orfano; la regola del conteggio due volte
  nell'README, sotto il file sbagliato; la promessa del layout in un punto a sé, con `normalize('NFD')` e d3-force
  nominate; due commenti con metà regola; `others` facoltativo; `cutAt` fuori dalla porta, `shield` che non
  ripulisce, `gaps` che chiede `through` due volte; il tripwire dell'aritmetica lista nera, un `//` in una stringa
  che taglia il resto, un `Math.hypot` fuori percorso non detto; il box d'un conteggio riscritto a mano nel test; il
  costo del passo del conteggio non misurato, e un commento di `collide.ts` non più vero; «after its first proof»
  nel CHANGELOG; l'intestazione del layout due parole corta; le due regole che muovono (nome e conteggio) gemelle
  separate; `layout.test.ts` (1023 righe) da dividere.
- *Dalle note della fase*: `PolicyDoc` col doppio `Option`; `PolicyPutBody` con `#[allow(dead_code)]`; la
  passeggiata dello schema (300 righe in un test) da dividere; `main.rs` (+362 righe) e un `refactor(cli)` suo
  (`policy.rs`, `devices.rs`); i metodi e i campi di `Read`; la terza via di `keepThePlace` senza test; l'ordine di
  `failure()`; i casi di `Failed.test.ts` due volte; un Bulk rifiutato che salta col focus al titolo; la Home che
  disegna un `<svg>` vuoto prima delle isole; un test della collisione a seme; le ripetizioni di `Map.svelte`; il
  CSS copiato dalle cinque pagine (un terzo); `Grants.svelte` a 744 righe (le righe componenti, `lib/grants.ts`); il
  modello dei due store; il terzo pallino una catena; un select largo quanto l'opzione più lunga; `supersede` senza
  `--lang`; il palco dei test doppio; il percorso d'un cliente stampato intero in Assistenti (per scelta).
- *Le schermate da rifare*: delle 80, sedici sono dell'albero di `8848442`, nessuna dell'ultimo commit; le altre
  sessantaquattro della prima prova (`cb387e4`) — 18 con una mappa cambiata (`search-it-light.png`: ancora fili
  sotto i conteggi), una ventina con una pagina cambiata, le due delle Note col valore tagliato —; quelle delle
  Impostazioni mostrano il percorso della radice di prova.
- *I limiti della mappa densa*: al più grande (tre profondità di quaranta) quasi ogni nome attraversato è costretto
  — 42 nomi mossi, 97 di 120 fili tagliati — e quell'aspetto non è mai stato visto in una pagina vera; il passo va
  per id, e gli id sono il tempo (due memorie uguali, due mappe); un filo può passare dietro una forma estranea; i
  grafi li conta il motore (`Intl.Segmenter`); una tacca di 2.7 unità accanto a «python» sulla Home in inglese.

**Ciò che l'app non fa ancora, e dove la persona lo fa oggi.** Collegare e scollegare (`engramma connect`,
`engramma disconnect`), scaricare e usare il modello (`engramma model pull`, `engramma model use`), le celle, i
documenti, la condivisione, Organizzazione e Cluster: la CLI, oggi; le pagine leggono e danno i comandi da copiare,
nessun pulsante scrive. **La prova**: 80 schermate in `~/…/progetti/engramma/app-v1-schermate/`, fuori dal repo —
ogni sezione in chiaro e in scuro, in italiano e in inglese —, zero violazioni della CSP e la console vuota su ogni
schermata dell'ultimo albero fotografato. Visto: la mappa della Home che riempie la cornice, i tipi quadrati e
colorati, nessun nome su un filo; un fuoco di due passi coi nomi sui quattro lati; Permessi con la richiesta che
aspetta; Impostazioni con la politica e i modelli in sola lettura.

**Il verdetto.** Le dieci sezioni ci sono, in due lingue e due temi, dentro il binario sotto una CSP che non si è
mossa, e i cancelli dell'albero finale sono verdi; la mappa regge fino alla densità che l'occhio ha visto — oltre,
non è provato.

## v0.7.1-a — `engramma serve` su loopback: la persona, l'API dell'app e la regola della politica

2026-12-08. Base `main` @ `5283cfa` (la `0.7.0-beta.5`); la fase esce come **`0.7.1-beta.1`** insieme al piano
dell'app, che viene dopo (nei manifest la versione è ancora quella della base). Fase di superficie: schema,
formato delle operazioni, ALPN `sync/13`, contratti MCP e JS **non cambiano**; sync e MCP non sono toccati; il
motore riceve solo le due letture del Compito 3 (`e414c90`: `Cell::overview` e `Cell::islands`, col loro test), e
nessuna scrittura. Il design approvato è `design-app-engramma.md`, la spec il suo piano; tre tappe, quattordici
commit prima di questa pagina, l'ultimo `b120abc`, sul ramo `feat/v0.7.1-a-serve`: nessun push, nessun tag, nessuna
release.

**Che cosa c'è.** `engramma serve` ascolta solo su loopback (`127.0.0.1`, o `::1` con `--listen ::1`), su una porta
libera o su quella che `--port` dice, e apre la cella che `--cell` nomina (`default`); qualunque altro indirizzo è
un errore d'uso (uscita `2`) e non lega niente. Stampa una riga, la via d'ingresso; `engramma app` la stampa anche
lui — riusa il server che gira o ne sveglia uno — e apre il browser. In `crates/engramma-cli/src/serve/`: la shell
(`mod.rs`: lo stato, la dichiarazione unica di router e documento, il recinto) e sette moduli. `session.rs` è il
cancello: il token d'ingresso vale una volta e diventa il cookie `engramma_app_<porta>` (HttpOnly, SameSite=Strict);
l'estrattore `Person` sta su ogni rotta, e una scrittura senza l'`Origin` della richiesta, il token CSRF della
sessione e un corpo JSON è 403. Poi `discovery.rs` (`serve.json`), `error.rs` (`ApiError`), `command.rs` (i due
comandi), `device.rs` (il nome del computer), `api/` (il confine di `/api/` — chi non è entrato non sente niente,
nemmeno che una rotta non c'è — e le rotte per sezione: `memory`, `decisions`, `grants`, `system`), `openapi.rs`
(il documento e la tabella delle classi). Le rotte che leggono il motore gli chiedono su un filo che può bloccare,
mai sul filo di tokio, e solo per la cella del server. Fuori da `serve/`: le funzioni che fanno l'atto escono da
quelle che stampano (`grantscli.rs`, `connect`); `update/` conserva le note della release (`GET /updates`); in
`review.rs` il token CSRF di un modulo si confronta a tempo costante (`a460909`).

**Le scelte del revisore.** *1, il token d'ingresso è monouso* — tenuta: un secondo uso è 401, e il messaggio dice
di rilanciare `engramma app`. *2, il CSRF di un'API JSON* — l'intestazione `X-Engramma-CSRF` e il corpo JSON,
tenute; **cambiato l'`Origin`**: non una lista (`127.0.0.1`, `localhost`) ma `http://` più l'`Host` della richiesta
stessa — una regola sola, che vale per `::1` e per `localhost` senza nomarli e non resta indietro di un indirizzo
che il server accetta. *3, `serve.json`* — tenuta, **con cinque chiavi** invece di quattro:
`{ listen, port, pid, started_at, mint_secret }`. Il `listen` dice su quale dei due loopback risponde, ed è l'unico
indirizzo a cui `app` chiede il mint — dritto, perché nessun proxy dell'ambiente veda il bearer. *4, le rotte sotto
`/api/v1/`, descritte da utoipa* — tenuta; **cambiato il modo** (sotto). *5, il menu nasce dall'API* — tenuta.
*6, gli errori hanno una forma sola* — tenuta: i sei codici del piano più quattro del motore che restano con il
loro nome (`STALE_TARGET`, `NOTE_PURGED`, `PROPOSAL_REJECTED` a 409, `NOT_GRANTED` a 403); il 405 porta
`NOT_FOUND`, così la lista resta chiusa. *7, una sola cella* — tenuta: le rotte hanno già
`/api/v1/cells/{cell}/…`, un'altra cella è 404 `no such cell`. *8, `serve` sta in primo piano* — tenuta: si ferma
anche con `SIGTERM`, e un secondo segnale durante l'attesa di una richiesta chiude lì (uscita `130` o `143`).

**Il documento.** Router e documento nascono dalla stessa dichiarazione: ogni handler porta `#[utoipa::path]`, e
`utoipa-axum` lo legge due volte — per mettere la rotta nel router e per parlarne al documento. Ogni percorso è
scritto una volta sola, per intero (`routes!` prende i percorsi nudi: niente `nest`). La classe di una rotta è il
`tag` della sua operazione (`Class::as_str()`), e `openapi::CLASSES` è la tabella — una copia sola: la suite legge
lo stesso file con `#[path]`, perché la CLI è una crate solo-binario. Se tabella e dichiarazione non si dicono la
stessa cosa il documento non esce: 500 `ENGINE`, mai un documento che mente. È costruito **una volta per processo**
(dentro non c'è niente dello stato). Le dipendenze nuove: `utoipa` 6.0.0, `utoipa-gen` 6.0.1, `utoipa-axum` 0.3.0,
con la sola feature `macros`; `tower` con `util` (dev) e la feature `json` di axum erano già nell'albero. `deny`
resta verde senza eccezioni nuove, `openssl-sys` non è nell'albero.

**Le rotte e la loro classe.** `person` è la persona da sola: le nove scritture. Quattro portano la firma
`user@app`; gli atti delle concessioni li firma il dispositivo e l'annullamento in blocco è `user@bulk-revert`
(*Trovato facendo*). `person-or-tool` è la lettura: oggi risponde solo alla persona — ogni richiesta senza la sua
sessione è 401 — e la v0.7.1-b vi aggiunge l'estrattore degli strumenti senza toccare le rotte.

```
person (9)           POST cells/{cell}/proposals/{id}/decision · POST cells/{cell}/notes/{id}/restore
                     POST cells/{cell}/decisions/{op}/revert · POST cells/{cell}/decisions/revert
                     POST grants/{id}/{restrict,revoke} · POST asks/{id}/{approve,deny} · PUT cells/{cell}/policy
person-or-tool (20)  GET session · capabilities · openapi.json · grants · devices · assistants · reviewers ·
                     models · updates · cells/{cell}/{overview,islands,proposals,notes,notes/{id},search,
                     neighbors,timeline,tags,decisions,policy}
fuori dall'API        GET /enter?token=… (303, il cookie) · POST /mint (al portatore di serve.json)
```

Le prime due righe stanno sotto `/api/v1/`; parametri e corpi sono nel documento, e `docs/serve.md` li racconta.
**La regola della politica** (DESIGN § 8.5): «La politica si cambia solo da una superficie umana locale (CLI, app);
mai da MCP, mai da uno strumento, mai da una pagina remota.» `PUT …/policy` è l'unica via dall'app: un campo per
volta, come `policy set`, e un'operazione sul registro firmata `user@app`.

**Trovato facendo.** (1) **Gli atti delle concessioni non portano un attore.** Una concessione, una restrizione,
una revoca, un diniego sono firmati dalla chiave del **dispositivo** (`by`): così è la v0.7.0 — l'atto lo firma il
computer su cui la persona agisce. La scelta del piano («l'API firma `user@app`») non poteva valere senza cambiare
il formato degli atti, e le funzioni estratte non prendono `actor`. Tenuto com'è: *nella fase dei permessi per
attore l'atto canonico firmato registrerà anche chi agisce — `actor` dentro i byte firmati*; fino ad allora il
registro dice da quale computer, non da quale superficie. Il documento e `docs/serve.md` dicono chi firma che
cosa. (2) **La ricerca del presente non elenca i fatti sbiaditi.** La verità corrente (senza `at`) scarta ogni nota
non-Evento il cui `valid_to` non copre più adesso, qualunque cosa dica `include_superseded`: un fatto superato non
è mai fra i risultati di `search`, si legge per id o si ritrova con `at`. *Il presente non elenca i fatti sbiaditi;
serve `Cell::superseded_by(id)` per il collegamento vecchio→nuovo nella vista della nota (piano dell'app).*
E serve una decisione: se la ricerca del presente debba elencarli. (3) **L'annullamento in blocco è firmato
`user@bulk-revert`** — lo fissa il motore — e quello singolo `user@app`: accettato, una riga in `docs/serve.md`.
(4) **Un id ben formato che non è una proposta né una decisione** rispondeva 409 `CONFLICT` (al motore basta
`Invalid`); dal `45eda5a` è 404 `NOT_FOUND`, senza toccare il motore.
(5) Il cancello intero, alla prima corsa, **ha trovato un rosso** nei Compiti 1–5: il meta-test sui nomi delle
cartelle di test, per sei `tempfile::tempdir()` nudi nei test unitari di `serve/`. Corretto con un aiutante in
`serve/testkit.rs` (prefisso `engramma-test-`), solo codice di test, dentro il commit del Compito 6. (6) **Due
avvisi nuovi su `serde_json` 1.0.154** (RUSTSEC-2026-0649, -0650) hanno reso rosso `deny` a metà Compito 6 — la
versione era nel lock da prima della fase. Nel lock 1.0.157, con la sua riga nel CHANGELOG: l'unica riga oltre ai
tre pacchetti di utoipa.

**Le prove.** **69 prove in processo** con il `Router` (nel binario, 114 con le altre) e **42 col binario
vero** su loopback sotto una HOME finta `engramma-test-…`: la via d'ingresso usata due volte, un `Host` estraneo,
una pagina di un altro sito che scrive, due `serve` sulla stessa radice, `app` che riusa o che sveglia, il mint e il
suo segreto, un proxy dell'ambiente che non vede il bearer, `::1`, un `--listen` fuori dal loopback, il testo
ostile che resta una stringa JSON, il Ctrl-C doppio, la tabella delle classi e il documento provato vivo rotta per
rotta. Il cancello inglese percorre `serve` e `app` (251 superfici). La suite intera del workspace sul commit
finale `b120abc` (25 minuti): **1127 prove in 108 bersagli, nessuna rossa**, 15 ignorate.
`cargo fmt --all --check`, `cargo clippy --workspace --all-targets -- -D warnings` e `cargo deny check` sono
puliti. Nessuna misura: la fase non tocca un percorso caldo (`docs/fasi.md`, regola 3).

**I limiti dichiarati** (sono anche in `docs/serve.md`): una cella per server; nessuna firma degli strumenti prima
della v0.7.1-b; nessun servizio sempre acceso; gli atti delle concessioni senza attore; la ricerca del presente
senza i fatti sbiaditi; `GET …/notes` legge le note una a una — lineare nelle note della cella quando poche passano
i filtri (per una memoria personale basta; serve una lettura in blocco nel motore il giorno che non basta). E
ancora: due `serve` partiti nello stesso istante partono entrambi (nessun `flock`); un pid riusato da un altro
processo sulla stessa porta fa rifiutare `serve` (uscita `1`) e lascia `app` al sicuro, perché chiede il mint;
`open_browser` e il fallback *this device* non sono coperti da test; nel documento il 405 non è elencato per
operazione e il 403 del recinto vale su tutte.

**Le domande aperte.** (1) **La copia di conflitto in coda sotto lapide** (la regola della v0.6.7) non si è
riuscita a esercitare: la derivazione toglie le righe della copia per intero, su tutte le strade provate. O è una
regola morta oggi, o c'è una strada non trovata — è di chi possiede la derivazione. (2) **`Cell::superseded_by(id)`**
è una terza lettura del motore, e il piano dell'app ne ha bisogno. (3) **Chi agisce negli atti delle concessioni**:
la fase dei permessi per attore viene prima dell'app o dopo? (4) Il 404 di un id che non c'è si appoggia a un
controllo sull'elenco (le proposte) e a `revert_preview` (le decisioni); una lettura `Cell::has(id)` lo direbbe
meglio. (5) `GET /models` mette un percorso assoluto nei suoi `warnings` (parole del motore).

**Fine fase.** Nessun push, nessun tag: il revisore legge, poi parte il piano dell'app. Il disco: a `b120abc`
verificato, `df -h /` dava 24 GB e `target` 26 GB (cinque corse intere del workspace e le build temporanee di
`relay_cli`); con la pulizia del punto 7 (`cargo sweep --maxsize 15GB`, cartella esplicita) 29 GB e `target` 13 GB.
Le due cartelle di `relay_cli` restano come gusci vuoti: la shell non lascia cancellarle. Nella tappa 2 il disco era
sceso sotto i 15 GB per consumi fuori da Engramma (da 44 a 13 GB in un giorno): pulito con
`cargo clean -p engramma-cli --profile dev` e `cargo sweep`, mai `cargo clean` nudo.

**Fuori da questa fase:** le firme degli strumenti (v0.7.1-b: RFC 9421, il collegamento via HTTP, il server di
Totum), il servizio sempre acceso, più celle in un processo (v0.8), l'app stessa.

## v0.7.0.1 — collegare e aggiornare (tappa 1: `engramma connect`)

2026-12-05. Base `main` @ `5c80335`; esce come `0.7.0-beta.3` a fine fase. Fase di prodotto, senza
motore: schema, formato delle operazioni, ALPN `sync/13`, contratti MCP e JS non cambiano. Il
design approvato è `design-esperienza-connect-update.md`, la spec la sua esecuzione; due tappe,
questa è la prima. *Il progetto è venuto prima del codice* (`2c6704e`); il codice è `fcb175d` ed
`efcd549`, le docs `f3e91f0`.

**La struttura.** `crates/engramma-cli/src/connect/`, sette moduli e due comandi in `main.rs`:
- `clients.rs` — la tabella: per ogni id, come si rileva, dove si **legge** la voce `engramma`,
  come si **scrive** (gli argv della CLI del client, o il file), come si toglie;
- `detect.rs` — la macchina: `HOME`, il `PATH`, stdin è un terminale, il `~` nei percorsi;
- `entry.rs` — la voce di un client (comando, argomenti), letta da JSON o da TOML: la sua identità
  è l'`--actor` che porta, la sua età la sua assenza («anonymous (before 0.7.0)»);
- `jsonfile.rs` — la scrittura chirurgica: si tocca una sola chiave, `.bak`, temporaneo e `rename`,
  i symlink seguiti, il file che non è JSON mai riscritto;
- `plan.rs` — prima il piano (cosa c'è, cosa si farebbe), poi l'esecuzione: ogni client è «fatto»
  solo se la voce si rilegge come doveva uscire;
- `report.rs` — le righe per la persona e il JSON stabile, dallo stesso modello;
- `identity.rs` — lo strumento del client: l'insieme iniziale, ciò che tiene, la revoca.

| id | come si rileva | come si scrive | dove si legge |
|---|---|---|---|
| `claude-code` | `claude` nel `PATH` | `claude mcp add --scope user engramma -- …` | `~/.claude.json` → `mcpServers` |
| `claude-desktop` | `~/Library/Application Support/Claude/` | il file (poi riavviare l'app) | `…/Claude/claude_desktop_config.json` → `mcpServers` |
| `cursor` | `~/.cursor/` | il file | `~/.cursor/mcp.json` → `mcpServers` |
| `vscode` | `code` nel `PATH`, quando è il suo (Cursor ne installa uno suo) | `code --add-mcp '<json>'` | il `mcp.json` del profilo → `servers`; anche `~/.copilot/mcp-config.json` → `mcpServers` |
| `codex` | `codex` nel `PATH` | `codex mcp add engramma -- …` | `~/.codex/config.toml` → `[mcp_servers.engramma]` |
| `gemini` | `~/.gemini/`, o `gemini` nel `PATH` | `gemini mcp add --scope user engramma -- …`, oppure il file | `~/.gemini/settings.json` → `mcpServers` |
| `opencode` | `opencode` nel `PATH` | `opencode mcp add --global engramma -- …` | `~/.config/opencode/opencode.json(c)` → `mcp.servers` |

**La libreria della lista: `dialoguer` 0.12, senza feature** — `console` 0.16 e `shell-words`
(`encode_unicode` resta per Windows): quattro crate nuovi nel `Cargo.lock`. Onora da sé `NO_COLOR`,
`CLICOLOR=0`, `TERM=dumb` e l'output reindirizzato — la condizione del design — e legge i tasti da
stdin quando è un terminale, senza `/dev/tty` né raw mode sul terminale di controllo: gira anche
sotto lo pseudo-terminale della prova. `inquire` 0.9.5, più vivo, porta `crossterm` (o `console`)
più `bitflags`, `dyn-clone`, `unicode-segmentation`, e il suo raw mode vuole `/dev/tty`. `libc`
diventa dipendenza diretta per una chiamata (`killpg`) e per lo pseudo-terminale delle prove.

**Le scelte del revisore, tenute** (e cosa ho trovato leggendo, il 5 dicembre, le docs correnti
delle CLI: sono loro, non il design, a decidere gli argv della tabella):
1. *La CLI del client quando c'è.* Tre cose. **VS Code**: `code --add-mcp` scrive nel `mcp.json` del
   profilo, che la doc di VS Code chiama destinazione deprecata («For new Copilot configurations,
   use these native destinations, not .vscode/mcp.json or profile mcp.json»; il Local harness «will
   be removed in February 2027»). Tenuta — è ancora il comando documentato («Command-line
   installation») e lascia a VS Code il cambiamento — ma `--status` legge **anche** la destinazione
   nativa `~/.copilot/mcp-config.json`, così una voce fatta da lì non diventa un duplicato.
   **OpenCode**: la CLI di oggi scrive nel progetto e usa `--global` (non `--scope user`), e non ha
   `mcp remove`: `disconnect` passa dal file. **Codex** scrive TOML: lo legge `toml`, già nel
   `Cargo.lock` (nessun crate nuovo). Una voce diversa si sostituisce con `remove` e poi `add`
   (`claude mcp add` rifiuta un nome già presente nello scope).
2. *La scrittura chirurgica.* Tenuta, più due aggiunte: il file tiene la sua indentazione (2 o 4
   spazi, tab) e il suo ultimo a-capo, così il diff di `--dry-run` mostra solo la voce; il `.bak` si
   copia anche prima di lasciare scrivere la CLI di un client, quando il file c'è già.
3. *Idempotente.* Tenuta: la seconda corsa non scrive (stesso mtime, stesso contenuto).
4. *Il binario canonicalizzato.* Tenuta. Limite detto: un binario raggiunto da un symlink viene
   scritto nel suo percorso reale (su Linux è l'unico che l'OS dà); una formula Homebrew, che cambia
   cartella a ogni versione, lo romperebbe — quando ci sarà un tap.
5. *L'identità.* `connect` collega lo strumento esso stesso, al momento del collegamento — non solo
   al primo avvio dell'MCP — con lo stesso insieme iniziale che scriverebbe il server (`read` sulle
   celle, `propose` con `--write`, mai `write`); la funzione è una sola, in `engramma-mcp`, usata
   da entrambe le strade. La fonte è `stdio`: il cancello degli atti accetta solo `stdio`, `oauth`,
   `manual`. **La politica della cella non si tocca**: `write: off` è il predefinito (DESIGN § 8.5)
   e si cambia solo da `engramma policy set`; la riga finale dice quando la cella rifiuta le
   proposte e col comando che le apre.
6. *Senza terminale non si chiede niente.* Tenuta: piano a schermo, uscita 2, nessuna scrittura.

**Trovato facendo.** (1) **Su questo computer `code` è il CLI di Cursor** (`Cursor.app/…/bin/code`):
con la regola «`code` nel `PATH`» Cursor contava due volte, una come «VS Code», e a quel CLI
sarebbe andata una bandiera di un altro; VS Code è `code` il cui percorso reale non passa per
Cursor. (2) **Le voci locali di Claude Code**: la scheda del sito fa scrivere `claude mcp add
engramma -- …` senza `--scope`, cioè nello scope *locale* del progetto, e quello vince sullo scope
utente che `connect` scrive; `connect` e `--status` nominano i progetti e dicono cosa eseguire in
ciascuno (`efcd549`), senza toccarli. (3) **Una CLI che non finisce** bloccerebbe `connect`: dopo
120 s è fermata con il suo gruppo e detta, gli altri vanno avanti. (4) **Il `claude` vero, anche
sotto una HOME finta, legge il portachiavi** e scrive `oauthAccount` nel suo file: la CLI di un
client fa più che scrivere la sua configurazione — la conferma a non lanciarla per solo mostrare.

**Le prove.** Rosse prima del comando (18 + 2 + 2: «unrecognized subcommand 'connect'»), verdi
dopo: **28 prove della CLI** (`tests/connect.rs` 24, `connect_status.rs` 2, `connect_disconnect.rs`
2 — le 14 della spec e 14 in più) e **19 di unità** dei moduli, ognuna su una HOME e un `PATH`
finti (`engramma-test-*`, una HOME col nome con uno spazio); la lista si prova sotto uno
pseudo-terminale vero, con `NO_COLOR`. Il cancello inglese legge anche le superfici nuove; verdi
`grants_cli`, `mcp` (18) e la suite di `engramma-mcp`. `fmt`, `clippy --workspace --all-targets
--locked -D warnings` e `deny` puliti sull'albero di ogni commit di codice.

**A mano, una volta** (HOME finta `engramma-test-manual-*`, le CLI vere che ci sono — `claude`,
`opencode`; `code` qui è quello di Cursor, perciò VS Code non compare):

```
$ engramma connect                 → il piano, uscita 2: senza terminale nulla si chiede, nulla si scrive
$ engramma connect --yes
The data root ~/.engramma was not there: created it as `engramma init` does.
Found 2 assistants on this computer:
✓ Claude Code     via `claude mcp add`, user scope
✓ OpenCode        via `opencode mcp add --global`
Connected 2 · 0 already up to date
$ engramma connect --yes           → «already connected · up to date» ×2
$ engramma connect --status
engramma 0.7.0-beta.2 at ~/Projects/Bot/engramma/target/debug/engramma
✓ Claude Code     mcp:claude-code · read, propose · via `claude mcp add`, user scope
✓ OpenCode        mcp:opencode · read, propose · via `opencode mcp add --global`
$ engramma disconnect claude-code
disconnected: claude-code — entry removed via `claude mcp remove` (backup: ~/.claude.json.bak) · concessions of mcp:claude-code revoked
$ engramma disconnect opencode
disconnected: opencode — entry removed from ~/.config/opencode/opencode.json (backup: ~/.config/opencode/opencode.json.bak) · concessions of mcp:opencode revoked
```

Le CLI vere hanno scritto ciò che il lettore si aspettava: Claude Code `type: stdio`, `command`,
`args`, `env: {}` in `~/.claude.json`; OpenCode `type: local`, `command: [bin, …argomenti]` in
`~/.config/opencode/opencode.json`. **Le configurazioni vere non si sono mosse** (stessa data, voce
`engramma` assente prima e dopo: `~/.claude.json`, `~/.cursor/mcp.json`,
`~/.config/opencode/opencode.json`). *Un errore mio, detto*: dei backtick in un messaggio di commit
hanno fatto lanciare alla shell `engramma` e `claude mcp add` **senza argomenti** sotto la HOME
vera; `claude` è uscito per errore d'argomento e `~/.claude.json` ha la stessa data di prima. Da
lì i messaggi di commit passano da un file.

**Il disco.** Prima 47 GB liberi, `target` 15 GB; mai sotto i 38 GB liberi (`target` 20 GB al
picco); `cargo sweep --maxsize 15GB` con la cartella esplicita (punto 7) alla fine: **41 GB liberi,
`target` 15 GB**. Il load mai sopra 8 quando è partita una corsa lunga. Due cartelle di prova
restano in `$TMPDIR` (`engramma-test-manual.*`, `engramma-test-scratch.*`: il terminale dell'agente
non può cancellarle) — le toglie lo spazzino della suite al prossimo avvio, o una mano.

**Le domande al revisore.** (1) **VS Code**: passare ora alla destinazione nativa
(`~/.copilot/mcp-config.json`: una riga della tabella) invece che a `code --add-mcp`, che scrive
dove VS Code dice di non scrivere più? (2) **Le voci locali di Claude Code**: farle togliere da
`connect`, con la conferma, invece di dirle soltanto? (3) **La versione in `--status`**: `update`
è `null` e la riga dice «not checked yet» finché non arriva l'avviso della tappa 2.

**Fuori da questa tappa:** `self update` e l'avviso (tappa 2); la versione del client accanto al
nome (il punto 4 di sopra dice perché non si lancia una CLI per mostrarla); un binario raggiunto da
un symlink (scelta 4); una CLI V1 di OpenCode, che non conosce `--global` — fallisce, e la riga
dice il comando da fare a mano.

## v0.7.0.1 — aggiornare (tappa 2: `engramma self update` e l'avviso), e la fine fase

2026-12-05. Base `main` @ `a6e009a` (la tappa 1, approvata); esce come **`0.7.0-beta.3`**.
Sempre senza motore: schema, formato delle operazioni, ALPN `sync/13`, contratti MCP e JS non
cambiano, e **l'addon Node è lo stesso** (gli SHA non sono stati ricalcolati). Le dipendenze sono
`8781bb4`, il codice `74648d1` e `f8b3ff1`, le docs `252692a`, la versione `647d149`.

**La struttura.** `crates/engramma-cli/src/update/`, cinque moduli: `releases.rs` — il modello
puro (una release, il canale, `latest_for`, il cambio delle regole della sync); `github.rs` —
l'unica richiesta e la lettura della risposta; `cache.rs` — `<root>/update-check.json`, `0600`,
scritto intero; `mod.rs` — l'avviso e `connect --status`; `install.rs` — `self update`.

**Le scelte del revisore.**
- *8, `self update` con la ricevuta* — tenuta. Cosa è «fuori» lo decide **la stessa richiesta
  dell'avviso**: i due non possono dirsi diversamente. Il canale è quello di npm (`latest` e
  `next`): un binario su una `-beta` segue le pre-release, uno stabile solo le stabili — finché
  esistono solo `-beta` vale la frase della spec, e quando esce una stabile nessuno resta su una
  beta. **Lo sha256 è il controllo dell'installer**: axoupdater scarica `engramma-cli-installer.sh`,
  l'installer scarica l'archivio e lo rifiuta se l'hash non è quello che cargo-dist vi ha
  scritto; Engramma non ne verifica di suoi. Senza ricevuta (3) o con la ricevuta di un altro
  binario (2) non si tocca niente; `--check` risponde e basta (0, o 10).
- *7, l'avviso* — tenute tutte le regole; **cambiato il mezzo**: non un filo del comando, ma un
  processo che il comando lascia dietro di sé. *Misurato a mano, con la rete vera:* una richiesta
  all'API impiega 0,28–0,5 s (curl: 0,50–1,12 s), `engramma cell list` finisce in 0,05 s e la
  grazia era di 0,1 s: il filo moriva col comando prima di scrivere il file (restava
  `attempted_at`, mai `checked_at`) e l'avviso arrivava solo a un comando lento. Ora il comando
  non aspetta niente e non dice niente; il controllo è `engramma self update --check` in un
  processo suo (stessa radice, nessuno stream, finisce da solo entro 1,5 s anche con la rete
  appesa) e **l'avviso è del comando dopo**. Un controllo che non finisce lascia il tentativo a
  registro: per un'ora non ne parte un altro.

**Trovato facendo.** (1) **axoupdater porta aws-lc-rs.** «Senza OpenSSL, solo rustls» regge
(`cargo tree -i openssl-sys` non trova nulla), ma axoupdater 0.10.3 → axoasset 2.0 → reqwest 0.13
con `default-tls`, cioè rustls col provider **aws-lc-rs** (C, costruito da cmake o cc: 2 min 38 s
la prima build). Con due provider rustls non ne sceglie uno: `main` installa `ring` come provider
del processo (com'era prima), e il client dell'updater lo chiede per nome, con le radici Mozilla.
26 crate entrano nel lock; l'alternativa (axoupdater 0.9.1 con reqwest 0.12 e ring) ne porta 34,
due reqwest, e non ha `set_client` né `modify_path`. `deny` resta verde senza eccezioni nuove.
(2) **`model use` riscriveva `config.json`** col solo embedder: avrebbe cancellato
`update_check: false` — ora scrive chirurgicamente (il `jsonfile` di `connect`) e un file che non
è JSON resta com'è, detto. (3) **`/releases/latest` di GitHub risponde 404** finché esistono solo
pre-release: si legge la lista (una pagina di dieci, con l'`ETag` della risposta prima) e si
sceglie. (4) **Tre `engramma connect` orfani** dei terminali delle prove della tappa 1 giravano
dalle 14:43 (cwd `crates/engramma-cli`, nice 19): terminati; `Pty` ora ha un `Drop` che porta
via la CLI. (5) **Il carico**: due `tr` e `atuin` al 100% da trenta ore (non di Engramma) hanno
tenuto il load sopra 8 quasi per tutta la tappa; le corse sono partite nelle discese.

**Le prove.** Nate col codice, e rosse tre volte per difetti veri prima di restare verdi (con
`--json` due documenti in stdout; il server finto che rispondeva alla richiesta del tag con la
lista; un `ETag` che non cambiava col contenuto). Verdi: **16 prove della CLI**
(`tests/update_check.rs` 11, `tests/self_update.rs` 5: le 8 della spec e 8 in più) e **15 di
unità** dei moduli. Ogni prova parla con un server suo su loopback (`common/update_server.rs`:
le liste, il tag, l'installer scaricato, un 403, una connessione che non risponde e conta quelle
che se ne vanno) sotto una HOME e un `PATH` finti: `Machine::cmd` spegne il controllo per tutti i
proof di `connect`, quelli dell'aggiornamento lo accendono con `ENGRAMMA_UPDATE_API_URL`. Il
terminale è di stderr da solo (`Pty::on_stderr`): stdout resta una pipe e si prova che l'avviso
va a uno e non all'altro. `self update` vero **non è mai stato eseguito**: è provato con un
installer finto, servito dal server della prova, che scrive un segno nella cartella della prova e
null'altro; il binario sotto prova è confrontato con se stesso prima e dopo. Il cancello inglese
legge 189 superfici (quelle nuove: `self`, `--check`, `--json`, `--status` con la versione,
`model use` su un file che non è JSON).

**A mano, una volta** — HOME finta `engramma-test-manual-*`, **la rete vera**: una GET in
lettura all'API di GitHub, l'unica volta che Engramma è uscito in rete in questa fase. Nessun
self update reale, sotto nessuna HOME:

```
$ engramma connect --status
engramma 0.7.0-beta.3 at ~/Projects/Bot/engramma/target/debug/engramma
root: ~/.engramma · memory: default · update: engramma 0.7.0-beta.3 is the latest
$ engramma self update --check
engramma 0.7.0-beta.3 is the latest                     → exit 0
$ engramma cell list                                   → under a terminal, the first of the day: 0.106 s
default
$ grep checked_at ~/.engramma/update-check.json        → a second later: the check left behind ended
  "checked_at": 1796487169,
$ engramma cell list                                   → the command after: nothing is out
default
```

L'API vera ha listato 9 release (da `v0.7.0-beta.2` a `v0.6.17-beta.1`: tutte pre-release, ognuna
col suo installer) e dato un `ETag` vero; nessuna porta la riga `sync-rules`. Il binario a
`0.7.0-beta.3` è davanti a tutte: l'avviso non può dirsi, per ora, che con la versione finta.

**Fine fase.** La versione `0.7.0-beta.3` va insieme in `Cargo.toml`, nel `Cargo.toml` della CLI,
in `package.json` e nel suo lock, in `Cargo.lock` e nel test di `--version` (gli stessi sette file
della release precedente). Il CHANGELOG ha `[0.7.0-beta.3]` in inglese, in parole d'utente.
`cargo fmt --all --check`, `cargo clippy --workspace --all-targets --locked -- -D warnings` e
`cargo deny check` sono puliti; `openssl-sys` non è nell'albero. La suite del workspace con
`PROPTEST_RNG_SEED=20261124` (compreso `engramma-core --test test_folder_names`), corsa dal revisore
alla chiusura: **990 prove in 108 binari, nessuna rossa**. Il binario release è 69,2 MB.
Il disco: prima 40 GB liberi e `target` 15 GB; dopo la build release `target` a 29 GB, riportato a
15 GB con `cargo sweep --maxsize 15GB` (cartella esplicita): 24 GB liberi (il resto l'hanno preso
processi fuori da Engramma).

**Le domande al revisore.** (1) **Il processo lasciato dietro**: vale la pena o torna il filo,
con l'avviso solo ai comandi lenti? (2) **aws-lc-rs**: si tiene (26 crate, un provider in più
morto) o si scende ad axoupdater 0.9 (34 crate, due reqwest)? (3) **Le note di `v0.7.0-beta.3`
devono portare `sync-rules: 13`** (`docs/fasi.md`): nessuna release finora ce l'ha, e chi oggi
aggiorna da una `0.6.x` non è avvisato che le regole della sync sono cambiate. (4) Il README
ancora nomina `v0.6.17-beta.1` nel comando d'installazione e `0.6.17-beta.1` nello Status: non
l'ho toccato, è della release. (5) La dimensione del binario con aws-lc-rs non è stata misurata.

**Fuori da questa fase:** il sito; il bundle `.mcpb`; i client remoti; Windows e i Mac Intel; e
per l'aggiornamento, il `self update` vero contro una release vera (lo sarà dalla prima release
dopo questa), un binario raggiunto da un symlink, la firma di macOS.

## v0.7.0 — gli attori e le concessioni: chi può fare che cosa su quale cella

2026-12-04. Base `main` @ `a52f86f`; esce come `0.7.0-beta.1`. Tre tappe, ognuna rivista
prima della successiva (`81de7e8`; `397f9e3..496746e`; `f428a92..51a1f11`), poi la Fine fase
(`f7b569a..2731fb3`) e la tappa correttiva (`33bf7c0`, `6d0b1fd`, `61d9330`, più il commit di
questo REPORT). Lo schema delle celle non cambia; nasce un registro per radice,
`grants.db`. **La sync passa a `sync/13` e le regole a 13**: tutti i dispositivi insieme, e al
primo accesso in scrittura ogni cella si ri-deriva una volta. L'MCP e il binding solo
aggiungono (`memory_grants`, `memory_request_grant`; `engine.grants`, `engine.addTool`,
`GrantsEvent`), più un code nuovo, `NOT_GRANTED`. Nessuno perde ciò che ha: il primo atto è
la concessione di base del «libero», i grant OAuth diventano strumenti al primo avvio del
server HTTP. Le scelte in DESIGN § 8.7; i registri in `registri/v0700/`, fuori dal repo.

**Il modello.** Le concessioni sono un **insieme di atti firmati** (`collega`, `concedi`,
`restringi`, `revoca`, `richiedi`, `nega`) in un registro per radice sul modello di
`devices.db`, riconciliato **prima** delle celle: lo stato è **funzione dell'insieme**, uguale
su ogni copia qualunque sia l'ordine d'arrivo, e fra due atti concorrenti **vince chi
restringe**. Cedar è il **linguaggio di valutazione** (l'insieme genera il `PolicySet`; le tre
regole fisse stanno fuori dal suo testo libero: nessun agente ha mai `gestisci`, uno strumento
appena collegato ha solo `proponi`, il proprietario ha tutto). **L'identità di uno strumento è
una chiave**, che viaggia col registro. **Il giudizio**: alla creazione l'imbuto unico delle
scritture rifiuta con `NOT_GRANTED`; all'arrivo e nel rigioco ogni operazione di un agente è
giudicata **alle concessioni in vigore al suo HLC**, lette dalla **proiezione** degli atti nel
file — ciò che `proponi` copre nasce proposta in quarantena, il resto è senza effetto: così
una revoca raggiunge il dispositivo rimasto offline.

**Gli scostamenti dalle decisioni** (DESIGN § 14): niente documento Cedar firmato in catena
(gli atti generano il `PolicySet`: una catena firmata da due dispositivi offline si biforca);
niente passkey (firma la chiave del dispositivo; le firme del telefono con la v0.7.2); dal
revisore, `collega` è un sesto atto e il canone JSON è una funzione del valore —
`cedar-policy-core` accende `preserve_order` di serde_json sull'intero binario, e i byte
firmati e salvati restano quelli di sempre (le celle d'oro lo provano).

**Trovato facendo.** Nelle tappe (i registri `t2`, `t3`): un `permit` che dà `gestisci` a un
agente passava la validazione dello schema; nessuna prova chiedeva l'armamento del giudice
sulle superfici — da qui la fabbrica; una `set_policy` tardiva, una restrizione che ridava,
una proiezione non chiusa; la cache dei 16 statement preparati, che soffocava già sul tag
(ora 128). **Nella Fine fase**, quattro difetti corretti — tre della fase, uno aperto dalla
v0.6.24 — e due dichiarati. (1) **La riga di una correzione che le concessioni annullano**
(`f7b569a`; l'ha trovata la cella d'oro `v0700`) e (2) **quella di una correzione il cui lato
vecchio non nasce** (`3955c8b`): la riga `supersedes` restava dove la correzione non era più
una scrittura — due copie, due stati. (3) **Una scrittura trattenuta tirava la nota fuori dal
cestino** (`76e5db4`): la patch di un agente senza più `scrivi` sopra una nota cancellata
riapriva la lapide PRIMA del giudizio; le concessioni vengono prima, una volta per operazione.
(4) **L'audit di un annullamento, censurato nel rigioco soltanto** (`b6f0858`; seme
`5380907713099072890`, che cade su `fase-v0.6.24` e non su `fase-v0.6.23`: aperto dalla
v0.6.24, lo si corregge, la regola della v0.6.19): lo scrittore lo teneva intero e il rigioco
lo censurava — `verify` rosso su una cella sola; lo scrub ora lo lascia com'è. (5) **Due
forme di una correzione sopra una nota che aspetta in coda** (dichiarate, semi
`9988646168160369108` e `14535268515227571844`): un `supersede` di un agente la chiude, e uno
di chiunque il cui lato nuovo è quella nota la fa vivere, senza decisione; dall'API Rust del
nucleo sola. Per la prima forma la proposta è sul tavolo (un `supersede` di un agente il cui
lato vecchio è in quarantena, trattenuto come una chiusura sulla lapide e rifiutato alla
creazione); non chiude la seconda. (6) **Una nota chiusa e rimessa in quarantena dopo la purga
del suo chiudente tiene il `valid_to` della chiusura** (dichiarato in `2731fb3` — la corsa
supplementare della caccia, seme `4508092127571963564` — e **corretto nella tappa
correttiva**, il paragrafo dopo). **Nella tappa correttiva** un settimo, **dichiarato** (la sua
caccia, sotto): (7) **Il giudice della flotta dà per perso un testo che due perdenti portano
insieme, su una copia sola poi chiusa dalla persona** (seme `2651872470166719382`, che cade su
`v0.6.24-beta.1`: c'era già): nessun testo si perde — sta nella copia chiusa e in due operazioni
del registro, `verify` è verde —; se sia il giudice o la derivazione a dover cambiare, lo decide
il revisore, e la strada proposta è il giudice (la caccia, sotto). **Chiuderli è una regola
della derivazione: (6) l'ha chiusa il revisore prima del rilascio (decisione dell'utente);
(5) e (7) restano dichiarati.**

**La tappa correttiva (2026-12-04; `33bf7c0`, `6d0b1fd`, `61d9330`).** *La diagnosi, in tre righe.*
(1) La storia del seme **ha un taglio** — `compact(17)` col file di copia, la chiusura al
seq 16 —, che la dichiarazione leggeva «senza taglio» dal fatto che il log non si accorcia
(vero: il taglio lascia gli scheletri): è la famiglia del taglio, dietro
`experimental: ['compaction']`, non l'API stabile. (2) Vivo e ricostruzione divergono **alla
purga del chiudente sopra il taglio**: lo stato vivo teneva la chiusura di una nota che non
esisteva più — `newest_closing_of` leggeva il **rifiuto** della seconda correzione (il `decide`
più recente che nomina la nota) come «un'altra chiusura, il cui chiudente vive»; la correzione
dell'àncora, riscritta nella v0.6.24, chiedeva solo se la **decisione** stava (e sta: nulla la
annulla) e aveva dimenticato la **purga della proposta**, che la v0.6.13 leggeva; e la
fotografia dell'àncora si riscriveva com'era stata letta mentre il file, riaperto dallo scrub
della purga, la rifaceva diversa — mentre il file di copia e la ricostruzione che ne partono
dicevano la nota riaperta. (3) Ha ragione la **ricostruzione**, e il DESIGN lo dice (K1: «Purga
della proposta: il bersaglio si RIAPRE»; M1: «dentro il vivo e dentro il file dell'istantanea»).
*Il criterio del revisore* — la stessa `set_status` dà lo stesso `valid_to` che darebbe se il
chiudente non fosse stato purgato — regge così: una `set_status` **non scrive mai una
chiusura**, trova la nota come l'hanno lasciata le operazioni prima di lei; nel mondo senza
purga trova la chiusura (il chiudente vive), nel mondo con la purga trova la nota che la purga
ha riaperto — la differenza è l'effetto dichiarato della purga, non un cambio di effetto della
`set_status`. *La regola in una riga* (DESIGN § 4.3.1): una `set_status` non scrive mai una
chiusura, e la purga di un chiudente gliela toglie PRIMA, sopra o sotto il taglio — nello stato
vivo, nel file di copia e nella fotografia che fa da àncora; un **rifiuto non è una chiusura**
(la parola di un `decide` è il `decision` del suo corpo; dove il taglio ha preso il corpo lo
dice la fotografia: l'accetto fotografa il bersaglio che chiude, il rifiuto non lo tocca), e
una chiusura **sta finché il suo chiudente vive**, qualunque cosa dica la sua decisione.
L'eccezione alla regola 4 dell'àncora (non invecchia) sta in § 4.4: la correzione si scrive
nell'àncora, ed è una funzione dell'insieme. *Rosso → verde*: il caso fisso col seme
(`the_seed_of_the_v0700_supplementary_run_stays_green`), rosso prima («state differs around …
`"status":"quarantined"` … `"valid_to":"2026-12-04"`») e verde dopo; quattro storie a mano in
`tests/purge_wins_per_op.rs`, ciascuna nelle tre forme (senza taglio, col file di copia, col
punto di controllo: il taglio congela uno stato, non lo cambia), rosse prima nella forma col
file. *Il seme `16922671521162889620`*: la stessa correzione lo chiude — la sua storia è la
seconda forma (lo stato della nota mosso sopra il taglio prima della purga: quella scrittura è
l'àncora) — ed esce da `open-defects.txt` con gli altri quattro che cadevano su `775a870`
(`2008146196850474940`, forma B della v0.6.14; `386298494626352986`; `12491316143042888141` e
`…140`, mai diagnosticati): tutti e quattordici i semi dichiarati della famiglia sono casi
fissi (`open-defects.txt` resta con la sola correzione sopra una nota in coda — finché la caccia
della tappa non vi ha messo il (7) —; gli altri otto non cadevano più da fasi). *Dentro le regole 13, nessuna versione nuova*: la cella d'oro
**`v0624-chiusura`**, scritta dal motore del tag `v0.6.24-beta.1`
(`examples/make_golden_cell_v0624_chiusura.rs`, in un worktree del tag sotto `target/`, tolto
dopo; il `verify` della v0.6.24 su di essa è rosso — il difetto —, e il generatore lo stampa),
aperta com'è nomina la riga stantia; al primo accesso in scrittura si rifà (12 → 13, come ogni
cella) e `verify` è verde (`migration_v0624`). *La misura non serve*: la correzione non tocca
l'inserimento, né l'arrivo, né l'apertura — `CLOSINGS_OF` si chiede solo alla purga di una nota
che ne aveva chiuse altre (una domanda in più per lato vecchio) e nella correzione dell'àncora,
che gira su una cella compattata e solo quando l'àncora dice `superseded`; il rigioco e la via
rapida senza taglio non la vedono. *Le tre forme che restano aperte*, trovate leggendo, non da
una caccia — nessuna proprietà le cammina (i tre test `--ignored` di `purge_wins_per_op.rs`,
che cadono finché restano aperte; DESIGN § 4.3.1, «Il limite»; CHANGELOG, Known issues): (1)
una parola di stato scritta sul lato vecchio **prima** del taglio tiene la chiusura di un
chiudente purgato sopra il taglio (`verify` verde: il vivo e il file dicono la stessa parola
sbagliata — lo scrub riapre una riga `superseded` da sola); (2) due chiusure in catena — un
`supersede` chiude qualunque stato trovi —, la più nuova purgata sopra il taglio: il vivo tiene
la data della purgata, il file dice l'altra; (3) un annullamento a o sotto il taglio, il cui
payload il taglio ha preso, legge come una decisione che sta (il limite già dichiarato da
`the_ruling`). Dietro l'opzione sperimentale, tutte e tre. **La domanda al revisore**: le prime
due si chiudono con una regola sola — l'àncora si rilegge come l'insieme la dice oggi,
chiusura dopo chiusura dalla più nuova: lo stato torna a quello che la chiusura trovò se la
chiusura lo lasciò `superseded`, la data a quella di prima se la nota la porta ancora —;
chiuderle ora sta dentro le regole 13, dopo costerebbe le 14. La terza resta nel limite del
taglio finché `the_ruling` non impara a leggere, di un annullamento che il taglio ha taciuto,
la traccia che sopravvive (il registro della proposta).

**I due tocchi e il verdetto** (la decisione 6). Una scrittura guardava il registro due volte e
faceva due domande al `meta`; ora il seguito legge entrambe **una volta, prima della
transazione**, e consegna il segnaposto all'operazione: chi non ha seguito il registro non
compila, e un lotto è un istante solo. La misura finale, sul codice finale e in tre corse
(`misura-finale.sh`; sotto carico: tre processi orfani non dell'agente, la base il 22% più
lenta del giorno prima — le coppie alternate tengono onesto il confronto, nessuna corsa
scartata): le note nuove passano da **+0,9% / +1,5% / +2,5%** (il 3 dicembre, sul codice di
prima delle ultime due correzioni) a **+2,6% / +2,2% / +1,8%** — una corsa dentro il cancello,
due fuori per meno di un punto, gli intervalli tutti attraverso il +2%. Lo scambio lo si
prende come l'ha detto il revisore: riscritture e ri-indicizzazione stanno l'8–11% sotto la
base, e il costo compra il giudizio all'arrivo; il giudice da solo (il seguito a vuoto, a
insieme fermo — cioè sempre) costa 3,7–4,0 µs (3,0 il giorno prima a macchina scarica). **La
passeggiata della proiezione** (decisione 7): un atto che nomina un soggetto con 10 000
oggetti li ripercorre in **3,45–3,60 s** (2,8 s a macchina scarica), una volta per atto, su
ogni copia; uno strumento nuovo 3 ms, un'altra cella 0,4 ms.

| che cosa (tre corse, cinque coppie) | head senza il giudice | **head col giudice** | cancello |
|---|---|---|---|
| note nuove (µs a nota: 379 / 377 / 370) | −0,2% / −0,5% / +0,1% | **+2,6% / +2,2% / +1,8%** | +2% |
| riscritture (544 / 543 / 530) | −12,4% / −12,8% / −11,7% | **−11,4% / −10,4% / −8,5%** | +2% |
| ri-indicizzazione (537 / 534 / 522) | −13,4% / −13,2% / −12,5% | **−11,5% / −11,3% / −10,7%** | +2% |
| ricostruzione di 10 000 note (ms: 4109 / 4205 / 4041) | +0,7% / −1,0% / +1,0% | **+0,5% / −1,1% / +1,7%** | +5% |
| apertura di 10 000 note (≈1 330 µs) | +0,3% / −0,6% / +0,8% | **+1,4% / +0,7% / +1,7%** | +2% |
| arrivo di 10 201 operazioni firmate (≈337 µs) | +0,8% / −0,7% / +0,9% | **+0,8% / +0,8% / +0,7%** | +5% |

**I denti.** Sessantuna mutazioni, tutte mordono: diciannove nella tappa 2, ventidue nella
tappa 3, dodici nella Fine fase (`denti-fine.py`: la prova a mano di ciascun difetto, la cella
d'oro `v0700`, la flotta sotto concessioni), **otto nella tappa correttiva**
(`denti-correttiva.py`, corsa pulita 14:51–14:56, la tabella sotto); sette all'inizio non
mordevano, e avevano ragione — e una storia della tappa correttiva con loro: quella del sesto
seme non ha bisogno della parola «un rifiuto non è una chiusura» (l'àncora la copre da sola), e
la storia che ne ha bisogno è un'altra, scritta allora (lo stadio del limite dichiarato, con un
rifiuto sopra il taglio: dove l'àncora non può correggere, la riga viva la riapre solo la purga).

| la parola spenta (tappa correttiva) | cade |
|---|---|
| il motore di `775a870` (i due file del motore) | otto prove: le quattro storie, i tre casi fissi dei semi, la cella d'oro `v0624-chiusura` |
| un `decide` qualsiasi è una chiusura | la storia del rifiuto sotto il taglio, quella del limite, il caso della v0.6.14, i cinque semi |
| un `decide` col corpo è una chiusura (il `decision` non si guarda) | la storia del limite, **da sola**: i semi dichiarati non ne hanno bisogno |
| un `decide` senza corpo è una chiusura (la fotografia non si guarda) | la storia del rifiuto sotto il taglio, i cinque semi |
| la chiusura sta senza il chiudente | la storia dello stato mosso sopra il taglio, i cinque semi, la cella d'oro |
| l'àncora si riscrive com'è stata letta | le stesse tre |
| l'àncora non si corregge | le stesse tre |
| la purga viva non riapre la riga `superseded` | le storie del rifiuto e dello stato mosso (la riga del file di copia) |

**Le prove.** Suite del workspace col seme del CI (128 casi) sul codice della tappa correttiva
(`61d9330`, release, una corsa pulita): **102 binari, 904 passati, 0 caduti, 15 ignorati** (le
misure, il caso fisso dei difetti dichiarati della coda, i tre residui della famiglia del taglio);
ogni commit che tocca il codice, le prove o la versione verificato da solo — `fmt`, le prove che lo
toccano, `clippy --all-targets --locked -- -D warnings`, `deny`. `golden_cell` verde (`v043`,
`v0612`, `v0621-lapide` e le altre), la cella della v0.6.24 sotto le regole 13, la **`v0700`** con
concessioni (uno strumento scrive offline dopo una restrizione e una revoca; l'altra copia deriva)
e la **`v0624-chiusura`** con la riga stantia. Contratto JS del binding (`npm test` sull'addon
costruito sul commit del REPORT): **78 pass, 0 falliti**. `cargo fmt --all --check`,
`cargo clippy --all-targets --locked -- -D warnings` e `cargo deny check` puliti a ogni commit, e
di nuovo sull'albero del commit del REPORT.

**La caccia** (`CACCIABASE=a52f86f`, l'intera fase). Nella tappa 3, tre corse: quattro rossi
corretti (`4cf188e`), zero, e uno della famiglia del taglio, dichiarato (`51a1f11`). Nella Fine
fase, cinque. **Il cancello intero** (`.caccia/20261203-122443`, 6 049 s): 44 verdi e la suite a
2 048 rossa su due proprietà nuove della fase — la flotta sotto concessioni (seme
`7082043265737340665`: il difetto (2)) e la quarantena sotto concessioni (seme
`14535268515227571844`: la seconda forma del (5)); corretto il primo. **Il secondo giro**
(`CACCIABASE=518d523`, 4 581 s): 43 verdi e un rosso, la flotta (seme `13042531078101806576`: il
difetto (3), corretto). **Il terzo, interrotto a mano** (`CACCIABASE=3210a5c`, 40 min): 31 verdi e
due rossi, le due proprietà del rigioco (il difetto (4), corretto). **Il cancello sull'albero
finale** (`CACCIABASE=3955c8b`, l'albero che il secondo giro ha giudicato: le 28 proprietà toccate
da allora e la suite a 2 048): la corsa della sera, fermata dallo stop del Mac coi tempi falsi,
rifatta da capo il giorno dopo (`.caccia/20261204-092017`, 6 769 s): **28 proprietà verdi — 216 921
casi, da 256 a 20 014 — e la suite a 2 048 verde: 0 rossi.** Sei di esse, rifatte a budget intero
(600 s l'una; `.caccia/20261204-121251`, 4 041 s): via rapida 1 670 casi, rigioco 14 719,
compattazione 7 874, quarantena sotto concessioni 11 014, flotta sotto concessioni 6 605, verdi;
**la quarantena rossa al 7 148° caso**, il seme del (6) — ricade su HEAD, cade anche sui due tag,
dichiarato — **e l'ha chiuso la tappa correttiva**. I semi dei quattro difetti corretti restano nel
file delle regressioni; quelli dei dichiarati no. **La caccia della tappa correttiva**
(`CACCIABASE=775a870`, `.caccia/20261204-152356`, 18 919 s): le 25 proprietà che la diff tocca
(`ops.rs` e `material.rs` stanno nella mappa di quasi tutte; `props.rs` è l'oracolo di dieci) a
budget intero — 600 s l'una, `OBIETTIVO=340`: nessun budget scalato — e le altre 19 dell'inventario
col loro budget corto: **43 verdi e un rosso, 648 338 casi corsi, da 1 354 a 20 030**; le due della
quarantena 6 588 e 9 564 casi, la flotta sotto concessioni 5 774, il rigioco 12 539, la via rapida
1 354, la compattazione 8 497; **la suite a 2 048 verde (4 021 s; 555 test passati, 11 ignorati,
0 caduti)**. Il rosso della Fine fase, rifatto correre, non c'è più: il seme del (6) è un caso
fisso che cade sotto ogni dente della correzione. **Il rosso nuovo è il (7)**:
`no_body_text_is_lost`, rossa al 514° s dopo 10 978 casi (nel cancello della Fine fase ne aveva
corsi 1 341, col budget scalato a 48 s), seme `2651872470166719382` — «device 2 LOST the body of …
`MES1EC` … on note … `0091`». *I tre passi* (`docs/caccia.md`; i registri in
`registri/v0700/correttiva/`): ricade su HEAD, deterministicamente (`rosso-no_body-HEAD.log`); cade
su `fase-v0.7.0`, su `775a870` — l'albero di prima della correzione — e su `v0.6.24-beta.1` — la
release pubblica prima, che è anche il tag prima dell'ultima fase che ha toccato i moduli della
proprietà: lo stesso commit, `cbb659c` —, con lo stesso messaggio e il motore verificato dallo
script (`seme-sul-tag.sh`); **c'era già, e non dalla v0.7.0: dichiarato** (`61d9330`), e il seme
che la caccia aveva scritto nel file delle regressioni ne esce, come chiede il cancello. *I fatti*
(la traccia, `traccia-no_body-2651872470166719382.log`: tre dispositivi, 26 giri; sulla nota
nessuna purga e nessuna decisione, e nessun taglio su nessun dispositivo — la correzione di questa
tappa, che vive nella purga di un chiudente e nell'àncora sotto taglio, qui non gira): due `patch`
concorrenti sulla stessa base, `MES1EC` (dispositivo 0) e `MNH626` (dispositivo 2); alla sync vince
`MNH626` e la copia `2TCDWA` porta il testo di `MES1EC`; il dispositivo 2 riscrive la nota con un
attore di classe umana (`B9C6M2`, `user@mcp:…`) e il dispositivo 0 con **lo stesso testo** di
`MES1EC` (`CZ0GTY`, che ha letto il corpo di `MNH626`, non il suo): la copia si chiude — quella
scrittura la contiene, ed è il testimone — e, chiusa senza un'operazione sulla sua id, la sua riga
va via; alla sync vince la mano umana: `CZ0GTY` perde e apre una copia **nuova**, `YEWWV0`, con lo
stesso testo — l'id di una copia nasce dall'hash e dal tempo del suo perdente, e una copia chiusa
con un testimone non si riapre mai —; il dispositivo 2 la cancella (`delete` sulla copia:
`open = 0`, la lapide tiene il corpo). Il giudice, per `MES1EC`: (a) la nota non contiene il testo;
(b) nessuna copia aperta lo porta; (c) cerca un'operazione sull'id calcolato dal **suo** perdente —
`2TCDWA`, che non c'è più — e non su quella che il testo abitava, `YEWWV0`, dove sta il `delete`;
(d) nessuna scrittura dopo l'ha letto. Per `CZ0GTY`, lo stesso testo, è verde: la sua copia è
quella cancellata. **La storia, riscritta a mano** — sette atti dall'API pubblica, senza generatore
(`zz_storia_a_mano_no_body.rs` e `storia-a-mano-no_body.log`, nei registri) — **dà lo stesso
rosso**: verde finché la copia è aperta, rosso appena il dispositivo 2 la cancella. **Il testo non
si perde**: sta nella copia chiusa e in due operazioni del registro; `verify` è verde sui tre
dispositivi e la flotta converge. *La domanda al revisore*: il giudice, in (c), accetta una copia
il cui perdente porta lo stesso testo — come già fa in (b), che guarda il testo e non l'id —,
oppure è la derivazione a non cambiare copia quando il testo è lo stesso. La prima è una correzione
del solo oracolo, senza toccare le regole; la seconda è una regola nuova, e costerebbe le 14.
Proporrò la prima, e la storia a mano, fissata come caso, cadrà finché non sarà decisa. La diagnosi
di un difetto pre-esistente spetta alla fase che lo chiude (`docs/caccia.md`): qui i fatti, non la
cura.

**Il rilascio e la build** (lo decide l'utente: da qui nessun push, nessuna release). Push di
`main` fino al commit degli SHA; tag `v0.7.0-beta.1` sul commit del REPORT; la GitHub
Release; Homun: gli SHA qui sotto e in `per-homun.md` — **tutti i dispositivi insieme**
(`sync/13`), `NOT_GRANTED` nella mappa `DAL_CODE` dell'interfaccia prima di armare il giudice.

**La build sul tag.** Il tag `fase-v0.7.0`, annotato e solo locale, **è ancora su `d761aa8` e va
spostato su `9a7d946`**, il commit del REPORT della tappa correttiva (mai pubblicato: gli SHA del
4 dicembre al mattino, costruiti su `d761aa8`, non valgono più). Lo sposta una persona — il
terminale dell'agente non può cancellare un tag (una regola di permesso), e una forma equivalente
non è stata usata senza il via libera di nessuno —:
`git tag -f -a fase-v0.7.0 -m "fase v0.7.0: gli attori e le concessioni — chi può fare che cosa su quale cella" 9a7d946`.
La build di `9a7d946`, albero pulito (`scripts/build-sha.sh`, che stamperà `(tag: fase-v0.7.0)`
solo dopo lo spostamento; l'addon porta nel marchio il solo commit, quindi gli SHA non cambiano):
`engramma.darwin-arm64.node` 58 728 344 B, `d63a71cb…4eabe4`; `index.js` 36 452 B,
`2c3e6d68…6600f0`; `index.d.ts` 43 494 B, `051318f0…f67b09` (era 33 689 B nella v0.6.24). Rispetto
alla Fine fase cambia il solo `.node` (motore diverso); il contratto JS su quell'addon (`npm test`,
una corsa sola): **78 pass, 0 falliti**. Solo una build su `9a7d946` ridà questi SHA.

**Il disco.** Mai sotto i 13 GB liberi (il 3 dicembre: 16 dopo la seconda caccia e la build
dell'addon, 13 sotto la suite finale — mai sotto i 12): l'incrementale di debug via due volte,
`cargo sweep` tre volte, `cargo clean --profile dev` due, sempre con la cartella esplicita. Il
4 dicembre i due worktree della misura tolti (2,5 GB), `cargo sweep --maxsize 15GB` senza nulla da
togliere. A fine fase **72 GB liberi, `target` 5,6 GB**. Nella tappa correttiva mai sotto i 56 GB
liberi: il worktree del tag `v0.6.24-beta.1` (387 MB, la cella d'oro `v0624-chiusura`) tolto dopo
la generazione; una corsa della suite partita in debug per errore — il risultato del comando era
andato perso, ed è corsa accanto a quella in release — fermata a mano, e
`cargo clean --profile dev` con la cartella esplicita ne ha tolto 8,9 GB; e una seconda suite,
partita per errore accanto a quella pulita, fermata subito: aspettava il lucchetto della build e
non ha corso nulla. Lo stesso errore, poi, con `npm test` — tre corse una accanto all'altra,
fermate e rifatte da sola —: buona la corsa sola. A fine tappa **56 GB liberi, `target` 7,7 GB**.

## v0.6.24 — dalla quarantena si esce solo per decisione, anche annullando

2026-12-01. Base `main` @ `5002c76`; esce come `0.6.24-beta.1`. Schema, registro e contratti
MCP e JS non cambiano (la CLI: `no_effect` in `revert --dry-run --json`, un rifiuto in meno);
**la sync passa a `sync/12`**, tutti i dispositivi insieme, e al primo accesso in scrittura ogni
cella sotto le regole 11 si ricostruisce (come nella v0.6.22). Il resto in `v0624-inventario.md`,
fuori dal repo.

**Il difetto** (`2339631127619409434`, dichiarato nella v0.6.23). A propone P e l'accetta, propone
P2 (correzione di P), B accetta P2 fotografando P `active`; A, che non ha quell'accetto, rimanda P
in coda; annullato anche l'accetto di P2, l'annullamento riscrive la fotografia sopra P: `active`,
coda `reverted`, nessuna decisione dopo. Radice doppia: la fotografia di chi decide
(`target_before` → `restore_target`) e la guardia «mai sopra una correzione umana», letta sul seq.

**La regola (A): la chiusura annullata non ha mai chiuso.** Un `accept` che l'insieme tiene per
annullato non chiude nella metà del bersaglio — metà dominata (come K1): fotografa e consuma lo
slot, nessuno stato; il cancel non scrive sul bersaglio, il suo arrivo lo rimaterializza;
`target_before` resta come traccia. Con lei: **(b)** il cancel di una decisione che ha perso
l'ordine totale non ha effetto (`no_effect`); **(c)** una chiusura scritta dove la nota era viva
non la riapre dal cestino (`LAPIDE_WORDS`); **(d)** chi scrive sopra una lapide torna allo stato
che la nota aveva prima (la fotografia della lapide); **(a)** la guardia del revert legge l'ordine
totale.

**Trovato facendo** (i semi sono casi fissi; i dettagli in `v0624-inventario.md` § 15–21).
(1) **La riga `supersedes` è del solo lato che chiude**: due versioni di (c) la decidevano nella
metà della nota nuova (dalla riga della vecchia «com'è adesso», poi da una fotografia che una
lapide cieca riscrive — caccia `10444437632848138666`), e la riscriveva la lista dichiarata della
nota nuova (caccia `6272777031475219297`). (2) L'oracolo oggetto per oggetto ha trovato due buchi
nella metà del bersaglio (`17cee71`); la caccia, tre rossi di un giudice i cui raffinamenti non
erano nei commit (`5558558`). (3) **Il taglio**: sopra un taglio sulla decisione il payload è via e
il cancel non nominava il bersaglio (il rifiuto di `188f8ee` non scattava mai): la nota restava
chiusa. Ora il cancel la nomina dall'indice e la nota deriva il suo stato — la regola (A) fino in
fondo, tenuta su scelta del revisore; un cancel senza nome (le celle vecchie) non riapre; l'ancora
della proposta non riporta la riga annullata; il cancel locale lascia il bersaglio al suo replay
(caccia `16763048165811052290`). (4) **La parola dell'insieme sulla decisione** (`the_ruling`:
persa, annullata, sta): l'accetto perso chiudeva, il suo cancel toglieva la riga al vincitore, il
rifiuto che sta lasciava la riga dello sconfitto. (5) Sotto il taglio M1 legge ogni chiusura.

**I denti** (`v0624-dente.sh`, fuori dal repo; `dente-5.out`; 18 mutazioni, tutte mordono):

| il pezzo spento | cade |
|---|---|
| `foto`, `foto-guardia` | `foto` da sola: sei test a mano del revert; il caso fisso resta verde (la guardia (a) rifiuta quel cancel alla creazione). `foto-guardia`: **il caso fisso**, col messaggio della dichiarazione parola per parola; sette test a mano |
| `chiusura` | `a_closing_written_over_a_lapide_does_not_reopen_it`; `the_declared_list_does_not_write_the_row…`; la flotta con le decisioni a 512 casi, minimo `15521714211128550772` |
| `riapertura` | `a_write_over_a_lapide_brings_the_note_back…`. Il caso fisso della flotta resta verde: il giudice dichiara l'angolo della lapide cieca, e quella storia dà `active` anche con la regola |
| `perdente`, `guardia` | `a_cancel_of_a_decision_that_lost_the_total_order_moves_nothing`, `the_cancel_of_a_lost_decision_takes_not_the_row…`; `the_guard_of_a_cancel_reads_the_total_order…` |
| `riga`, `riga-preclean` | `the_supersedes_row_is_the_old_sides_word_alone`; `a_supersede_below_the_cut_survives…` e le celle d'oro; sotto `riga-preclean` anche quattro test a mano, tre del taglio, 6 casi su 20 dei semi |
| `riga-ancora`, `riga-cancello` | i due test del cancel attraverso il taglio; `a_new_decision_after_a_cancelled_one_keeps_its_row`, due del revert, tre del taglio |
| `efficace`, `persa`, `rifiuto` | `the_cancel_of_a_lost_decision_takes_not_the_row…`; `an_accept_that_lost_the_total_order_closes_nothing` (sotto `persa` e `rifiuto`) |
| `via-rapida`, `senza-payload` | il seme fisso di `props` e `a_local_cancel_under_a_cut_with_a_copy_file_verifies`; tre test del taglio (questo fra tutti) |
| `lista-dichiarata`, `senza-nome`, `solo-lultima` | `the_declared_list_does_not_write_the_row…` e `the_hunt_seeds_of_v0624_stay_green`; `a_cancel_that_does_not_name_the_target_leaves_the_closing`; `a_cancelled_accept_under_the_cut_reopens_under_a_lost_decisions_shadow` |

**Le prove.** Suite del workspace col seme del CI (128 casi), sul codice del tag: **95
binari, 832 test, 0 caduti, 12 ignorati** (`ENGRAMMA_SKIP_MODEL_TESTS=1`, come nel CI);
`golden_cell` verde, `v043`, `v0612` e `v0621-lapide` comprese. Contratto JS sull'addon
della versione (`npm test`): **71 pass, 0 falliti**. `cargo fmt --all --check` e `cargo
clippy --all-targets --locked -- -D warnings` puliti a ogni commit di codice e sul codice
del tag. **Flotta con le decisioni e giudice di M3 verde a 512 in debug, 2 048 e 4 096 in
release** (`t4-flotta-*.log`). `engramma-embed` non è corsa da sola coi modelli veri: la
fase non la tocca.

**La caccia** (`CACCIABASE=5002c76`, quattro corse). La prima, ferma al primo rosso
letto: 8 verdi, 4 rossi — la riga (1) e il giudice (2). La seconda, sul codice
corretto: 31 verdi, 2 rossi, nessuno sul tag — (1) in due forme nuove; corretti
(`dbaf9ec`). La terza, su quel codice: **32 verdi, 1 rosso che cade sul tag** — la
famiglia del taglio di `open-defects.txt`, seme `16922671521162889620`, dichiarato
(`d192c46`). La quarta, sul codice del tag (`d192c46`, 6 758 s): **33 proprietà
verdi e la suite a 2 048 verdi — 0 rossi.** I semi delle corse che hanno corretto
qualcosa sono casi fissi (`the_hunt_seeds_of_v0624_stay_green`, più il seme del cancel
locale in `props`).

**Il rilascio.** Push di `main` (fino al commit degli SHA); tag `v0.6.24-beta.1` sul
commit del REPORT (`release.yml`); la GitHub Release come per le altre; Homun: gli SHA
qui sotto e in `per-homun.md`, **tutti i dispositivi insieme** (`sync/12`) — al primo
accesso ogni cella ricostruisce le sue note dalle operazioni, una volta.

**La build sul tag.** Il tag `fase-v0.6.24`, annotato e solo locale, punta a
`cbb659c`. `scripts/build-sha.sh` col repo sul tag (costruisce su `cbb659c`):
`engramma.darwin-arm64.node` 51 361 896 B, `2dd6ad02…8069cf`; `index.js`
36 463 B, `d6764de2…7f3b61`; `index.d.ts` 33 689 B, `ef15b80f…ba6ded` (invariato
dalla v0.6.22). Il tag resta lì: questo commit è sola documentazione. L'addon
porta nel marchio il commit della build (`ENGRAMMA_BUILD_COMMIT`), e solo una
build su `cbb659c` ridà questi SHA.

**Il disco.** Mai sotto i 63 GB liberi. Da inizio tappa 2 (94 GB liberi, `target` 7,3 GB) a
fine quarta caccia `target/` è cresciuta a 18 GB: le build di debug e release della fase, il
worktree dei denti. `cargo sweep --maxsize 15GB` con la cartella esplicita (punto 7) ne ha
tolte 7 GB; le due cartelle di `relay_cli.rs` sono andate con `cargo clean` a cartella
esplicita. A fine fase **88 GB liberi, `target` 13 GB**.

## v0.6.23 — la scrittura dell'agente sopra la parola dell'umano

2026-11-29. Base `main` @ `8c31360`; esce come `0.6.23-beta.1`. Schema,
registro e contratti MCP e JS non cambiano (lo stesso `PROPOSAL_REJECTED` per
due forme in più); **la sync passa a `sync/11`**: i dispositivi si aggiornano
insieme. Il resto in `v0623-inventario.md`, fuori dal repo.

**Il difetto** (`13103449842763331214`, dichiarato nella v0.6.22). Due mani
scrivono sul corpo di una nota e la più nuova vince; un agente riscrive sopra
di lei, poggiando sul testo visibile. La chiave del vincitore leggeva l'autore
della testa sola: la scrittura dell'agente perdeva il peso della parola su cui
poggiava e perdeva contro la mano che quella parola aveva già battuto. La nota
tornava al testo più vecchio; il testo dell'umano e quello nuovo sparivano
dalle righe e `verify` restava verde. **Nel seme le due mani sono umane
entrambe** (`user@mcp:…` è umana per il motore: la prima gara la decide
l'orologio): la spec diceva «un umano e un agente»: la radice sì, il chi no.

**La regola: la riga più forte** (`e2529c1`). Due teste si confrontano alla
loro biforcazione (l'antenato comune più vicino; nulla se non condividono un
passato) e vince quella la cui riga, sotto la biforcazione, porta la chiave
`(classe, hlc, op_id)` più alta fra le **parole** della nota: la nascita e
ogni patch — del corpo o del solo titolo, perché sotto il taglio una patch non
dice quale fosse, e la forza di una riga non deve dipendere dal taglio (una
scelta detta: la regola approvata diceva «scritture del corpo»). Il vincitore
batte tutte le altre. **La prova che è un ordine** apre `conflicts.rs`: le
`base` formano una foresta; su tre teste due delle tre biforcazioni coincidono
e la terza sta sotto, e da qui nessun cerchio — un torneo i cui tre giocatori
sono in ordine è un ordine. La tiene `conflict_line.rs` su foreste generate,
contro un riferimento riscritto da capo: una testa batte tutte, qualunque sia
l'ordine di confronto e delle righe. Casi fissi: la base che manca, il doppio
importo (righe intere: decide la parola umana più nuova), tre teste dove la
classe ereditata — la regola (A), ciclica nel 2,9% delle foreste e contro D2
nel 17,6% — girerebbe in cerchio, una patch del solo titolo che conta e non
vince mai. Nessuno dei casi R1–R4 cambia. **Trovato facendo:** nella prima
versione della proprietà l'id dell'operazione era la posizione della riga — il
banco, non la regola.

**Il fratello** (`ed85410`, `99cc816`). Un rifiuto che sta è la lapide della
sua proposta, qualunque lapide venga dopo: ogni scrittura — corpo, titolo,
stato — è rifiutata alla creazione (`PROPOSAL_REJECTED`) e arriva senza
effetto; un `delete_note` sopra la proposta atterra e non la riapre. Era la
strada intorno alla v0.6.22: da lì atterrava di nuovo tutto, il corpo
compreso. E nulla che non ha avuto effetto si mette in mezzo al revert (§ 8.5,
la lettera cambiata): le parole che il rifiuto ha trattenute e la lapide sopra
il cestino non lo bloccano più — prima una proposta così non si scriveva né si
annullava. I quattro test della v0.6.22 che fissavano il contrario, riscritti;
il contratto JS con loro (`ad1396d`).

**I denti** (`v0623-dente.sh`, fuori dal repo; i semi letti dall'uscita):
- **`riga`**, la chiave di oggi in `winner_and_candidates`:
  `the_fast_path_equals_the_derivation` cade al primo caso del seme del CI
  (interno `10393729187455219830`), minimo `0`;
  `the_strongest_line_wins_whatever_the_order` al minimo
  `2015967044096290590`. Cadono con loro `the_declared_defect_of_v0622_…`,
  `the_fast_path_seeds_stay_green`,
  `the_regressions_of_the_tuple_era_stay_green` e sei casi fissi di
  `conflict_line`; resta verde `a_newer_human_word_still_wins`.
- **`rifiuto`**, senza «un rifiuto che sta»: cadono i quattro test del
  fratello in `no_effect_on_arrival`, l'unità
  `a_write_after_a_decision_takes_the_derivation` e
  `the_fast_path_seeds_stay_green` (il seme fisso `15701806038083772180`).
- **`revert`**, senza l'esclusione: cade
  `a_word_the_refusal_holds_does_not_stand_in_the_way_of_the_revert`, e nulla
  altro.

**Le prove.** Suite del workspace col seme del CI (128 casi), in tre parti per
il disco, prima di `2ee99c0`: **95 binari (77 + 18), 808 test, 0 caduti, 12
ignorati** (`ENGRAMMA_SKIP_MODEL_TESTS=1`, come nel CI). Dopo `2ee99c0` (la
versione; `verify.rs` fissava 10 regole) e `d19b2b4`: rifatti `verify` e
`version`, verdi, e `properties_inventory`; caccia, JS ed embed dopo, sul
codice del tag. `golden_cell` verde, `v043` (`migration_v043`) e
`v0621-lapide` (`catch_up`) comprese. `engramma-embed` da sola, coi modelli
veri: 36 passati. Contratto JS sull'addon del tag (`npm test`): **71 pass, 0
falliti** (`PROPOSAL_REJECTED` per il titolo, lo stato e sopra un `delete`).
`cargo fmt --all --check` e
`cargo clippy --all-targets --locked -- -D warnings` puliti a ogni commit di
codice, e di nuovo sul codice del tag.

**La caccia** (`CACCIABASE=8c31360`, 34 proprietà, le 19 toccate, 6 767 s): 33
verdi, 319 312 casi (`the_strongest_line…` 20 000, `the_fleet_converges`
2 073, la flotta con le decisioni 1 403, la strada veloce 502); **un rosso**,
`quarantine_exits_only_by_decision` sul seme `2339631127619409434` (al 671°
caso): «la decisione annullata … non basta». Lo smistamento nei tre passi di
`docs/caccia.md`: cade su HEAD, su `fase-v0.6.22`, su `fase-v0.6.21` e su
`v0.6.20-beta.1` (motore verificato) — **c'era già, dichiarato** (`d19b2b4`).
La suite a 2 048 si è fermata al limite di tempo, rosso sullo stesso seme.

**Da non dimenticare.** **Una proposta attiva senza una decisione nuova**
(dichiarato, quel seme). A accetta P e propone una correzione P2; B accetta P2
(la decisione fotografa il bersaglio P `active`); A, che non ha ancora
quell'accetto, annulla l'accetto di P, che torna in coda; poi A annulla
l'accetto di P2: `reopen_target` (`cell/ops.rs`) riporta P allo stato
fotografato, qualunque cosa sia venuta dopo — il ritorno in coda di P stesso.
P è `active` con la coda `reverted`, `verify` verde: nessun testo perso, è M3,
«dalla quarantena si esce solo per decisione», a non valere. Non è la famiglia
del taglio: è la famiglia del revert, in una terza forma. Dall'API del nucleo
e dalla CLI (`engramma revert`), non dal binding JS. Lo chiude la fase che lo
prende: un test a mano di questa storia, e in `reopen_target` chiedersi se il
bersaglio è ancora in quello stato.

**Il rilascio.** (1) Push di `main` (fino al commit degli SHA). (2) Tag
`v0.6.23-beta.1` sul commit del REPORT (`release.yml`). (3) La GitHub Release
come per le altre. (4) Homun: gli SHA qui sotto e in `per-homun.md`, **tutti i
dispositivi insieme** (`sync/11`); la prima apertura dopo l'aggiornamento
ricostruisce ogni nota dalle sue operazioni, una volta (come per la v0.6.22:
3,1 s su 10 000 note); l'ALPN dei test di Homun, se fissato, va cambiato.

**La build sul tag.** Il tag `fase-v0.6.23`, annotato e solo locale, punta a
`26f7212`. `scripts/build-sha.sh` col repo sul tag (costruisce su `26f7212`):
`engramma.darwin-arm64.node` 51 339 400 B, `9f6f3d2e…404906`; `index.js`
36 463 B, `b3562c28…e6aaec`; `index.d.ts` 33 689 B, `ef15b80f…a6ded`. Il tag
resta lì: questo commit è sola documentazione. L'addon porta nel marchio il
commit della build (`ENGRAMMA_BUILD_COMMIT`), e solo una build su `26f7212`
ridà questi SHA.

**Il disco.** Sotto i 12 GB per quasi tutta la Fine Fase. Dai 13 GB di fine
tappa 1 agli 8,9 GB dell'inizio della caccia `target/` è rimasta a 1,8 GB:
circa 4 GB sono spariti fuori dal repo. Sopra, le build della fase, una per
volta e pulite dopo: **minimo 5,4 GB liberi** (la suite di `engramma-embed` in
debug). A fine fase 8,0 GB liberi, `target` 0,86 GB — la cache del triplet
dell'aggancio, che `cargo clean --profile` non vede e che non si tocca senza
un profilo. `cargo sweep --maxsize 15GB`: niente da togliere.

## v0.6.22 — un'operazione che arriva non si rifiuta per lo stato

2026-11-29. Base `main` @ `e770b49`; esce come `0.6.22-beta.1`. Schema,
registro e contratti MCP e JS non cambiano (un `e.code` in più); **la sync
passa a `sync/10`**: i dispositivi si aggiornano insieme. Il resto (inventario,
semi, denti, smistamento dei rossi) in `v0622-inventario.md`, fuori dal repo.

**Il difetto** (`f724407` … `eec8ea4`). `apply_confirm` rispondeva `Invalid`
su una nota non in quarantena, e all'arrivo l'operazione non entrava nel
registro: due registri per sempre, `verify` verde su entrambi; dieci forme.
Oggi ogni `apply_*` risponde `Applied { Whole, Held, Trimmed }`: all'arrivo
l'operazione resta, la creazione locale controlla la precondizione. Le regole
(DESIGN § 4.3): **mai il testo**; **per metà**; **ciò che manca aspetta**;
**la lapide vince** — il rifiuto è la lapide della proposta, mai del bersaglio.

**La proiezione versionata.** Lo stato derivato è una cache del registro
(`meta.derived_rules`): al primo accesso in scrittura ogni nota che è
proiezione delle proprie operazioni si ricostruisce, una transazione per
nota — 3,1 s una volta su 10 000 note; `verify` apre «così com'è» e dice che
la cella aspetta. Un fantasma (J2) e le copie di conflitto restano («tutte»
alla lettera li cancellava: cinque rossi, `605e2b1`). Limite: il taglio di
compattazione di un motore vecchio.

**Il giudice della scrittura locale e `PROPOSAL_REJECTED`** (tappe 4 e 5).
Dopo ogni scrittura locale Ok, il corpo scritto è quello della nota o di una
copia aperta (`08220ee`), senza eccezioni. L'ultima forma muta, la riscrittura
su una proposta rifiutata, ora è rifiutata alla creazione: `PROPOSAL_REJECTED`
(`e94c11c`, `79f3b34`); all'arrivo resta senza effetto, e si torna indietro
solo annullando la decisione. La copia di conflitto non ha un code: la
scrittura sulla copia atterra e la prende.

**Le prove.**
Suite col seme del CI: **verde — 94 binari, 795 test, 0 caduti**
(12 ignorati), in debug e in due parti per il disco, su `e103993`; dopo, soli
script, documenti, una dichiarazione e un test ignorato: rifatto il binario
toccato (`convergence`), verde. `golden_cell` con la `v043` verde.
Contratto JS sull'addon del tag: **70 pass**, 0 falliti
(`PROPOSAL_REJECTED` ha il suo test).
`put_bench` a macchina ferma: nuove 3 544, riindice 2 485, riscritture 2 480
(v0.6.21: 3 492 / 2 453 / 2 443; col carico altrui la misura oscilla del 18%).
I denti (2 048 casi): `muto` `1495774915980506753`, `bersaglio` `0`,
`confirm` `10170600169052268956`, `lapide` `10720226424374139189`, `accetto`
`9396441343043329870` — sotto ognuno cade la proprietà col minimo del suo
seme, e il suo caso fisso.
La caccia (`CACCIABASE=fd50fc0`, le 19 proprietà toccate, 4 752 s):
17 verdi, 87 500 casi; due rossi smistati — la famiglia del taglio
(`386298494626352986`, dichiarato) e il difetto qui sotto.
**Il banco della flotta** (`c6c8b12`): la seconda scrittura del dispositivo 0
cadeva con l'id dell'init e i bracci la buttavano — nessuna storia l'ha mai
tenuta; corretto, e ogni seme fisso è cambiato. **Trovato facendo, corretto
qui:** la testa di una nota chiusa, due semi a occhio, un dente che non
mordeva, il rifiuto lapide del bersaglio, la ricostruzione che cancellava il
fantasma.

**Da non dimenticare.** (1) **Un agente sopra la riga dell'umano**
(dichiarato, `13103449842763331214`): su una nota il cui conflitto aperto ha
vinto l'umano, la riscrittura dell'agente poggiata sul testo dell'umano
risponde Ok e fa vincere l'altra riga dell'agente; il testo dell'umano e
quello nuovo spariscono dalle righe, `verify` verde. Precede la fase (stesso
output a mano su `fase-v0.6.21` e `v0.6.20-beta.1`): si corregge nella
v0.6.23; il testo resta nel registro (`history` lo elenca, `restore` lo
riporta). (2) **Una patch del solo titolo, o uno stato, sopra una proposta
rifiutata** riaprono la riga con la coda `rejected`: stessa famiglia, v0.6.23.
(3) **I registri delle cacce hanno cambiato casa**: un `cargo clean --target`
senza profilo ha vuotato `target/` con i registri di dieci giorni (i numeri
restano nei REPORT); da `c511ebb` stanno in `.caccia/`. **Dichiarato:** la
nota `external` confermata non si patch-a.

**Il rilascio.** (1) Push di `main` (fino al commit degli SHA). (2) Tag
`v0.6.22-beta.1` sul commit del REPORT (`release.yml`). (3) La GitHub Release
come per le altre. (4) Homun: gli SHA qui sotto e in `per-homun.md`, **tutti i
dispositivi insieme** (`sync/10`); la prima apertura dopo l'aggiornamento
costa circa 0,3 ms a nota; l'ALPN dei test di Homun, se fissato, va cambiato.

**La build sul tag.** Il tag `fase-v0.6.22`, annotato e solo locale, punta a
`7e0c18e`. `scripts/build-sha.sh` col repo sul tag (costruisce su
`7e0c18e`): `engramma.darwin-arm64.node` 51 340 344 B, `00b6d9ad…ca3838`;
`index.js` 36 463 B, `5406ae62…ba4189`; `index.d.ts` 33 689 B,
`ef15b80f…ba6ded`.

**Il disco.** Minimo in fase 11 GB liberi (le due cartelle di build di
`relay_cli.rs`, 4,3 GB, che i test della CLI ricreano: tolte a ogni corsa).
A fine fase 14,2 GB liberi, `target` 0,9 GB — la cache del triplet
dell'aggancio, che `cargo clean --profile` non vede e che non si tocca senza
un profilo. `cargo sweep --maxsize 15GB` (punto 7) non aveva più niente da
togliere.

## v0.6.21 — l'inserimento torna vicino alla v0.4.3, e il lotto

Data: 2026-11-28. Base `main` @ `5d59762`. Esce come `0.6.21-beta.1`;
schema, formato del registro e protocollo della sync non cambiano
(schema 24, `sync/9`). Le misure per intera sono in `v0621-misure.md`.

**Le misure** (`put_bench`, mediana di tre corse, load sotto 4; in
parentesi il tempo per nota contro la v0.4.3; il lotto su `822d60c`):

| | nuove | riindice (stesso corpo) | riscritture (corpo cambiato) |
|---|---:|---:|---:|
| `fase-v0.4.3` | 3 929 | 3 664 | 3 603 |
| `fase-v0.6.20` | 3 414 (+15%) | 2 120 (+73%) | 0,39 (×9 220) |
| **`0.6.21-beta.1`** | **3 492 (+12%)** | **2 453 (+49%)** | **2 443 (+48%)** |
| in un lotto (`putNotes`) | 8 333 (−53%) | 4 379 (−16%) | 4 341 (−17%) |

Obiettivi: nuove entro il +30% — **entro**; riscritture entro il +50% —
**entro in questa misura, sull'orlo**: le tre misure del codice finale,
col carico dell'altra sessione, vanno da +48% a +56% (corpo cambiato) e
da +49% a +57% (ri-indicizzazione). Il commit di prima della lista
bianca, misurato subito dopo, dà lo stesso.

**Profilo e diagnosi.** Sulla `fase-v0.6.20`: nuove — il commit 57%,
`detect_lang` 21%, il prezzo accettato della v0.6.1; ri-indicizzazione —
commit 42%, **derivazione 17,5%** (83 µs a nota, a ogni scrittura locale
dalla v0.6.4); riscritture — **2,5 s a `put`**, dalla v0.6.4
(`needs_replay` rifà il replay intero) e dalla v0.6.10 (la potatura dei
tag quadratica in ogni replay). Il costo sta in quelle due fasi; sul
codice finale resta soprattutto il commit (47%). Il «3×» di Homun non sta
nel `put` del motore: la sua sessione ricontrolla la sua misura.

**Le correzioni.** La **potatura dei tag** (`4025938`): i tag della nota e
i loro prefissi, cercati sull'indice per intervallo; chiude anche un
difetto di `verify` dopo una purga. La **strada veloce** (`44c074c`,
`96de265`, `3be61a0`): la scrittura del corpo su una nota le cui
operazioni formano una catena sola, di cui è la punta, non paga la
derivazione — e dal `3be61a0` solo se **ogni** operazione della nota è
`put_note` o `patch_note`: la lista è bianca. Il **lotto**
(`d9abae9`, `f9c2180`, `822d60c`): `Cell::put_notes` e
`cell.putNotes(notes)`, una transazione, un'operazione per nota col
contratto di `put`; una nota non valida o un id ripetuto rifiutano il lotto.

**I denti** (ogni seme verde sul codice buono): strada veloce, la lista
nera al posto della bianca `2260491530756164319`, catena e copie aperte
spenta insieme `18208743157142274220`; le due condizioni da sole non la
fanno cadere in 128 casi: la catena le implica. Lotto, senza la
derivazione in fondo `80942368539777860`, con le operazioni in ordine
contrario `34250377`. Potatura: il seme `13144595116571598162` resta
verde anche con ogni potatura spenta — i testimoni sono i nove test di
`tags_derived.rs`.

**Le prove.** Suite del workspace col seme del CI: verde, 91 binari, 748
test, 0 caduti (12 ignorati). `golden_cell` verde, la `v043` pure
(`migration_v043`). Contratto JS sull'addon di `3be61a0`: 69 pass. `fmt` e
`clippy` puliti. **La caccia** (`CACCIABASE=5d59762`, budget di default):
6 954 s, 32 proprietà, **0 rossi**, la suite a 2 048 casi verde.

**Il rosso della caccia.** La prima caccia lo trovò:
`quarantine_exits_only_by_decision`, seme `15701806038083772180`, nato da
`44c074c`. La radice: la lista nera delle operazioni «pesanti» lasciava
passare ogni tipo che cambia lo stato fuori dal corpo — `decide` — senza
giudizio; e la sonda della lapide leggeva la riga dopo la scrittura, con
la patch che aveva già rianimato la nota. La forma: una proposta rifiutata
qui, la patch del suo corpo scritta là dove solo il rifiuto era arrivato.
Correzione: la lista bianca; la proprietà ora genera decisioni e consegne
interrotte, con quel seme per caso fisso.

**Da non dimenticare.** `needs_replay` ha ancora un falso positivo: una
scrittura col corpo cambiato fuori dalla strada veloce rifà il replay
intero (lo stato è giusto, il tempo no). Un caso aperto per la caccia: se
la mano concorrente arriva dopo lapide e riapertura scritte alla cieca,
dal merge non nasce nessuna copia, e quel testo non sta da nessuna parte
(identico su `fase-v0.6.20`; scenario in `v0621-h1-scenari.rs`). E, dal
generatore nuovo: una `confirm` può essere rifiutata all'arrivo dove la
nota non è in quarantena, e non atterra lì.

**Per il revisore: la sequenza del rilascio.** (1) Push di `main` (fino
al commit degli SHA). (2) Tag `v0.6.21-beta.1` sullo stesso commit
(`git tag -a … && git push origin v0.6.21-beta.1`): fa partire
`release.yml`. (3) La GitHub Release come le prima, corpo dal CHANGELOG.
(4) Per Homun: agganciare `0.6.21-beta.1` (gli SHA qui sotto e in cima
a `per-homun.md`); il backfill prende `cell.putNotes`.

**La build sul tag.** Il tag `fase-v0.6.21`, annotato e solo locale, punta
a `e8315da`. `scripts/build-sha.sh` col repo sul tag (costruisce su
`e8315da`): `engramma.darwin-arm64.node` 51 317 912 B, `2e288d30…884e5b`;
`index.js` 36 463 B, `78e5087c…50be9`; `index.d.ts` 33 689 B,
`ef15b80f…a6ded`. Contratto JS sull'addon del tag: **69 pass**, dopo
`ce0ab3b` (G2 aveva la presunzione di H1: caduto una volta sul tag).

**Il disco.** A fine fase 33 GB liberi, `target` 9 GB, e 36 dopo le due
cartelle di `relay_cli` (3,7 GB): `cargo sweep --maxsize 15GB` (punto 7)
non aveva più niente da togliere. Il minimo in fase: 12 GB — tre `sweep`
(18 GiB) e la cache incrementale di debug (20 GB), a mano: `sweep` non conta.

## v0.6.20 — la storia di prima della v0.6 migra come una sequenza

Data: 2026-11-27. Base: `main` @ `0ffe315` (la `0.6.19-beta.1` più la
regola della pulizia). Esce come `0.6.20-beta.1`. Una correzione sola,
fatta dal revisore: il difetto l'ha trovato la sessione di Homun
agganciando la 0.6.19, prima di qualsiasi rilascio di Homun.

### Il difetto

Una cella scritta dal motore della v0.4.3 (schema 12: nessuna `base`,
nessuna firma), aperta dal motore di oggi, faceva nascere una **copia di
conflitto per ogni riscrittura**. La derivazione dei conflitti
(`conflicts.rs`, v0.6.4) legge una scrittura senza `base` come una
**radice**: tutte le riscritture di una nota pre-v0.6 erano radici,
concorrenti fra loro. E la regola «vince la mano umana» rimetteva il corpo
vecchio dell'utente sopra quello più nuovo del bot, con la riscrittura del
bot in quarantena. La migrazione v15 dice «sequential by declaration», ma
nessun codice lo faceva valere. Nessuna cella d'oro aveva una storia
pre-v0.6 con riscritture: le celle d'oro partono dalla v0.6.8.

### La correzione, in due passi

**Il primo passo** (`26b8e4f`) diceva: una scrittura senza `base` e
**senza firma** è stata scritta su questa copia, e quindi è pre-v0.6. In
produzione è vero: il gate della sync (`engramma-sync/src/arrival.rs`)
accetta un'operazione senza firma solo sotto un `adopt`, cioè la storia di
un dispositivo solo. Ma il core da solo non lo impone, e **la caccia l'ha
preso**: `no_body_text_is_lost`, seme `3828773795759282483`, «device 0
LOST the body …». Il banco di convergenza fa viaggiare tra dispositivi
creazioni concorrenti senza firma, e la regola le legava: un corpo
spariva. Verde su `0ffe315` e su `fase-v0.6.17`, quindi nato dalla
correzione.

**Il secondo passo** (`d2f98a5`) rende la regola esplicita nel
core. La catena senza firma vale solo in un'**era senza firma
dichiarata**:
- la migrazione v15, quando migra una storia pre-v0.6, scrive in `meta`
  la chiave locale `pre_v06_seq`;
- su una copia che riceve con la sync, vale l'`adopt`, che copre proprio
  quelle operazioni;
- i rigiochi di `verify` e dell'oracolo di ricostruzione copiano il segno
  (senza, `verify` ricavava di nuovo le copie e falliva sulla cella
  migrata giusta).

Una cella nata nella v0.6 non ha era senza firma: le sue scritture senza
`base` restano radici, chiunque le abbia ingerite. Lo schema non cambia,
e l'identità delle operazioni non si tocca (riscrivere le `base` avrebbe
cambiato i `content_hash`).

**La cella d'oro `v043.sqlite`**, scritta davvero dal motore del tag
`fase-v0.4.3` (`examples/make_golden_cell_v043.rs`, da un worktree del
tag, dati sintetici): utente e bot riscrivono le stesse note, con patch,
put e una patch del solo header. `tests/migration_v043.rs` è rosso senza
la correzione («sequential rewrites are not conflicts: [ConflictInfo …
homun:bot-01 … quarantined: true …]») e verde con: nessuna copia, ogni
nota tiene l'ultima scrittura, `verify` passa, e anche una scrittura nuova
sopra la storia migrata non fa nascere copie.

**Una cella già aperta da un motore 0.6.x** tiene lo stato derivato
sbagliato. Provato col binario di `3fb62c7`, che ha la derivazione della
0.6.19: aprendo `v043.sqlite`, `conflicts` mostra tre copie e la nota 1
dice «Torino». Il motore nuovo la apre, e `verify` **fallisce**
(«replay=false», Milano contro Torino): il registro è giusto, e il
difetto non è più muto. Nessuna riparazione automatica, perché nessuna
release di Homun ha distribuito un motore 0.6.x: le release sono tutte
bloccate su `fase-v0.4.3` (verificato dalla sessione di Homun, compresa
la cartella dati vera). Il caso resta nel CHANGELOG, tra i Known issues.

### Le prove

Suite del workspace col seme del CI, sulla correzione finale: **verde,
89 binari, 727 test, 0 caduti** (12 ignorati). `fmt` e `clippy` puliti.
La caccia (`CACCIABASE=0ffe315`, budget di default,
`target/caccia/20261127-135604`, 99 minuti): **0 rossi**, verdi le 30
proprietà, le 16 toccate fra 1 452 e 20 003 casi, la suite a 2 048 casi
verde. Le quattro della convergenza comprese, e `no_body_text_is_lost`,
che aveva preso il primo passo. Contratto JS e SHA:
in «La build sul tag».

### Per Homun

Agganciare `0.6.20-beta.1` (gli SHA in cima a `per-homun.md`), rifare le
celle di prova dalla cella d'oro v0.4.3, e l'`it.fails` di
`migrazione-v043.test.ts` diventa verde.

### La build sul tag

Il tag `fase-v0.6.20`, annotato e solo locale, punta al commit della
REPORT. `scripts/build-sha.sh` col repo sul tag (costruisce su
`327857e`): `engramma.darwin-arm64.node` 51 257 272 B, SHA256
`6c6ae78a…77c363b9`; `index.js` 36 463 B, `5c6b9b6a…e1782485`;
`index.d.ts` 32 673 B, `b1807110…9996b9a`, identico alla v0.6.19.
Contratto JS sull'addon del tag: **67 pass**. Cambiano il `.node` (il
motore e la versione) e `index.js` (la versione); l'API del binding no.

## v0.6.19 — la CLI parla inglese

Data: 2026-11-27. Base: `main` @ `a5a61f2` (la `0.6.18-beta.1`). Esce come
`0.6.19-beta.1`. Tema: tutto quello che un utente, un client o uno
sviluppatore legge è in inglese — la CLI, la pagina di revisione, il server
MCP e le pagine OAuth, la prosa del core, i rifiuti di sync e di vault, gli
errori del binding Node. Il motore cambia in un punto solo, il revert di
un rifiuto (qui sotto, «La caccia»); niente misure (docs/fasi.md). Tre tappe col revisore in mezzo: l'inventario e il cancello,
la traduzione, la chiusura. I codici restano identici: `e.code`, gli exit
code, le chiavi e i valori enumerati del JSON, i codici OAuth.

### L'inventario e i conteggi

| Dove | L'inventario | Tradotti |
|---|---:|---:|
| `engramma-cli/src` (5 file) | 318 | 318 |
| `engramma-mcp/src` (3 file) | 67 | 73 |
| il core (5 file) | 17 | 17 |
| `engramma-sync/src` (7 file) | 60 | 62 |
| `engramma-vault/src` | 19 | 17 |
| `engramma-node/src` | 46 | 46 |
| messaggi dei lock (sync, binding) | 25 | 27 |
| **In tutto** | **552** | **560** |

Fuori inventario, tradotti lo stesso: cinque descrizioni OAuth (`oauth.db`
al posto di una frase), un esempio di schema, due righe di traccia, due
messaggi di lock; le due voci di vault che mancano sono il suffisso
`.conflitto`, che resta. I test: 22 file cambiati (il cancello, 12 della
CLI, 3 del core, 1 di sync, 2 di vault, 3 JS); ogni asserzione segue la
parola inglese equivalente, nessuna indebolita.

Il cancello (`crates/engramma-cli/tests/english.rs`): sulla base **130
superfici su 159 in italiano** («inizializzato: …», «aggiunta: …»), verde
ora, **132 lette** — il totale cala perché una pagina con la lingua
sbagliata contava doppio, e il verde ora dice quante ne ha lette.

### Le decisioni del revisore, e i difetti

- La prosa che diventa dato (le ragioni nel registro) è inglese per le
  decisioni nuove; le celle vecchie tengono l'italiano e `decisions` lo
  mostra. Il primo dispositivo si chiama `laptop`.
- La pagina: `lang="en"`, le route inglesi, le vecchie GET in 308, le POST
  e i campi solo rinominati; i dati di prova in inglese; le tre promesse
  nel cancello; i tre testi che il cancello non vede, a mano.
- **`via` è un valore enumerato del contratto** (`sync run --json` e
  `via?: string` del binding), non prosa: la traduzione
  l'aveva fatto diventare `direct`. Ora il JSON e il binding tengono
  `"diretta"` per sempre, la riga per umani dice `direct`, e due test lo
  fissano (nella CLI e in `unsent.rs`). Il CHANGELOG non lo nomina: non
  cambia.
- **I tre difetti dell'inventario (§11), corretti.** §11.7: la pagina delle
  decisioni rendeva il markup di un URL — il blocco ora nasce nel server
  (`Review::flash`), mostrato una volta, con il test del `<b>` escapato.
  §11.9: il servizio sync riconosceva il rifiuto SAS dalla parola
  «rifiutata» — variante tipata `Error::SasRefused`, con test. §11.6:
  `/token` rispondeva `oauth.db` come codice — `server_error`. Di
  passaggio: i 43 spazi (§11.8) e 18 in `service.rs`; due commenti del
  binding che finivano nell'`index.d.ts` in italiano.

### Cosa resta italiano, e perché

- **Dati salvati**: `conflitto` (tag, relazione del grafo, motivo nel
  registro) e il suffisso `.conflitto`: tradurli sarebbe una migrazione.
- **Valori enumerati del contratto**: `via` vale `diretta` o `relay`.
- **Dello stemmer e dei codici**: le stopword di `text.rs` e le parole dei
  codici di abbinamento (`words.rs`): cambiarle cambia il protocollo.
- **Le ragioni che la beta ha già scritto** nei registri delle celle
  vecchie; **il nome dell'utente** (note, celle, dispositivi, etichette).
- **I documenti italiani** (`DESIGN.md`, `sync.md`, `node.md`, `mcp.md`):
  il glossario di `docs/cli.md` fa da ponte.

### Le prove

Suite del workspace col seme del CI (`PROPTEST_RNG_SEED=20261124`):
**verde — 88 binari, 726 test, 0 caduti** (12 ignorati: il difetto a due
dispositivi della v0.6.14 non lo è più); in essa il cancello verde (132 superfici) e
`golden_cell` verde. Contratto JS del binding, sull'addon ricostruito:
**67 pass, 0 falliti**. `cargo fmt --all --check` e `cargo clippy
--all-targets --locked -- -D warnings` puliti.

**La prova sul binario** (release, cartella temporanea, dati sintetici
inglesi: Dijkstra, Liskov, Thompson; le proposte le fa l'assistente, la
CLI non propone). Le scene delle catture del sito, uscita accorciata:

```console
$ engramma search shortest
1. [active] Dijkstra and shortest paths (XBG084V2)
   score 1.0000 (raw 0.6500)
   lists: text
   terms: shortest
   BM25 rank: 1
   support: strong
   graph weight: 0.35 (gap 0.00)
   validity: always → now
   source:
$ engramma verify
log verified: 4 operations, hash chain, reconstruction and FTS index in place
$ engramma proposals
[queued] B04M2TDB mcp:claude-code — Rob Pike co-wrote the Go book with Ken Thompson.
      reason: the user said so in this chat
$ engramma proposals accept 01M8D07A4614ATFQBRB04M2TDB
accepted: 01M8D07A4614ATFQBRB04M2TDB
vectors pending: the note is embedded by `engramma embed`
$ engramma decisions
WHNJC57E  accept  user@cli  2026-11-26T22:39:37Z
      proposal B04M2TDB
      why: accepted from the CLI
$ engramma revert 01M8D07A5DRZHWJAXHWHNJC57E --dry-run
would revert: the proposal goes back to the queue: B04M2TDB
$ engramma verify
log verified: 7 operations, hash chain, reconstruction and FTS index in place
$ engramma revert 01M8D07A5DRZHWJAXHWHNJC57E
reverted: the proposal goes back to the queue: B04M2TDB
$ engramma proposals accept 01M8D07A8CDYK9KQNQAVDATKD4
engramma: correction rejected: 01M8D07A2A34PNM1ZQPFTAPRMA is not the current version — already corrected by 01M8D07A88RDJME78Q588SDE64 — reject the proposal (`engramma proposals reject <id>`) or propose again on the current note (01M8D07A88RDJME78Q588SDE64)
   (exit 4)
$ engramma revert 01M8D07A8QSCZEZZQ9XY8HPW46 --yes
reverted: the proposal goes back to the queue: 588SDE64
$ engramma proposals accept 01M8D07A8CDYK9KQNQAVDATKD4
accepted: 01M8D07A8CDYK9KQNQAVDATKD4
```

Il dry-run risponde e `verify` conta 7 operazioni prima e dopo; il revert
subito dopo riporta la proposta in coda; la seconda correzione esce 4 e
resta in coda; annullata la prima, la seconda accetta. **Difetto trovato e
dichiarato** (CHANGELOG, Known issues): `explain.source` esce vuoto nella
ricerca senza modello — la riga `source:` qui sopra — mentre `note.source`
vale `user`. C'era già nella beta; la causa nel core non è stata cercata.

### La caccia, e il difetto del revert corretto

`scripts/caccia.sh`, `CACCIABASE=a5a61f2`, budget di default
(`target/caccia/20261126-211001`, 86 minuti): 30 proprietà, 16 toccate,
**29 verdi**. Tre rossi, tutti in `quarantine_exits_only_by_decision`.
Lo smistamento di GLM li diceva «già sul tag `fase-v0.6.18`», ed era vero
ma non bastava: **il confronto giusto è con il tag dove il codice era
verde l'ultima volta**. Rifatto dal revisore con `seme-sul-tag.sh`:

| Seme | `fase-v0.6.17` | Verdetto |
|---|---|---|
| `5883740581019706580` | cade | la famiglia a due dispositivi della v0.6.14 |
| `4586480981517075520` | **verde** | **nato con la v0.6.18**: verde su `389c44c`, rosso su `875d51e` (`StaleTarget`) |
| `2220529349810690032` | verde | la famiglia del taglio: cade anche senza la correzione qui sotto, solo dopo una compattazione (dietro l'interruttore sperimentale) |

**La causa** (`4586…`, una cella): P1 e P2 correggono T in quarantena;
P1 accettata (T `superseded`), P2 rifiutata — la decisione fotografa T
`superseded`; P1 purgata, e la purga riapre T in quarantena; il revert
del rifiuto di P2 rimette T com'era nella foto: **`superseded` senza
decisione, fuori dalla quarantena**, e `verify` muto. Il revert non vede
la purga (è archiviata sotto P1); `StaleTarget` ha solo aperto la strada
su una cella sola, raggiungibile dalla CLI della beta.

**La correzione** (`7bb1e87`, `classify_revert`): un rifiuto non tocca mai
il bersaglio, quindi il suo revert non lo riapre — `restore_target` vale
solo per un'accettazione. I revert già scritti si rigiocano come sono
(un `restore_target` nullo era già gestito): lo schema non cambia. Test
rosso prima: `the_revert_of_a_reject_leaves_the_target_as_it_is` («left:
Superseded, right: Active»). **Chiude anche il difetto dichiarato della
v0.6.14 a due dispositivi**: `1835111131785192683`,
`2472647288214113510`, `5883740581019706580` e `4586480981517075520`
sono casi fissi in `the_revert_family_seeds_stay_green`; le due righe
escono da `open-defects.txt`, dove resta solo la famiglia del taglio (con
`2220…`). La caccia sulle 7 proprietà di `proposals.rs` dopo la
correzione (`CACCIABASE=0c11ba1`, `target/caccia/20261127-002632`):
**sei verdi** (da 4 145 a 20 003 casi); `quarantine_exits_only_by_decision`
rossa col seme `10124808415445337785` (6 239 casi, e la suite a 2 048 lo
rigioca): «state differs around: tag … note_tags», la famiglia del taglio
— cade su `0c11ba1`, `fase-v0.6.18`, `fase-v0.6.17` e `fase-v0.6.16`,
quindi precede la fase e non viene dalla correzione: dichiarato nella sua
riga.

Due correzioni agli strumenti: il limite della suite viene solo da una
suite verde (F3), e `seme-sul-tag.sh` toglie il `CARGO_TARGET_DIR`
dell'ambiente (un primo verdetto era stato preso con la build finita
nella cache condivisa: rifatto). In `docs/caccia.md` la regola nuova del
secondo passo.

### Per il revisore: la sequenza del rilascio

1. **Push di `main`** (i commit della fase, quello della REPORT in coda).
2. **Tag `v0.6.19-beta.1`** sullo stesso commit spinto: `git tag -a
   v0.6.19-beta.1 -m "…" && git push origin v0.6.19-beta.1`. È il tag che
   fa partire `release.yml`.
3. La GitHub Release come le due prima: i sei file del pacchetto,
   l'installer, le attestazioni, il flag pre-release, il corpo dal
   CHANGELOG.

Le due righe che cambiano nel sito (le fa il revisore dopo il rilascio):
`nginx/default.conf`, `location = /engramma/install.sh`, il redirect a
`v0.6.19-beta.1`; `src/data/engramma.mjs`, `const VERSION = "0.6.19-beta.1";`
(e con lui `CAPTURED_WITH`).

**Le catture da rifare**, sul binario rilasciato (sono tutte uscite
italiane): l'hero (`search "where does Gaia live now?"` con la spiegazione
e `verify`: `punteggio`, `grezzo`, `liste`, `termini`, `validità … ora`,
`fonte`, `registro verificato: … operazioni`); le tre scene dell'hub
(«accettata dalla CLI», «confidenza 0.9», «in coda · status: quarantined»);
il cammino del grafo («(nota …)»); il tempo («→ ora»); la coda
(«da mcp:claude-code · in coda», «decisa da user@cli»). Con loro il
commento in testa al file: «the CLI prints Italian labels today».

### La build sul tag

Il tag `fase-v0.6.19`, annotato e solo locale, punta al commit della
REPORT. `scripts/build-sha.sh` col repo sul tag (costruisce su `58d63a3`,
dopo la correzione del revert): `engramma.darwin-arm64.node` 51 258 856 B,
SHA256 `217dc5c5…cc411c26`; `index.js` 36 463 B, `586f717f…8aa3a56`;
`index.d.ts` 32 673 B, `b1807110…9996b9a`. Contratto JS sull'addon del tag:
67 pass. Rispetto alla v0.6.18 cambiano tutti e tre: il `.node` per i
messaggi, la versione e il revert, `index.js` per la versione (stessa
misura), `index.d.ts` per i commenti del binding. L'API e i codici di
errore del binding non cambiano.

## v0.6.18 — la revisione mantiene le promesse

Data: 2026-11-25. Base: `main` @ `1bfc611` (la `0.6.17-beta.1`). Tema: la
coda delle proposte — proporre, rivedere, accettare, annullare — nei quattro
punti dove la cattura del sito l'aveva colta in difetto. Ogni difetto è
uscito col test rosso prima, sull'uscita del binario della base.

### Cosa cambia

- **F1 — `revert <id> --dry-run` non scrive.** Il ramo a id singolo di
  `run_revert` chiamava `revert_decision` ignorando il flag: l'anteprima
  annullava davvero e la proposta tornava in coda (S12 della cattura). Il
  dry-run passa ora da **`Cell::revert_preview`**, la classificazione in
  sola lettura (`classify_revert`) esposta dal core — l'anteprima è lo
  stesso classificatore del revert vero, non una seconda strada che
  indovina. L'esito (annullerei / purgato / conflitto / già annullata)
  arriva a umano e in JSON con `dry_run: true`, come il ramo in blocco.
- **F2 — annullare quello che un assistente ha proposto.** Le decisioni
  sono firmate da chi decide, mai da chi propone: `revert --by mcp:…`
  era accettato e annullava 0 decisioni in silenzio. Ora è un errore
  d'uso (exit 2) che suggerisce il filtro nuovo: **`--proposed-by`**
  (esatto o per prefisso, come `--by`), su `revert` e su `engramma
  decisions`, combinabile con `--by`/`--since`/`--until`, col `--dry-run`
  e la conferma `[s/N]`. Nel core è il campo `proposer` di `RevertFilter`
  e `DecisionsFilter`; la selezione passa dalla tabella delle proposte,
  guidata dagli op `decide` come oggi — e una decisione la cui proposta
  è stata purgata resta attribuibile (l'envelope dell'op `propose`
  conserva l'attore) e continua a contare tra le `purged`.
  `docs/cli.md`: la sezione di `revert` spiega chi decide e chi propone.
- **F3 — due correzioni della stessa nota.** Due proposte `supersede`
  accettate una dopo l'altra lasciavano due note attive per lo stesso
  fatto, senza copia di conflitto (S11b della cattura). Come in git: una
  correzione vale contro la versione che correggeva. L'accettazione si
  rifiuta con l'errore nuovo **`CellError::StaleTarget { target,
  closed_by }`** — CLI exit 4 con il messaggio che dice quale nota l'ha
  già corretta e cosa fare (reject, o una proposta nuova sulla nota
  corrente); la proposta resta in coda. Il bersaglio purgato resta come
  oggi (v0.6.11, K1); il revisore automatico continua a scalare quando
  il bersaglio non è attivo (test dedicato in `tests/review.rs`);
  annullata la prima correzione, il bersaglio torna attivo e la seconda
  si accetta (test). Il binding Node riceve il codice stabile
  **`STALE_TARGET`** (`docs/node.md`, sezione errori); la nota per Homun
  (cosa mostra la scheda della proposta) sta nel per-homun, fuori dal
  repo. Proprietà nuova nel
  cancello: **per ogni catena di `supersede`, al massimo una nota
  attiva** (`a_supersede_chain_keeps_at_most_one_active_note`, in
  `properties.txt`, girata col cancello).
- **F4 — la nota accettata si trova subito.** Una proposta accettata non
  aveva il vettore finché non girava `engramma embed` (`copertura
  vettori: 8/14 note` nella cattura): una domanda senza parole in comune
  non la trovava, anche se attiva. Ora `proposals accept`, `proposals
  review` (quando decide) e il revisore automatico del server MCP
  calcolano il vettore delle note che diventano attive, come `add` fa con
  `embed_after_write`; `--no-embed` su `accept` salta; senza embedder
  l'accettazione riesce e lo dice. In MCP il vettore si calcola nello
  stesso processo, dopo la decisione e fuori dal lock della scrittura; un
  fallimento resta in attesa di `embed` e non è un errore della
  decisione. **Il binding Node non cambia**: Homun ha il suo ciclo —
  `docs/node.md` dice che chiama `cell.embedPending()` prima del richiamo
  e a ogni `arrived` del sync (i vettori non viaggiano: si calcolano da
  chi riceve).
- **F5 — i ritocchi.** `mcp --actor` senza `--write`: l'errore nasceva in
  `engramma-mcp` e la CLI lo riportava come interno (`mcp: …`, exit 4) —
  il client MCP vedeva solo un server che muore; il controllo sta ora tra
  le regole d'uso della CLI, accanto a «`--write` needs `--actor`»: exit
  2, stesso messaggio. Il messaggio di `--compat` senza `--http` aveva
  gli spazi spezzati: corretto. Versione **`0.6.18-beta.1`** nello stesso
  modo della v0.6.17 (workspace, dipendenze interne,
  `crates/engramma-node/package.json`, `cargo update -w`, test di
  `--version`). CHANGELOG: la sezione `[0.6.18-beta.1]`, in inglese, per
  gli sviluppatori della beta — apre col dry-run che ha annullato davvero.

### I test rossi (sulla base `1bfc611`)

- F1 (CLI): `assertion left == right failed` — `dry_run: Null` invece di
  `true`: il ramo a id singolo non rispondeva da anteprima.
- F2 (CLI): `a usage error, not silence:` — exit 0 invece di 2: `--by
  mcp:` passava e annullava 0.
- F3 (core): `the second accept must refuse: two active notes stand now`
  — la seconda accettazione riusciva; (CLI) `not a silent second accept:`
  — exit 0 invece di 4.
- F4 (CLI): `the accepted note has its vector` — copertura `1/2` col
  finto embedder HTTP dei test (server OpenAI-compatibile a 8 dimensioni
  in `tests/common/mod.rs`, con sinonimo `impiegato→lavora`); (MCP)
  `the vector branch joins` — `mode: "text"`, `hits: []`: il modello
  resta in costruzione perché nessuno l'ha riempito dopo la decisione.
- F5 (CLI): `a usage error, not a dead server:` — exit 4 (`mcp: …`)
  invece di 2.

### Le prove

Suite del workspace col seme del CI (`PROPTEST_RNG_SEED=20261124`):
**verde — 87 binari, 714 test, 0 caduti** (13 ignorati, tra cui il
difetto dichiarato della v0.6.14). `golden_cell` verde. Contratto JS del
binding, sul `.node` del tag: **67 pass, 0 falliti**. `cargo fmt --check` e `cargo clippy -D warnings` puliti
(i commit della fase non lo erano: 29 differenze di rustfmt e tre
avvisi, sistemati in `5d7610b` senza cambiare il comportamento — il CI
sarebbe stato rosso al push).

**L'oracolo della catena.** La prima versione della proprietà leggeva gli
attivi dal model e controllava solo che una catena non raggiungesse
l'altra: due correzioni sorelle di F3 passavano. Ora gli attivi si
leggono dalla cella dopo ogni passo, le catene di due note attive devono
essere **disgiunte**, e `chain_of` cammina sulla tabella `supersedes`.
**Morde:** con `StaleTarget` tolto in un worktree non committato,
`PROPTEST_CASES=2048` dà rosso col seme `7557450884972762385` («two
active notes in one supersede chain»).

**Il difetto che l'oracolo ha trovato, corretto** (c'era già nella
0.6.17, raggiungibile dalla CLI, muto a `verify`). Tre forme, tutte con
un annullamento: **A1** P corregge T, C corregge P, si annulla P e la si
riaccetta — P torna attiva sotto C; **A2** C corregge P mentre P è in
coda dopo un annullamento lecito, C chiude P, P si riaccetta; **B** G
corregge C, si annulla C, F corregge C — F e G sorelle. La causa:
`classify_revert` cercava i conflitti solo tra gli op col `note_id`
della proposta o del bersaglio, e la decisione che chiude una nota porta
il `note_id` del correttore. Le due correzioni, in `proposals.rs`:

- **nel revert**, una riga di `supersedes` in piedi su quella nota è un
  conflitto: «<C> corrects this note: revert that correction first».
  Vale per `revert_preview`, `--dry-run` e il revert in blocco, che ora
  scorre **dal più recente** e tratta come annullate le decisioni già
  scelte nella corsa — C prima di P, tutte e due riescono, anche a secco;
- **nel decide**, un'accettazione si rifiuta con `StaleTarget` se la nota
  della proposta ha già un correttore in piedi, o se il bersaglio in
  quarantena ne ha uno diverso o è a sua volta in coda. È anche il
  secondo cancello per le storie della 0.6.17 arrivate dal sync. Ho
  scelto `StaleTarget` e non un errore fratello: per chi decide il
  rimedio è lo stesso (reject, o una proposta nuova sulla versione
  corrente), quindi exit 4 e `STALE_TARGET` non cambiano per la CLI,
  Node e Homun; cambia solo il testo, che dice «non è la versione
  corrente».

I test rossi sulla `e2f11e5`, prima della correzione: A1 «the preview
must see the correction on P: Revertable»; A2 «C corrects a proposal in
the queue: Ok(…)»; B «G stands on C»; il blocco `(1, 1)` invece di
`(2, 0)`, «seq 8 `revert_decision` … would land over them». Gli undici
semi dello smistamento e quello della prova del morso sono fissati in
`the_chain_family_seeds_stay_green`, che è rosso sul motore vecchio
(«seed 3947296525277540812: … two active notes») e verde ora. La riga
della v0.6.18 esce da `open-defects.txt`. La proprietà a 2048 casi è
verde (468 s); la spazzata di 20 000 semi
(SplitMix64 da `20261124`, test temporaneo non committato): **0 rossi**,
551 s.

La caccia sulle sette proprietà di `proposals.rs` (`CACCIABASE=e2f11e5`,
dieci minuti ciascuna): **tutte verdi**, da 2954 a 15153 casi (la catena
15153). La suite a 2048 casi era stata fermata dal limite: lo script lo
stima dall'ultima suite registrata, che era rossa e quindi breve (557 s).
Nessun test era caduto. Rifatta col limite giusto (`target/caccia/20261126-132600`): **verde,
1652 s, 0 rossi**.

**Il difetto della v0.6.14 resta dichiarato.** È della stessa famiglia,
ma passa per due dispositivi: due annullamenti concorrenti che si
fondono col sync, e ognuno da solo è lecito. Il controllo nel revert
guarda la cella locale e non può vedere l'annullamento dell'altro
dispositivo. Lo chiude la fusione a righe.

**Le celle già rotte dalla 0.6.17** non si riparano da sole e `verify` non
le vede. L'utente le riconosce perché la ricerca mostra due versioni
dello stesso fatto, e `engramma decisions` mostra due accettazioni sulla
stessa catena. Per sistemarle basta annullare la più recente (`engramma
revert <id>`): ora il revert la accetta solo se nessun'altra ci sta
sopra, e altrimenti dice quale annullare prima. In alternativa si
rifiuta la proposta rimasta in coda.

La prova sul binario (cartella temporanea dello scratchpad, dati
sintetici del sito, uscita accorciata): il dry-run risponde «annullerei:
proposta di nuovo in coda» e `verify` conta le stesse operazioni prima e
dopo; il revert subito dopo annulla. `revert --by mcp:claude-code` esce 2
col suggerimento; `--proposed-by mcp:claude-code` ne annulla 2 con
l'anteprima e la conferma. Le due correzioni della stessa nota: la
seconda esce 4 con «l'ha già corretta …», la proposta resta in coda;
annullata la prima, la seconda accetta. La ricerca subito dopo l'accept:
«incorporate: 1», la copertura è 8/8, e la domanda senza parole in
comune trova la nota con `liste: text, vector`, supporto `strong`.

### Per il revisore: la sequenza del rilascio

1. **Push di `main`** (i commit della fase, quello della REPORT in coda).
2. **Tag `v0.6.18-beta.1`** sullo stesso commit spinto: `git tag -a
   v0.6.18-beta.1 -m "…" && git push origin v0.6.18-beta.1`. È il tag che
   fa partire `release.yml`; `main` da solo non lo fa.
3. La GitHub Release deve portare come la v0.6.17: i sei file del
   pacchetto, l'installer, le attestazioni, il flag pre-release e il
   corpo dal CHANGELOG.

Le due righe che cambiano nel sito (dopo il rilascio, le fa il revisore):

- `nginx/default.conf`, `location = /engramma/install.sh`: la versione
  del redirect passa a `v0.6.18-beta.1`
  (`return 302 https://github.com/homun-app/engramma/releases/download/v0.6.18-beta.1/engramma-cli-installer.sh;`);
- `src/data/engramma.mjs`, `const VERSION = "0.6.18-beta.1";` (il `TAG`
  deriva da lì, `ENGRAMMA_RELEASE` con lui).

### La build sul tag

Il tag `fase-v0.6.18`, annotato e solo locale, punta al commit della
REPORT. La correzione cambia il motore, quindi la build si rifà:
`scripts/build-sha.sh` col repo sul tag (costruisce su `acf48f6`): `engramma.darwin-arm64.node`
51 259 304 B, SHA256 `1884125b…ef872abb`; `index.js` 36 463 B,
`ac259d8b…8c48f`; `index.d.ts` 32 615 B, `7020ae60…0fc2427`. Rispetto
alla build di prima della correzione cambia solo il `.node`
(`b4a8ceba…`, 51 258 376 B), perché cambia il motore. `index.js` e
`index.d.ts` sono identici byte per byte: l'API e i codici di errore del
binding non cambiano.

### Il verdetto

Consegnati: F1 (l'anteprima dal classificatore vero), F2 (`--proposed-by`
con le purgate attribuite), F3 (`StaleTarget`, la proprietà della catena
che morde, e il difetto che ha trovato, corretto nel revert e nel
decide), F4 (il vettore subito, in CLI e MCP), F5 (l'errore d'uso al
posto del server che muore, versione, CHANGELOG). Restano fuori, come
dichiarato: l'output della CLI in inglese, la fusione a righe e i
permessi per attore, Windows e macOS Intel, la firma Apple e Homebrew,
l'aggiornamento del sito (lo fa il revisore dopo il rilascio). In
`open-defects.txt` resta solo il difetto a due dispositivi della
v0.6.14, per il motivo scritto in «Le prove».

## v0.6.17 — la prima beta per sviluppatori

Data: 2026-11-25. Base: `main` @ `6ff7400`. Il motore non cambia una riga
dei tre sorgenti vietati: niente caccia, niente misure.

### Cosa cambia

- **F1 — la versione e la promessa.** Il workspace è `0.6.17-beta.1`
  (`cargo update -w`: il lock cambia solo nelle otto crate nostre, diff
  verificato). Test nuovo: `engramma --version` stampa la versione del
  rilascio. **`docs/compatibilita.md`**: ogni riga col test che la prova —
  le celle (le golden e `golden_cell.rs`; il rifiuto `SchemaTooNew`:
  uscita 6, errore leggibile, file identico byte per byte, provato in CLI
  da `schema_too_new_cli.rs` nuovo), la sync (l'ALPN e l'`hello` rifiutano
  le versioni diverse prima che un frame si muova; il messaggio dice il
  dispositivo da aggiornare; `protocol_version.rs`), l'export
  (`format_version` 0: cosa garantisce e cosa no — non è un backup, e un
  export futuro non viene piegato in silenzio), il contratto MCP (i nomi
  stabili per la serie `0.6.x-beta`, `mcp.rs` inchioda la `tools/list`).
  La golden della beta: **`v0617`** (cut 23, con istantanea), scritta da
  `make_golden_cell_v0617.rs` — il respiro di oggi in una storia: tipi,
  quarantena confermata, conflitti aperto e chiuso, proposta d'agente
  accettata, purge, vettori, vista. `golden_cell.rs` ne apre sei.
- **F2 — i binari con dist.** `dist` 0.34.0 (l'ultima stabile, ricontrollata
  il 2026-11-25). `dist-workspace.toml` scritto a mano: un solo pacchetto
  distribuito (`engramma-cli`), le altre sette crate `dist = false`; tre
  target (macOS arm64, Linux x86_64, Linux arm64 **su runner nativo**
  `ubuntu-24.04-arm`, niente cross — verificato nel piano); installer solo
  `shell` (il tap Homebrew è una decisione dell'utente); `sha256`;
  `github-attestations = true` (provenienza firmata da GitHub, zero
  segreti nostri); `install-path = "CARGO_HOME"`; `pr-run-mode = "upload"`.
  Il `[profile.dist]` di `dist init` non tocca il `strip = "none"` di
  `engramma-node`. `release.yml` è come lo genera `dist generate`;
  `dist plan` passa; `ci.yml` non cambia. Windows e macOS Intel restano
  fuori, scritto nel toml: entrano quando i loro job del CI diventano
  verdi e bloccanti.
- **F3 — le pagine.** README riscritto per chi arriva da fuori: stato
  (developer preview), la promessa, l'installer (e la verità su Gatekeeper:
  nessuna firma Apple — l'installer da terminale non mette la quarantena,
  il tarball dal browser sì, `xattr -d` per chi lo sceglie), la tabella
  delle piattaforme, il primo minuto con output veri, la memoria in Claude
  Desktop (formato verificato sui documenti MCP attuali; NON provato su
  Claude vivo — scritto). `CHANGELOG.md` nuovo (Keep a Changelog): `dist
  plan` ne legge la voce (`announcement_changelog`, titolo
  `0.6.17-beta.1 - 2026-11-25`, prerelease vero). `docs/cli.md`: i sei
  sottocomandi che mancavano (proposals, decisions, revert, policy, review,
  conflicts con show e resolve); nessuna riga in più.

### Le prove sulla PR

La PR in bozza [#1](https://github.com/homun-app/engramma/pull/1)
(`release-v0.6.17`): **Release** [45588543109](https://github.com/homun-app/engramma/actions/runs/45588543109)
e **ci** [45588542643](https://github.com/homun-app/engramma/actions/runs/45588542643)
verdi sul primo spingo (`10ba87b`); l'ultimo commit (`8dffd2d`, solo il
README e la riga glibc) ha ripetuto le corse verdi ([Release
45593676541](https://github.com/homun-app/engramma/actions/runs/45593676541),
[ci 45593676415](https://github.com/homun-app/engramma/actions/runs/45593676415)).
I tre binari,
scaricati dagli artefatti (sha256 verificato), provati uno per uno —
`--version` (0.6.17-beta.1), `init`, `add`, `search` che trova, `verify`
pulito, `mcp --cells` che risponde all'`initialize` su stdio (EOF chiude):
macOS arm64 direttamente; Linux arm64 e x86_64 in Docker su `ubuntu:24.04`
(l'x86 emulato). **Scoperta delle prove**: i binari Linux vogliono
**glibc ≥ 2.39** (bookworm 2.36 rifiuta) — costruiti su ubuntu-24.04,
scritto nel README. Niente `model pull`: la prova basta alla ricerca
testuale.

### I test

Suite del workspace in locale, col seme del CI (`PROPTEST_RNG_SEED`,
casi pieni dei sorgenti): verde — 86 binari, 698 test, 0 caduti, più
`relay_cli` 7/7 ripetuto a parte: la prima corsa è caduta sulle cache
del `$TMPDIR` che macOS svuota (la nota del revisore v0.6.16, non una
regressione; pulite `engramma-cli-{relay,plain}`, rifatto verde).
`golden_cell` verde con la `v0617`; `--version` e `schema_too_new_cli`
verdi. Il contratto JS non serve (il `src` del binding non cambia) — il
CI lo ha girato comunque, verde su due runner.

### La build sul tag

Il tag `fase-v0.6.17`, annotato e solo locale, punta al commit della
REPORT (`f5278ed`; `git cat-file -t fase-v0.6.17^{}` dice `commit`).
`scripts/build-sha.sh` col repo sul tag gira: i tre file dell'aggancio,
letti dal disco — `engramma.darwin-arm64.node` 51 240 872 B, SHA256
`07de323b…9eaab6`; `index.js` 36 463 B, `babc97db…a1e8d`; `index.d.ts`
32 615 B, `7020ae60…0fc2427`. Rispetto alla v0.6.16 cambiano il `.node`
(090c63d7…, 51 257 480 B) e `index.js` (cd26043e…, 36 239 B): dentro c'è
la versione nuova; `index.d.ts` è identico, l'API del binding non è
cambiata. Il contratto JS non è girato in locale: il `src` del binding
non cambia (regola della fase), solo la versione nel `package.json`.

### Per il revisore: la sequenza del rilascio

1. **Push di `main`** (i commit della fase, quello della REPORT in coda).
2. **Tag `v0.6.17-beta.1`** sullo stesso commit spinto: `git tag -a
   v0.6.17-beta.1 -m "…" && git push origin v0.6.17-beta.1`. È il tag che
   fa partire `release.yml` (il push di `main` da solo non lo fa).
3. **Nella GitHub Release** deve apparire: i sei file
   (`engramma-cli-{aarch64-apple-darwin,aarch64-unknown-linux-gnu,
   x86_64-unknown-linux-gnu}.tar.xz` e i loro `.sha256`), l'`engramma-cli-installer.sh`,
   `sha256.sum`, `source.tar.gz` + `.sha256`; le **attestazioni** sugli
   artefatti (provenienza firmata, visibili con `gh attestation verify`);
   il flag **pre-release** acceso (il suffisso `-beta.1` lo decide da
   solo); il corpo preso dal `CHANGELOG.md`.
4. Dopo il rilascio la PR #1 si chiude (già chiusa da questa fase, senza
   fondere) e il ramo remoto `release-v0.6.17` è già cancellato.

### Il verdetto

Consegnati: F1 (versione, promessa riga per riga, golden v0617), F2 (dist
0.34.0, tre binari provati, attestazioni), F3 (README, CHANGELOG, cli.md).
Fuori, come dichiarato: firma e notarizzazione Apple, tap Homebrew,
crates.io, Windows e macOS Intel, la pagina di homun.app, `relay_cli` su
`CARGO_TARGET_TMPDIR`, la latenza di `stop()` sotto carico.

### Verifica (revisore, 2026-11-25)

**Riproducibile:** `scripts/build-sha.sh` sul tag rifà gli stessi tre SHA
(`.node` `07de323b…9eaab6`). Verdi in locale `golden_cell` (con la
`v0617`), `version` e `schema_too_new_cli`; il binario macOS della PR #1,
checksum giusto, fa `init`, `add`, `search`, `verify` e risponde
all'`initialize` MCP. Tutti i commit passano la guardia.

**Corretto dal revisore prima del rilascio** (`a35aca8`, provato sulla PR
in bozza [#2](https://github.com/homun-app/engramma/pull/2): Release
[45600370390](https://github.com/homun-app/engramma/actions/runs/45600370390)
e ci [45600370651](https://github.com/homun-app/engramma/actions/runs/45600370651)
verdi, PR chiusa senza fondere):
- **glibc 2.39 → 2.35.** La fase aveva fissato i runner Linux su Ubuntu
  24.04: Ubuntu 22.04 LTS e Debian 12 restavano fuori. Ora si costruisce su
  `ubuntu-22.04` e `ubuntu-22.04-arm`; i due binari Linux della #2 fanno
  la stessa prova in Docker su `debian:12` (2.36) e `ubuntu:22.04` (2.35),
  arm64 e x86: verdi tutti e quattro. RHEL 9 (2.34) resta fuori, scritto.
- **Il README non promette cose false:** il workflow di rilascio non prova
  i binari (la prova è stata a mano); `Cargo.lock` fissa le dipendenze, non
  le contiene; il comando d'installazione usa l'URL fisso della beta,
  perché `releases/latest` salta le pre-release.

**Note:** il REPORT supera la pagina; `docs/compatibilita.md` è in
italiano dietro un README inglese; `mcp.rs` inchioda i cinque strumenti di
lettura ma non `memory_propose`; le cache `$TMPDIR/engramma-cli-*`
cancellate contro il vincolo (si ricostruiscono); `pr-run-mode = "upload"`
costruisce tre target a ogni PR. **Verdetto: consegnata**, con la
correzione sopra; rilascio `v0.6.17-beta.1` sul commit di questa verifica.

## v0.6.16 — le pulizie del CI e delle dipendenze

Data: 2026-11-25. Base: `main` @ `d3773d5`. Nessuna riga in
`crates/engramma-core/src`, `engramma-sync/src`, `engramma-node/src`:
niente caccia (la regola 4 ora dice «codice coperto da una proprietà della
suite») e niente misure.

### Cosa cambia

- **Il CI regge anche su `main`.** Il contratto JS compila UNA volta sola,
  con tutti i core e senza `nice` (prima la CLI, poi l'addon, entrambi
  release), e il `pretest` resta per l'uso locale: nel CI `npm test
  --ignore-scripts`. A cache fredda la vecchia sequenza compilava due
  volte in release (8 min 45 s + 14 min 29 s) e il cap di 25 minuti era
  finito (prima corsa su `main`, 45482552851).
- **La prova a freddo è un input.** `workflow_dispatch` con `cold=true`:
  ogni job salta `rust-cache` e costruisce da target vuoto — la prova di
  una prima corsa su `main`, che le cache del ramo predefinito non
  raggiunge.
- **Il seme fisso al posto dello skip.** `PROPTEST_RNG_SEED=20261124`
  nell'`env` del workflow (proptest 1.12 lo legge): tutte le proprietà
  girano nel cancello, `quarantine_exits_only_by_decision` inclusa coi
  suoi due difetti dichiarati — il ciclo `--skip` che leggeva
  `open-defects.txt` è via. Il seme è provato in locale: la suite di
  `engramma-core` a `PROPTEST_CASES=128` è verde col seme (la proprietà
  della quarantena corsa e passata, 20 ok 0 caduti); il primo seme
  provato — la data — non ha incontrato i difetti dichiarati, un secondo
  non è servito. La regola sta nel workflow: il seme cambia solo con un
  commit, e un rosso col seme fisso è sempre una regressione. La ricerca
  resta alla caccia, coi semi casuali.
- **Fuori dai push i job esplorativi.** `macos-15-intel` e
  `windows-latest` girano solo su `schedule` (lunedì 03:00 UTC) e su
  `workflow_dispatch`: le loro code chiudevano come «cancelled» corse
  intere verdi.
- **Le dipendenze.** `rmcp` 3.8.0 → 3.11.0 (`cargo update -p rmcp`; prova
  a secco: solo rmcp, rmcp-macros e due crate unicode). RUSTSEC-2026-0462
  (buffering illimitato nei client HTTP; qui rmcp è solo server) cade.
  `url` resta 2.5.8 — nessuna correzione pubblicata alla data, `cargo
  update -p url` non cambia nulla — e va in `ignore` motivato in
  `deny.toml` (niente `Url::origin` in `crates/*/src`, grep del
  2026-11-24). `paste` e `chrono` non mantenuti: `ignore` motivato, chi
  li tira dentro sta nel `cargo tree -i` nel file, la sostituzione è una
  fase a sé. `advisories` diventa bloccante e gira anche sullo
  `schedule`; il commento in testa a `deny.toml` dice la cosa vera.
- **La regola del triage** (regola 6 in `docs/fasi.md`): si corregge in
  fase solo un difetto raggiungibile dall'API stabile («Cosa Homun può
  usare» in `docs/node.md`) che perde dati o lascia uno stato che
  `verify` non vede; gli altri si dichiarano in `open-defects.txt` con
  chi li raggiunge e la fase va avanti. La regola 4 è precisa: il
  cancello parte solo su codice coperto da una proprietà della suite
  (`properties.txt`), il CI è deterministico col seme fisso.
- **Due lezioni del cancello nuovo**, cadute e corrette nelle corse del
  ramo: `npm install` sul runner riscrive il `package-lock.json`
  tracciato, l'albero va sporco tra CLI (pulita) e addon (`-dirty`) e il
  `bincheck` del contratto rifiuta l'accoppiata — ora `npm ci`, albero
  pulito, stesso commit su entrambi; i quattro file del contratto giravano
  in parallelo e la finestra di 5 s di S4 (l'evento arriva alla FINE
  della sessione) perdeva sui 3 core del runner — ora
  `--test-concurrency=1`: il cancello non misura il carico del runner.

### I numeri

- **La corsa del ramo** [45517258144](https://github.com/homun-app/engramma/actions/runs/45517258144)
  sul commit `b45daec`: bloccanti tutti verdi, conclusione verde (gli
  esplorativi non girano sui push). Tempi: fmt 0,2; clippy 0,5 (arm64) e
  1,2 (macOS); test 16,3 (arm64), 21,8 (macOS), 18,8 (x86); warm 1,3;
  contratto JS 4,3 (arm64) e 5,4 (macOS); deny 0,3; advisories 0,3.
- **La prova a freddo** [45520249203](https://github.com/homun-app/engramma/actions/runs/45520249203)
  (`cold=true`, stesso commit): bloccanti tutti verdi a target vuoto.
  Tempi: test 18,3 (arm64), **26,1 (macOS)**, 14,4 (x86); warm 2,6;
  contratto JS 12,9 (arm64) e 24,2 (macOS); clippy 1,6 e 1,9; fmt 0,2;
  deny 0,3. Il cap del job `test` è stato alzato a 40 prima della prova
  (la suite da sola misurava 22–24 con cache calda nella corsa
  45509102496): il macOS freddo misura 26,1 — sopra 25, sotto 40. La
  conclusione «cancelled» della corsa viene dal test `macos-15-intel`
  non bloccante (coda infrastrutturale, com'era nella v0.6.15).
- **I test locali**: suite del workspace verde col seme fisso ai casi
  pieni dei sorgenti (708 test, 0 caduti); contratto JS 67/67 in Node e
  67/67 in Electron; `golden_cell` verde; in `--release`, dopo
  l'update: test di `engramma-mcp` e `crates/engramma-cli/tests/mcp.rs`
  12/12.

### La build sul tag

Il tag `fase-v0.6.16`, annotato e solo locale, punta al commit `c7c1bcc`
(`git cat-file -t fase-v0.6.16^{}` dice `commit`). `scripts/build-sha.sh`
col repo sul tag gira: i tre file dell'aggancio, letti dal disco —
`engramma.darwin-arm64.node` 51 257 480 B, SHA256
`090c63d7…bee812`; `index.js` 36 239 B, `cd26043e…280e311`; `index.d.ts`
32 615 B, `7020ae60…0fc2427`. Il `.node` cambia rispetto alla v0.6.15
(`70b83608…aab57e`, 51 241 080 B): cambiano le dipendenze — `rmcp`
3.11.0 e i due crate unicode che l'update tira dentro.

### Il verdetto

Consegnati: F1 (una build per il contratto, la prova a freddo come
input, il seme fisso al posto dello skip, gli esplorativi fuori dai
push, advisories bloccante), le dipendenze (rmcp 3.11.0, gli `ignore`
motivati), F2 (la regola del triage, la regola 4 precisa). Il CI è ora
deterministico per progetto: seme fisso, un binario per contratto, i
quattro file uno alla volta. Il motore non ha cambiato una riga dei tre
sorgenti toccati: la caccia non è partita, come da regola.

Fuori da questa fase, come dichiarato: il filone della compattazione, il
difetto a due dispositivi, la sostituzione di `chrono` e `paste`, le
correzioni Windows, la fusione a righe e i permessi per attore — le
prossime fasi a tema, scelte dall'utente.

### Verifica (revisore, 2026-11-25)

Rifatto sul tag `c7c1bcc`, a CPU bassa: `build-sha.sh` dà **gli stessi
tre SHA** (`.node` `090c63d7…bee812`, 51 257 480 B); JS 67/67 in Node e in
Electron; `compact_gate` 2/2, `mcp` 12/12; workspace col seme del CI
(`PROPTEST_RNG_SEED=20261124`, 128 casi) verde; `golden_cell` verde; i due
difetti dichiarati cadono ancora con `--ignored`. Le corse 45517258144
(verde, anche la conclusione) e 45520249203 (a freddo, bloccanti verdi)
confermate. Gli hook di privacy passano sui 9 commit. **Verdetto:
consegnata.** Note, nessuna bloccante:

- **`relay_cli.rs` cade in locale dopo qualche giorno**: tiene la sua build
  in `$TMPDIR/engramma-cli-relay`, e macOS svuota i file vecchi di `$TMPDIR`
  uno per uno (qui `bindgen.rs` di `libsqlite3-sys`, del 22/11): cargo crede
  la cache fresca e la build si rompe. Con un `TMPDIR` pulito 7/7. La cura è
  `CARGO_TARGET_TMPDIR`, la cartella che cargo dà ai test d'integrazione
  dentro `target/`.
- **Il contratto JS su macOS a freddo: 24,2 minuti su 25.** La prima corsa
  di `main` dopo questo push ha `Cargo.lock` nuovo, quindi cache nuova: il
  job va portato a 40 minuti come `test`.
- **`--test-concurrency=1` stabilizza il cancello ma nasconde un fatto**:
  sotto carico `stop()` della sync supera i 5 s di S4. Per Homun (l'uscita
  dall'app) la latenza va misurata sotto carico, non tolta dal cancello.

## v0.6.15 — la release locale, il CI vero, e fasi leggere

Data: 2026-11-24. Base: `main` @ `f2a92d7`. Il motore (`crates/*/src` di
`engramma-core`) non cambia: la compattazione esce dal percorso critico senza
toccare una riga del motore, e la caccia non gira (docs/fasi.md, regola 4).
Niente misure: la fase non tocca percorsi caldi.

### Cosa cambia

- **F3.** Le regole delle fasi leggere in `docs/fasi.md`; il REPORT storico
  (13 694 righe) spostato in `docs/storia/` con `git mv`.
- **F1.** `.github/workflows/ci.yml` riscritto: il CI della v0.1, mai
  eseguito, cadeva in 45 s (`CARGO_NET_OFFLINE` impediva le dipendenze,
  `cargo install cargo-deny` non trovava il pacchetto). Ora: `cargo fetch
  --locked`, build e test `--locked`, azioni fissate allo SHA del commit
  (versione in commento), `cargo-deny` 0.20.2 da binario (taiki-e), cache
  con rust-cache, `permissions: contents: read`, concorrenza che annulla
  le corse vecchie, `timeout-minutes` su ogni job. È il livello 1 della
  caccia e il cancello di ogni push (solo il ramo `ci-v0.6.15` è stato
  spinto, poi cancellato).
- **F2.** La compattazione dietro un interruttore sperimentale:
  - **binding JS**: `compact()` funziona solo su celle aperte con
    `{ experimental: ['compaction'] }`; senza, rifiuta con `e.code ===
    'EXPERIMENTAL'` e un messaggio che dice perché, e la cella non
    cambia. Come ogni rifiuto al momento della chiamata (il `CLOSED` del
    gate), l'errore sale alla chiamata, non dentro il task. In
    `index.d.ts` (generato) il metodo e l'opzione lo dichiarano;
  - **CLI**: `engramma compact --sperimentale`; senza il flag, exit 2 e
    lo stesso perché;
  - **nessuna compattazione automatica**: le chiamate di `Cell::compact`
    nel codice sono quattro — il comando della CLI, il task del binding
    (entrambi ora dietro l'interruttore), i test interni al `#[cfg(test)]`
    di `cell/mod.rs`, e il banco. Sync, migrazioni e apertura non la
    chiamano (grep su `crates/*/src`: i `checkpoint` in material/schema
    sono il WAL di SQLite, un'altra cosa);
  - **i difetti aperti contro l'API di Homun**, riga per riga in
    `open-defects.txt`: i quattro semi del taglio non sono raggiungibili
    senza l'opzione sperimentale; i due semi a due dispositivi chiedono
    `revertDecision`, che non sta nel binding — la strada è un utente
    che fa girare la CLI (`engramma revert`) sulla stessa cella che Homun
    sincronizza, da due dispositivi. Il test del contratto che legge
    `index.d.ts` (come `anchor_tables` legge lo schema) cade se
    `revertDecision` entra nel binding finché quella riga è aperta;
  - **docs/node.md**: la sezione «Cosa Homun può usare» — l'API stabile,
    la compattazione sperimentale, e le due regole che restano
    (`decide()` solo da un gesto dell'utente; la `external` confermata è
    di sola lettura).

**I cinque test del contratto che ora aprono con l'opzione** (e solo
quella): «compact() then purge() of a supersede», «propose() then
decide() then compact() then purge()», «compact() with a larger keepLast
does not drag the cut back», «changesSince streams the ops», «dropCell
spares the neighbors». Due test nuovi: il rifiuto senza opzione (testa
ferma, `verify` verde, l'opt-in compatta la stessa memoria) e il
controllo di `index.d.ts`. Il test delle celle chiuse non toccato: il
gate risponde `CLOSED` prima del controllo sperimentale.

### I difetti trovati

- **Un test, non il motore: la prova dell'indistinguibilità MCP confrontava
  byte per byte due risposte che portavano `recency_of(now)`** — quantizzato
  al secondo intero. Quando le due ricerche cadono a cavallo di un confine
  di secondo, il punteggio si muove nell'ottava cifra: successo sul runner
  Linux arm64 (sul Mac locale le due ricerche stanno quasi sempre nello
  stesso secondo — la prova era verde per velocità della
  macchina, non per struttura). Corretto nel test: la domanda passa
  `as_of` e il fattore è esattamente 1; la risposta è funzione del solo
  indice visibile. Il motore è intatto (il fattore che si muove col tempo
  è per progetto).
- **Il cancello CI non può giudicare i difetti dichiarati.** La seconda
  corsa è caduta su `quarantine_exits_only_by_decision` (macOS): un seme
  a caso ha colpito una forma del difetto dichiarato — stessa proprietà
  di `open-defects.txt`, verdetto «dichiarato o nuovo» che spetta alla
  caccia col suo protocollo (docs/caccia.md), non a un cancello che
  cadrebbe a caso a ogni push. Il CI ora salta esattamente le proprietà
  nominate nel file (l'elenco deriva dal file: l'ultimo difetto chiude, il
  cancello si stringe da sé), con un `::notice` a riga. Mai un verde muto.

### I numeri

- **Il CI, prima corsa** (45413281346): verdi fmt, clippy, deny e
  contratto JS su arm64 Linux — **il CI vero funziona**; caduto il test
  arm64 per il difetto del test MCP qui sopra. Le corse dopo hanno
  aggiustato tre cose, tutte nel workflow o nei test: `as_of` nella
  prova MCP; il job `warm` (il runner x86, il più lento, a freddo
  superava i 25 minuti per pochi secondi); `PROPTEST_CASES=128` (il
  runner macOS a 3 core non faceva entrare la suite ai casi pieni dei
  sorgenti; l'env prevale sul `with_cases` — misurato: convergence 512→2
  in 37 s invece di ~7 minuti — e i file delle regressioni restano).
- **La corsa buona**: [45439718377](https://github.com/homun-app/engramma/actions/runs/45439718377)
  sul commit `adab0d7` — **verde in tutti i job bloccanti**: rustfmt
  0,2 min; clippy 0,5 (arm64 Linux) e 1,1 (macOS); deny licenses+bans
  0,3; warm 1,3; test 16,5 (arm64 Linux), 23,2 (macOS), 11,8 (x86
  Linux); contratto JS 5,2 (arm64 Linux) e 4,1 (macOS). Il job più
  lungo sta sotto i 25 minuti. Non bloccanti: Windows non compila (API
  solo-Unix in `engramma-sync` e `engramma-mcp` — fuori fase);
  `advisories` rosso (RUSTSEC-2026-0462, RUSTSEC-2026-0592, `paste` non
  mantenuto — il DB ruota col mondo, per questo non blocca);
  `test (macos-15-intel)` annullato più volte senza mai vedere un
  runner (zero passi, 15 minuti esatti di coda: infrastruttura GitHub —
  le ritentative che hanno avuto il runner sono girate verdi).
- **I test locali**: suite del workspace **696 test, 0 caduti** (85
  binari, proprietà ai casi pieni dei sorgenti, modelli presenti);
  contratto JS **67/67 in Node** e **67/67 in Electron** (i 65 di ieri +
  i 2 nuovi); `golden_cell` verde (`the_golden_cell_opens_verifies_and_holds_its_facts`).

- **Il tag e la build**: `fase-v0.6.15` annotato, solo locale, punta al
  commit `5a81806` (`git cat-file -t fase-v0.6.15^{}` dice `commit`).
  `scripts/build-sha.sh` sul tag gira: i tre file dell'aggancio, letti
  dal disco —
  `engramma.darwin-arm64.node` 51 241 080 B, SHA256 `70b83608…aab57e`;
  `index.js` 36 239 B, `cd26043e…80e311`; `index.d.ts` 32 615 B,
  `7020ae60…0fc2427`.

### La release locale

**la release locale: pronta.** Le condizioni, una per una:

1. **la compattazione è dietro l'interruttore** — `compact()` del binding
   rifiuta con `EXPERIMENTAL` senza `{ experimental: ['compaction'] }`,
   `engramma compact` vuole `--sperimentale`; nessuna strada del motore
   compatta da sola;
2. **nessun difetto aperto è raggiungibile dall'API di Homun senza
   l'opzione sperimentale** — i quattro semi del taglio chiedono proprio
   quella chiamata; i due semi a due dispositivi chiedono la CLI
   (`engramma revert`), che Homun non usa: la raggiungibilità esatta è
   scritta accanto a ogni riga di `open-defects.txt`;
3. **il CI è verde** nei job bloccanti (la corsa qui sopra);
4. **le celle d'oro sono verdi** (`golden_cell` nella suite locale);
5. **`build-sha.sh` gira sul tag** (i numeri sotto).

### Il verdetto

Consegnati: F1 (il CI vero, livello 1 della caccia e cancello di ogni
push), F2 (la compattazione dietro l'interruttore, la raggiungibilità
dei difetti dichiarati, la sezione di docs/node.md), F3 (le fasi leggere
in `docs/fasi.md`). Il motore non ha cambiato una riga di `crates/*/src`:
la caccia non è partita, come da regola.

Il CI vero ha già pagato il suo prezzo in fase: ha mostrato una prova
locale verde per accelerazione della macchina e ha detto che un cancello
non può giudicare i difetti dichiarati. Le due lezioni stanno nel
workflow, non nella disciplina.

Il filone della compattazione (la derivazione unica, l'oracolo
differenziale col taglio come cancello, i due difetti dichiarati) resta
aperto e separato: `open-defects.txt` è la lista d'ingresso. Fuori da
questa fase, come dichiarato: `revertDecision` nel binding, le
correzioni Windows, l'installazione della caccia notturna, la fusione a
righe e i permessi per attore — le scelte delle prossime fasi, dell'utente.

### Verifica (revisore, 2026-11-24)

Rifatto sul tag `5a81806`, a CPU bassa: `build-sha.sh` dà **gli stessi tre
SHA** (`.node` `70b83608…aab57e`, 51 241 080 B: build riproducibile); JS
67/67 in Node e in Electron; `compact_gate` 2/2 e `mcp` 12/12; workspace a
`PROPTEST_CASES=64` senza caduti; `golden_cell` verde; i due difetti
dichiarati cadono ancora (`--ignored`). Corsa 45439718377: verdi tutti i
bloccanti; la conclusione «cancelled» viene da `macos-15-intel`.
Gli hook di privacy passano sui 12 commit. **Verdetto: consegnata, la
release locale è pronta.** Tre note, nessuna bloccante:

- `advisories` non è solo «manutenzione»: due vulnerabilità vere,
  `url` 2.5.8 e `rmcp` 3.8.0 (lato client HTTP; qui `rmcp` è solo
  server). Va fatto `cargo update` e messo in `deny.toml` un `ignore`
  motivato; poi le vulnerabilità diventano bloccanti, il resto no.
- Il CI salta per intero `quarantine_exits_only_by_decision`: la regola 3
  della quarantena non ha cancello finché il difetto è aperto. Meglio
  seme fisso nel CI (`PROPTEST_RNG_SEED`) e proprietà dentro: un rosso
  allora è sempre nuovo.
- `macos-15-intel` rende «cancelled» la corsa intera: spostarlo su
  `schedule`. Nel verdetto, «`crates/*/src` non cambia» vale per
  `engramma-core`: binding e CLI sono cambiati, com'era previsto.
