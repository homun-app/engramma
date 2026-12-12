// SPDX-License-Identifier: Apache-2.0

//! v0.7.0.1: `engramma self update` — axoupdater reads the receipt the
//! release installer left, and runs the installer of the new release over
//! this installation.
//!
//! **What it does, and what it leaves alone.** It replaces only what the
//! installer of cargo-dist put (`dist-workspace.toml`, `install-path =
//! "CARGO_HOME"`), in the place the receipt names. A binary without a
//! receipt — `cargo install`, a build of a checkout — is left alone and
//! told why, with the command to run; so is a binary that is not the one
//! the receipt is for (`target/debug/engramma` while `~/.cargo/bin/engramma`
//! is the installed one): the updater would write over that one.
//!
//! **The chain.** What is out is learned by the same request the notice
//! makes (`super::github`): the two cannot disagree. The release to install
//! is the newest of this binary's channel, and it carries the installer.
//! axoupdater then takes that release's `engramma-cli-installer.sh` — over
//! TLS, from the address the API gives — and runs it with the install
//! prefix of the receipt. **The sha256 is the installer's check**: it is
//! the installer that downloads the archive and refuses it unless its hash
//! is the one cargo-dist wrote into it for that release
//! (`checksum = "sha256"`). Engramma verifies no hash of its own — one
//! check, in one place, the one cargo-dist generates for every release.
//!
//! The client of the updater is Engramma's: `ring` and Mozilla's roots,
//! the trust of every other request the binary makes, and a limit on its
//! patience.

use std::path::Path;
use std::sync::Arc;
use std::time::Duration;

use axoupdater::{AxoUpdater, AxoupdateError, UpdateRequest};
use serde_json::{Value, json};

use crate::output::CliError;
use crate::print_json;

use super::releases::{APP, RELEASES};
use super::{VERSION, Words, ask_now, current_version, exit_code};

/// How long a request of the updater may take, and to connect.
const PATIENCE: Duration = Duration::from_secs(120);
const CONNECT: Duration = Duration::from_secs(20);
/// The way of who installed with cargo: from the repository, the package.
const CARGO: &str =
    "cargo install --git https://github.com/homun-app/engramma engramma-cli --locked";

/// `engramma self update [--check]`.
pub fn self_update(cli: &crate::Cli, check: bool) -> Result<(), CliError> {
    let root = crate::root(cli);
    let mut said = Said {
        check,
        receipt: None,
        installed: None,
    };
    // 1. what is out: asked now, never read from a file a day old
    let releases = match ask_now(&root) {
        Ok(releases) => releases,
        Err(why) => {
            let error = format!("could not learn what is out: {why}");
            answer(cli, &said.json(None, Some((&error, &[]))));
            return Err(CliError::internal(error));
        }
    };
    let words = Words::about(&releases);
    // 2. the receipt
    let mut updater = updater()?;
    let loaded = updater.load_receipt().map(|_| ());
    let (receipt, installed) = match loaded {
        Ok(()) => (
            true,
            matches!(updater.check_receipt_is_for_this_executable(), Ok(true)),
        ),
        // nowhere to look, or nothing there: the same to the person
        Err(
            AxoupdateError::NoReceipt { .. }
            | AxoupdateError::NoHome {}
            | AxoupdateError::Homedir(_)
            | AxoupdateError::ConfigFetchFailed { .. },
        ) => (false, false),
        Err(e) => {
            said.receipt = Some(true);
            let error = format!(
                "the install receipt is there and cannot be read ({e}): run the release \
                 installer again, or take it away"
            );
            answer(cli, &said.json(words.as_ref(), Some((&error, &[]))));
            return Err(CliError::internal(error));
        }
    };
    said.receipt = Some(receipt);
    said.installed = Some(installed);
    let said = said;
    let Some(words) = &words else {
        // the newest of the channel: nothing to do, with or without a receipt
        if cli.json {
            answer(cli, &said.json(None, None));
        } else {
            println!("engramma {VERSION} is the latest");
        }
        return Ok(());
    };
    // in a terminal the two lines come first, whatever happens next; in
    // JSON there is one answer, at the end
    if !cli.json {
        println!("{}", words.first_line());
        if words.sync_rules.is_some() {
            println!("{}", Words::SYNC_LINE);
        }
    }
    if check {
        answer(cli, &said.json(Some(words), None));
        return Err(exit_code(10));
    }
    if !receipt {
        return Err(no_receipt(cli, words, &said));
    }
    if !installed {
        return Err(not_this_binary(cli, words, &said, &updater));
    }
    install(cli, updater, words, &said)
}

/// With `--json`, the answer on stdout.
fn answer(cli: &crate::Cli, v: &Value) {
    if cli.json {
        print_json(v);
    }
}

/// What the command learned about this installation: one model for the
/// words and for the JSON.
struct Said {
    check: bool,
    /// A receipt of the installer is there, for this package (`None` until
    /// it was looked for).
    receipt: Option<bool>,
    /// … and it is for the binary that is running.
    installed: Option<bool>,
}

impl Said {
    /// The JSON of `self update`: one shape, whatever happened. `error`
    /// and `by_hand` when it stopped, `install_prefix` when it wrote.
    fn json(&self, words: Option<&Words>, stopped: Option<(&str, &[String])>) -> Value {
        let mut v = json!({
            "current": VERSION,
            "latest": words.map(|w| w.latest.version.clone()),
            "tag": words.map(|w| w.latest.tag.clone()),
            "sync_rules_change": words.and_then(|w| w.sync_rules),
            "outdated": words.is_some(),
            "check": self.check,
            "updated": null,
            "receipt": self.receipt,
            "installed_binary": self.installed,
            "installer": words.and_then(|w| w.latest.installer.clone()),
            "install_prefix": null,
            "service_restarted": null,
            "error": null,
            "by_hand": null,
        });
        if let Some((error, by_hand)) = stopped {
            v["error"] = json!(error);
            v["by_hand"] = json!(by_hand);
        }
        v
    }
}

/// The updater as this binary wants it: the package of the receipt, and a
/// client of Engramma's.
pub(crate) fn updater() -> Result<AxoUpdater, CliError> {
    let mut updater = AxoUpdater::new_for(APP);
    updater.set_client(client()?);
    Ok(updater)
}

/// The client of the updater: the cryptography of the rest of the binary
/// (`ring` — the updater's library would otherwise pick the second provider
/// it carries) and the roots of every other request (Mozilla's bundle).
fn client() -> Result<reqwest::Client, CliError> {
    let roots = rustls::RootCertStore {
        roots: webpki_roots::TLS_SERVER_ROOTS.to_vec(),
    };
    let provider = Arc::new(rustls::crypto::ring::default_provider());
    let mut tls = rustls::ClientConfig::builder_with_provider(provider)
        .with_safe_default_protocol_versions()
        .map_err(|e| CliError::internal(format!("tls: {e}")))?
        .with_root_certificates(roots)
        .with_no_client_auth();
    tls.alpn_protocols = vec![b"http/1.1".to_vec()];
    reqwest::Client::builder()
        .use_preconfigured_tls(tls)
        .user_agent(format!("engramma/{VERSION}"))
        .connect_timeout(CONNECT)
        .timeout(PATIENCE)
        .build()
        .map_err(|e| CliError::internal(format!("the http client: {e}")))
}

/// The ways to take the new version for a binary the installer did not
/// put: its installer, or cargo.
fn by_hand(words: &Words) -> Vec<String> {
    let installer = words
        .latest
        .installer
        .clone()
        .unwrap_or_else(|| words.latest.page());
    vec![
        format!("curl --proto '=https' --tlsv1.2 -LsSf {installer} | sh"),
        CARGO.to_string(),
    ]
}

/// No receipt: nothing is touched. Said why, and with the commands.
fn no_receipt(cli: &crate::Cli, words: &Words, said: &Said) -> CliError {
    let ways = by_hand(words);
    let error = "no install receipt: the release installer did not put this binary, \
                 nothing was touched";
    answer(cli, &said.json(Some(words), Some((error, &ways))));
    CliError::not_found(format!(
        "{error}: `self update` replaces only what that installer put. To take {}:\n  \
         installed with it, run the one of the new release:\n    {}\n  installed with \
         cargo:\n    {}",
        words.latest.version, ways[0], ways[1]
    ))
}

/// A receipt is there, but for another binary: this one is left alone, and
/// that one is named.
fn not_this_binary(cli: &crate::Cli, words: &Words, said: &Said, updater: &AxoUpdater) -> CliError {
    let exe = std::env::current_exe()
        .map(|p| p.display().to_string())
        .unwrap_or_else(|_| "this binary".to_string());
    let prefix = updater
        .install_prefix_root()
        .map(|p| p.to_string())
        .unwrap_or_default();
    let why = format!(
        "`self update` leaves this binary alone: {exe} is not the one the release installer \
         put in {prefix}/bin"
    );
    let ways = by_hand(words);
    answer(
        cli,
        &said.json(
            Some(words),
            Some((
                "not the installed binary: the receipt is for another one, nothing was touched",
                &ways,
            )),
        ),
    );
    CliError::usage(format!(
        "{why}. Run `engramma self update` from that one — or take the new version with its \
         installer, which puts it there:\n    {}",
        ways[0]
    ))
}

/// The install: the release chosen above, by its tag, in the place of the
/// receipt. The installer speaks for itself on the terminal; with `--json`
/// its output stays out of the answer, and comes back in the error.
fn install(
    cli: &crate::Cli,
    mut updater: AxoUpdater,
    words: &Words,
    said: &Said,
) -> Result<(), CliError> {
    let tag = words.latest.tag.clone();
    let went_wrong = |e: AxoupdateError| {
        let error = said_by_axo(e, &tag);
        answer(cli, &said.json(Some(words), Some((&error.message, &[]))));
        error
    };
    updater
        .set_current_version(current_version())
        .map_err(went_wrong)?;
    updater.configure_version_specifier(UpdateRequest::SpecificTag(tag.clone()));
    if cli.json {
        updater.disable_installer_output();
    } else {
        println!(
            "updating {VERSION} → {}: the installer of the release runs now",
            words.latest.version
        );
    }
    let runtime = tokio::runtime::Builder::new_current_thread()
        .enable_all()
        .build()
        .map_err(|e| CliError::internal(format!("tokio: {e}")))?;
    let result = runtime.block_on(updater.run()).map_err(went_wrong)?;
    let Some(result) = result else {
        let error = CliError::internal(format!(
            "`{tag}` is not newer than {VERSION}: nothing was done"
        ));
        answer(cli, &said.json(Some(words), Some((&error.message, &[]))));
        return Err(error);
    };
    let root = crate::root(cli);
    let restarted = restart_service_if_installed(&root);
    let mut v = said.json(Some(words), None);
    v["latest"] = json!(result.new_version.to_string());
    v["tag"] = json!(result.new_version_tag);
    v["updated"] = json!(true);
    v["install_prefix"] = json!(result.install_prefix.to_string());
    v["service_restarted"] = json!(matches!(restarted, ServiceRestart::Restarted(_)));
    if cli.json {
        print_json(&v);
    } else {
        println!(
            "updated: engramma {} (was {VERSION}) — the release installer put it in {}",
            result.new_version, result.install_prefix
        );
        match &restarted {
            ServiceRestart::Restarted(label) => {
                println!("service: restarted · {label}");
            }
            ServiceRestart::Failed { label, why } => {
                eprintln!(
                    "service: could not restart {label} ({why}) — run: engramma service install"
                );
            }
            ServiceRestart::NotInstalled => {}
        }
        if words.sync_rules.is_some() {
            println!("{}", Words::SYNC_LINE);
        }
    }
    Ok(())
}

/// Outcome of restarting the background service after `self update` replaced
/// the binary.
#[derive(Clone, Debug, PartialEq, Eq)]
enum ServiceRestart {
    NotInstalled,
    Restarted(String),
    Failed { label: String, why: String },
}

fn restart_service_if_installed(root: &Path) -> ServiceRestart {
    let Ok(mgr) = crate::service::manager() else {
        return ServiceRestart::NotInstalled;
    };
    restart_service_with(
        mgr.as_ref(),
        root,
        crate::service::home_default_root().as_deref(),
    )
}

fn restart_service_with(
    mgr: &dyn crate::service::Manager,
    root: &Path,
    default_root: Option<&Path>,
) -> ServiceRestart {
    let label = crate::service::label_with_default(root, default_root);
    let installed = match crate::service::is_installed(mgr, &label) {
        Ok(yes) => yes,
        Err(e) => {
            return ServiceRestart::Failed {
                label,
                why: e.message,
            };
        }
    };
    if !installed {
        return ServiceRestart::NotInstalled;
    }
    if let Err(e) = mgr.stop(&label).and_then(|()| mgr.start(&label)) {
        return ServiceRestart::Failed {
            label,
            why: e.message,
        };
    }
    ServiceRestart::Restarted(label)
}

/// The updater's words, in the CLI's: what went wrong and where to look.
fn said_by_axo(e: AxoupdateError, tag: &str) -> CliError {
    match e {
        AxoupdateError::NoInstallerForPackage {} => CliError::internal(format!(
            "the release `{tag}` has no installer for this computer: take what there is for \
             it from {RELEASES}"
        )),
        AxoupdateError::VersionNotFound { version, .. } => {
            CliError::internal(format!("GitHub has no release `{version}` any more"))
        }
        AxoupdateError::InstallFailed {
            status,
            stdout,
            stderr,
        } => {
            let said: Vec<String> = [stdout, stderr]
                .into_iter()
                .flatten()
                .flat_map(|s| s.lines().map(str::to_string).collect::<Vec<_>>())
                .map(|l| format!("    {l}"))
                .collect();
            CliError::internal(format!(
                "the installer of `{tag}` ended with {} — nothing is assumed: `engramma \
                 --version` says what is there now{}",
                status
                    .map(|c| c.to_string())
                    .unwrap_or_else(|| "a signal".to_string()),
                if said.is_empty() {
                    String::new()
                } else {
                    format!("\n  it said:\n{}", said.join("\n"))
                }
            ))
        }
        AxoupdateError::Reqwest(e) => {
            CliError::internal(format!("the release `{tag}` could not be reached: {e}"))
        }
        other => CliError::internal(format!("the update to `{tag}` did not go: {other}")),
    }
}

#[cfg(test)]
mod tests {
    use std::path::PathBuf;

    use super::{ServiceRestart, restart_service_with};
    use crate::service::fake::{Call, Fake};
    use crate::service::{DEFAULT_LABEL, Manager as _, Unit};

    #[test]
    fn restart_service_restarts_when_installed_and_skips_when_absent() {
        let dir = tempfile::Builder::new()
            .prefix("engramma-test-")
            .tempdir()
            .unwrap(/* t */);
        let root = dir.path().join("home/.engramma");
        std::fs::create_dir_all(&root).unwrap(/* t */);
        let fake = Fake::new(dir.path().join("services"));

        // Absent -> does nothing
        assert_eq!(
            restart_service_with(&fake, &root, Some(&root)),
            ServiceRestart::NotInstalled
        );
        assert!(
            !fake
                .calls()
                .iter()
                .any(|c| matches!(c, Call::Stop(_) | Call::Start(_)))
        );

        // Installed -> stops then starts
        fake.install(&Unit {
            label: DEFAULT_LABEL.into(),
            binary: PathBuf::from("/home/claudio/.cargo/bin/engramma"),
            root: None,
            log: None,
        })
        .unwrap(/* t */);
        assert_eq!(
            restart_service_with(&fake, &root, Some(&root)),
            ServiceRestart::Restarted(DEFAULT_LABEL.into())
        );
        let calls = fake.calls();
        let stop_idx = calls
            .iter()
            .position(|c| matches!(c, Call::Stop(l) if l == DEFAULT_LABEL))
            .expect(/* t */ "Stop call");
        let start_idx = calls
            .iter()
            .position(|c| matches!(c, Call::Start(l) if l == DEFAULT_LABEL))
            .expect(/* t */ "Start call");
        assert!(stop_idx < start_idx, "{calls:?}");
    }
}
