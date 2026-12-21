// Il PolicySet che l'insieme d'esempio (`esempio-atti.json`, accanto) genera:
// dieci atti (un `concedi` di base, tre `collega`, quattro `concedi`, una
// `restringi`, una `revoca`), tre strumenti, due celle; otto politiche, sei
// con un id. Non si scrive a mano: lo genera il motore, con un testo
// canonico (le concessioni nell'ordine totale dei loro `concedi`, le azioni
// in un ordine fisso), e lo valida lo schema (`schema.cedar-schema`) a ogni
// versione dell'insieme (DESIGN § 8.7). Il test `the_example_set_decides_as_
// documented` (crates/engramma-core/tests/grants.rs) rigenera questo file
// con ENGRAMMA_UPDATE_SPEC=1 e, a ogni corsa, controlla che sia ciò che il
// motore genera.
//
// Come si legge (le lettere sono l'ultimo carattere dell'id di ogni atto):
// - le prime due `forbid` sono le regole fisse di base: valgono comunque sia
//   scritto l'insieme (e il codice le dice prima di Cedar, e il cancello degli
//   atti non lascia entrare un atto che le contraddice);
// - il primo `permit` (A) è la concessione di base del preset «personale
//   libero»: gli attori dell'host, tutto tranne gestisci e condividi, su ogni
//   cella;
// - ogni altro `permit` è un TRATTO di una concessione: in vigore dal suo HLC
//   fino alla sua scadenza o al taglio di una restrizione (`context.now`); la
//   `restringi` E taglia il rinnovo D in due tratti;
// - l'ultima `forbid` (G) è la revoca senza concessione nominata: vieta a T3
//   ogni azione su «famiglia» dal suo HLC in poi, finché una concessione che
//   l'ha vista non la chiude. La concessione F di T3, concorrente e non vista,
//   non c'è: dominato, mai in vigore qualunque sia l'ordine d'arrivo.
// - i `collega` (H, I, J) non generano politiche: dicono di chi è ogni attore
//   (`mcp:claude-desktop` è T1, `mcp:cursor` è T2, `mcp:chatgpt` è T3), e il
//   giudice risolve l'attore nello strumento prima di chiedere a Cedar.
//
// Le decisioni che questo insieme prende sono quelle del test, asserite:
// T1 legge e propone su «famiglia», non scrive, non legge «lavoro»; T2 scrive
// su «lavoro» a dicembre e al 15 gennaio (due concessioni vive), non scrive al
// 3 febbraio (rinnovo ristretto), non legge al 1 marzo (scaduto); T3 non
// propone mai (dominato, e vietato); l'attore dell'host scrive su ogni cella e
// non ha gestisci; il proprietario ha tutto; uno strumento mai visto e una
// richiesta prima del collegamento non passano. Con l'ordine degli atti
// invertito: stesso testo, stesse decisioni.

// Generato dall'insieme degli atti: non si scrive a mano (DESIGN § 8.7).
// Le regole fisse di base: valgono comunque sia scritto l'insieme.
forbid(principal, action == Engramma::Action::"condividi", resource);
forbid(principal, action == Engramma::Action::"gestisci", resource);
// 01JCQZ0000000000000000000A: in vigore dal 2025-12-09T09:00:00.000Z al mai
@id("g-01JCQZ0000000000000000000A-0")
permit(principal in Engramma::Hosts::"", action in [Engramma::Action::"leggi", Engramma::Action::"proponi", Engramma::Action::"scrivi", Engramma::Action::"cancella"], resource in Engramma::Cells::"") when { datetime("2025-12-09T09:00:00.000Z") <= context.now };
// 01JCQZ0000000000000000000B: in vigore dal 2025-12-10T10:00:00.000Z al mai, su «famiglia»
@id("g-01JCQZ0000000000000000000B-0")
permit(principal == Engramma::Agent::"tool:a1a1a1a1a1a1a1a1a1a1a1a1a1a1a1a1a1a1a1a1a1a1a1a1a1a1a1a1a1a1a1a1", action in [Engramma::Action::"leggi", Engramma::Action::"proponi"], resource == Engramma::Cell::"famiglia") when { datetime("2025-12-10T10:00:00.000Z") <= context.now };
// 01JCQZ0000000000000000000C: in vigore dal 2025-12-10T10:05:00.000Z al 2026-01-31T00:00:00.000Z, su «lavoro»
@id("g-01JCQZ0000000000000000000C-0")
permit(principal == Engramma::Agent::"tool:b2b2b2b2b2b2b2b2b2b2b2b2b2b2b2b2b2b2b2b2b2b2b2b2b2b2b2b2b2b2b2b2", action in [Engramma::Action::"leggi", Engramma::Action::"proponi", Engramma::Action::"scrivi"], resource == Engramma::Cell::"lavoro") when { datetime("2025-12-10T10:05:00.000Z") <= context.now && context.now < datetime("2026-01-31T00:00:00.000Z") };
// 01JCQZ0000000000000000000D: in vigore dal 2026-01-28T09:00:00.000Z al 2026-02-01T08:00:00.000Z, su «lavoro»
@id("g-01JCQZ0000000000000000000D-0")
permit(principal == Engramma::Agent::"tool:b2b2b2b2b2b2b2b2b2b2b2b2b2b2b2b2b2b2b2b2b2b2b2b2b2b2b2b2b2b2b2b2", action in [Engramma::Action::"leggi", Engramma::Action::"proponi", Engramma::Action::"scrivi"], resource == Engramma::Cell::"lavoro") when { datetime("2026-01-28T09:00:00.000Z") <= context.now && context.now < datetime("2026-02-01T08:00:00.000Z") };
// 01JCQZ0000000000000000000D: in vigore dal 2026-02-01T08:00:00.000Z al 2026-02-15T00:00:00.000Z, su «lavoro»
@id("g-01JCQZ0000000000000000000D-1")
permit(principal == Engramma::Agent::"tool:b2b2b2b2b2b2b2b2b2b2b2b2b2b2b2b2b2b2b2b2b2b2b2b2b2b2b2b2b2b2b2b2", action in [Engramma::Action::"leggi", Engramma::Action::"proponi"], resource == Engramma::Cell::"lavoro") when { datetime("2026-02-01T08:00:00.000Z") <= context.now && context.now < datetime("2026-02-15T00:00:00.000Z") };
// 01JCQZ0000000000000000000F: dominato da 01JCQZ0000000000000000000G (concorrente, non visto): mai in vigore
// 01JCQZ0000000000000000000G: vietato dal 2025-12-11T16:45:00.000Z al mai
@id("v-01JCQZ0000000000000000000G-0")
forbid(principal == Engramma::Agent::"tool:c3c3c3c3c3c3c3c3c3c3c3c3c3c3c3c3c3c3c3c3c3c3c3c3c3c3c3c3c3c3c3c3", action in [Engramma::Action::"leggi", Engramma::Action::"proponi", Engramma::Action::"scrivi", Engramma::Action::"cancella", Engramma::Action::"aggiungi", Engramma::Action::"aggiorna", Engramma::Action::"importapdf", Engramma::Action::"leggiuna", Engramma::Action::"cestina", Engramma::Action::"creacella", Engramma::Action::"importadocumenti"], resource == Engramma::Cell::"famiglia") when { datetime("2025-12-11T16:45:00.000Z") <= context.now };
