//! Operating-system secure storage for remembered VNC passwords.
//!
//! Framyne only ever hands a password to the platform's own secret store:
//! - macOS: Keychain through `/usr/bin/security` (`add-generic-password` / `find-generic-password`).
//! - Linux: Secret Service (libsecret) through `secret-tool`. No Secret Service means no storage;
//!   Framyne never falls back to a file.
//! - Windows: Credential Manager through `Windows.Security.Credentials.PasswordVault`.
//!
//! On Linux and Windows the secret travels on the helper's standard input. On macOS the system
//! `security` tool only accepts a password as its `-w` argument, so it is briefly visible to
//! processes running as the same user for the moment the helper runs. Secrets are never logged or
//! written to disk by Framyne. Accounts are canonical VNC URLs; the service label is `Framyne` or
//! `com.framyne.vnc`.

use std::io::Write;
use std::process::{Command, Stdio};

pub const SERVICE: &str = "Framyne";
pub const MAC_SERVICE: &str = "com.framyne.vnc";

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Backend {
    Keychain,
    SecretService,
    CredentialManager,
    /// In-process only; used by unit tests and never selected for a real platform.
    Memory,
}

/// One helper-process invocation: program, arguments and what to write to its standard input.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Plan {
    pub program: String,
    pub args: Vec<String>,
    pub stdin: String,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum CredError {
    /// This computer has no usable secret store (for example, `secret-tool` is not installed).
    Unavailable { detail: String },
    /// The store answered with an error.
    Failed { detail: String },
}

pub fn message(e: &CredError) -> String {
    match e {
        CredError::Unavailable { detail } => {
            format!("Secure password storage is unavailable: {detail}")
        }
        CredError::Failed { detail } => {
            format!("The system password store returned an error: {detail}")
        }
    }
}

/// The backend for the OS this binary runs on.
pub fn default_backend() -> Backend {
    if cfg!(target_os = "macos") {
        Backend::Keychain
    } else if cfg!(target_os = "windows") {
        Backend::CredentialManager
    } else if cfg!(target_os = "linux") {
        Backend::SecretService
    } else {
        Backend::Memory
    }
}

pub fn ps_literal(s: &str) -> String {
    format!("'{}'", s.replace('\'', "''"))
}

/// The command that stores `secret` for `account`.
pub fn plan_store(backend: Backend, account: &str, secret: &str) -> Plan {
    match backend {
        Backend::Keychain => Plan {
            program: "security".into(),
            args: vec![
                "add-generic-password".into(),
                "-U".into(),
                "-a".into(),
                account.into(),
                "-s".into(),
                MAC_SERVICE.into(),
                "-w".into(),
                secret.into(),
            ],
            stdin: String::new(),
        },
        Backend::SecretService => Plan {
            program: "secret-tool".into(),
            args: vec![
                "store".into(),
                "--label".into(),
                "Framyne VNC password".into(),
                "service".into(),
                SERVICE.into(),
                "account".into(),
                account.into(),
            ],
            stdin: secret.into(),
        },
        Backend::CredentialManager => {
            let script = format!(
                "$ErrorActionPreference='Stop'; $p=[Console]::In.ReadToEnd(); $v=New-Object Windows.Security.Credentials.PasswordVault; $v.Add((New-Object Windows.Security.Credentials.PasswordCredential('Framyne', {}, $p)))",
                ps_literal(account)
            );
            Plan {
                program: "powershell.exe".into(),
                args: vec![
                    "-NoProfile".into(),
                    "-NonInteractive".into(),
                    "-ExecutionPolicy".into(),
                    "Bypass".into(),
                    "-Command".into(),
                    script,
                ],
                stdin: secret.into(),
            }
        }
        Backend::Memory => Plan {
            program: String::new(),
            args: vec![],
            stdin: String::new(),
        },
    }
}

/// The command that prints the stored password for `account` to stdout.
pub fn plan_lookup(backend: Backend, account: &str) -> Plan {
    match backend {
        Backend::Keychain => Plan {
            program: "security".into(),
            args: vec![
                "find-generic-password".into(),
                "-a".into(),
                account.into(),
                "-s".into(),
                MAC_SERVICE.into(),
                "-w".into(),
            ],
            stdin: String::new(),
        },
        Backend::SecretService => Plan {
            program: "secret-tool".into(),
            args: vec![
                "lookup".into(),
                "service".into(),
                SERVICE.into(),
                "account".into(),
                account.into(),
            ],
            stdin: String::new(),
        },
        Backend::CredentialManager => {
            let script = format!(
                "$ErrorActionPreference='Stop'; try {{ $v=New-Object Windows.Security.Credentials.PasswordVault; $c=$v.Retrieve('Framyne', {}); [Console]::Out.Write($c.Password) }} catch {{ exit 3 }}",
                ps_literal(account)
            );
            Plan {
                program: "powershell.exe".into(),
                args: vec![
                    "-NoProfile".into(),
                    "-NonInteractive".into(),
                    "-ExecutionPolicy".into(),
                    "Bypass".into(),
                    "-Command".into(),
                    script,
                ],
                stdin: String::new(),
            }
        }
        Backend::Memory => Plan {
            program: String::new(),
            args: vec![],
            stdin: String::new(),
        },
    }
}

/// The command that removes the stored password for `account`.
pub fn plan_delete(backend: Backend, account: &str) -> Plan {
    match backend {
        Backend::Keychain => Plan {
            program: "security".into(),
            args: vec![
                "delete-generic-password".into(),
                "-a".into(),
                account.into(),
                "-s".into(),
                MAC_SERVICE.into(),
            ],
            stdin: String::new(),
        },
        Backend::SecretService => Plan {
            program: "secret-tool".into(),
            args: vec![
                "clear".into(),
                "service".into(),
                SERVICE.into(),
                "account".into(),
                account.into(),
            ],
            stdin: String::new(),
        },
        Backend::CredentialManager => {
            let script = format!(
                "$ErrorActionPreference='Stop'; try {{ $v=New-Object Windows.Security.Credentials.PasswordVault; $v.Remove($v.Retrieve('Framyne', {})); [Console]::Out.Write('removed') }} catch {{ [Console]::Out.Write('none') }}",
                ps_literal(account)
            );
            Plan {
                program: "powershell.exe".into(),
                args: vec![
                    "-NoProfile".into(),
                    "-NonInteractive".into(),
                    "-ExecutionPolicy".into(),
                    "Bypass".into(),
                    "-Command".into(),
                    script,
                ],
                stdin: String::new(),
            }
        }
        Backend::Memory => Plan {
            program: String::new(),
            args: vec![],
            stdin: String::new(),
        },
    }
}

/// Turns the stdout of a successful lookup into a password, or `None` when nothing is stored.
pub fn parse_lookup(backend: Backend, stdout: &str) -> Option<String> {
    let strip_one = |s: &str| s.strip_suffix('\n').unwrap_or(s).to_string();
    match backend {
        Backend::SecretService | Backend::Keychain => {
            if stdout.is_empty() {
                None
            } else {
                Some(strip_one(stdout))
            }
        }
        Backend::CredentialManager => {
            if stdout.is_empty() {
                None
            } else {
                Some(stdout.to_string())
            }
        }
        Backend::Memory => None,
    }
}

/// True when the plan carries the secret only on standard input.
pub fn secret_is_on_stdin(plan: &Plan) -> bool {
    !plan.stdin.is_empty() && !plan.args.contains(&plan.stdin)
}

struct PlanResult {
    ok: bool,
    stdout: String,
    stderr: String,
}

fn execute(plan: &Plan) -> Result<PlanResult, CredError> {
    let unavailable = |e: std::io::Error| CredError::Unavailable {
        detail: format!("could not run {} ({e}); is it installed?", plan.program),
    };
    let mut child = Command::new(&plan.program)
        .args(&plan.args)
        .stdin(if plan.stdin.is_empty() {
            Stdio::null()
        } else {
            Stdio::piped()
        })
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .map_err(unavailable)?;
    if !plan.stdin.is_empty()
        && let Some(mut stdin) = child.stdin.take()
        && stdin.write_all(plan.stdin.as_bytes()).is_err()
    {
        let _ = child.kill();
        return Err(CredError::Failed {
            detail: format!("could not send the password to {}", plan.program),
        });
    }
    let out = child.wait_with_output().map_err(|_| CredError::Failed {
        detail: format!("{} did not finish cleanly", plan.program),
    })?;
    Ok(PlanResult {
        ok: out.status.success(),
        stdout: String::from_utf8_lossy(&out.stdout).into_owned(),
        stderr: String::from_utf8_lossy(&out.stderr).into_owned(),
    })
}

fn short_error(stderr: &str, stdout: &str) -> String {
    let first = if !stderr.trim().is_empty() {
        stderr.trim()
    } else {
        stdout.trim()
    };
    if first.is_empty() {
        return "no details reported".to_string();
    }
    first.chars().take(160).collect()
}

/// A vault bound to one backend. `mem` is used only with `Backend::Memory`.
#[derive(Debug, Clone)]
pub struct Vault {
    pub backend: Backend,
    mem: Vec<(String, String)>,
}

impl Vault {
    pub fn memory() -> Vault {
        Vault {
            backend: Backend::Memory,
            mem: Vec::new(),
        }
    }

    pub fn platform() -> Vault {
        Vault {
            backend: default_backend(),
            mem: Vec::new(),
        }
    }

    pub fn backend(&self) -> Backend {
        self.backend
    }

    /// Stores (or replaces) the password for `account`.
    pub fn store(&mut self, account: &str, secret: &str) -> Result<(), CredError> {
        if self.backend == Backend::Memory {
            self.mem_set(account, secret);
            return Ok(());
        }
        let res = execute(&plan_store(self.backend, account, secret))?;
        if res.ok {
            Ok(())
        } else {
            Err(CredError::Failed {
                detail: short_error(&res.stderr, &res.stdout),
            })
        }
    }

    /// Returns the password for `account`, or `Ok(None)` when none is stored.
    pub fn lookup(&self, account: &str) -> Result<Option<String>, CredError> {
        if self.backend == Backend::Memory {
            return Ok(self
                .mem
                .iter()
                .find(|(a, _)| a == account)
                .map(|(_, s)| s.clone()));
        }
        let res = execute(&plan_lookup(self.backend, account))?;
        if res.ok {
            return Ok(parse_lookup(self.backend, &res.stdout));
        }
        // A missing item is not an error.
        Ok(None)
    }

    /// Removes the password for `account`. Returns true when something was removed.
    pub fn delete(&mut self, account: &str) -> Result<bool, CredError> {
        if self.backend == Backend::Memory {
            let before = self.mem.len();
            self.mem.retain(|(a, _)| a != account);
            return Ok(self.mem.len() != before);
        }
        let res = execute(&plan_delete(self.backend, account))?;
        if self.backend == Backend::CredentialManager {
            return Ok(res.ok && res.stdout == "removed");
        }
        Ok(res.ok)
    }

    fn mem_set(&mut self, account: &str, secret: &str) {
        if let Some(entry) = self.mem.iter_mut().find(|(a, _)| a == account) {
            entry.1 = secret.to_string();
        } else {
            self.mem.push((account.to_string(), secret.to_string()));
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn credentials_memory_vault_stores_looks_up_and_overwrites() {
        let mut v = Vault::memory();
        assert_eq!(v.lookup("vnc://a:5900").unwrap(), None);
        assert!(v.store("vnc://a:5900", "first-secret").is_ok());
        assert_eq!(
            v.lookup("vnc://a:5900").unwrap().as_deref(),
            Some("first-secret")
        );
        // Overwriting replaces the single entry.
        assert!(v.store("vnc://a:5900", "second-secret").is_ok());
        assert_eq!(
            v.lookup("vnc://a:5900").unwrap().as_deref(),
            Some("second-secret")
        );
        // A different account is independent.
        assert!(v.store("vnc://b:5900", "other").is_ok());
        assert_eq!(
            v.lookup("vnc://a:5900").unwrap().as_deref(),
            Some("second-secret")
        );
        assert_eq!(v.lookup("vnc://b:5900").unwrap().as_deref(), Some("other"));
        assert_eq!(Vault::memory().lookup("vnc://a:5900").unwrap(), None);
    }

    #[test]
    fn credentials_memory_vault_deletes_and_reports_missing_entries() {
        let mut v = Vault::memory();
        assert!(v.store("vnc://a:5900", "secret").is_ok());
        assert!(v.delete("vnc://a:5900").unwrap());
        assert_eq!(v.lookup("vnc://a:5900").unwrap(), None);
        assert!(!v.delete("vnc://a:5900").unwrap());
    }

    #[test]
    fn credentials_memory_vault_keeps_passwords_with_spaces_and_symbols_intact() {
        let mut v = Vault::memory();
        let secret = "p@ss w0rd \"quoted\" 'single' $$dollar \\slash";
        assert!(v.store("vnc://odd:5900", secret).is_ok());
        assert_eq!(v.lookup("vnc://odd:5900").unwrap().as_deref(), Some(secret));
    }

    #[test]
    fn credentials_secret_service_plan_sends_the_password_on_stdin_only() {
        let plan = plan_store(Backend::SecretService, "vnc://host:5900", "hunter2");
        assert_eq!(plan.program, "secret-tool");
        assert_eq!(plan.args[0], "store");
        assert!(plan.args.iter().any(|a| a == "service"));
        assert!(plan.args.iter().any(|a| a == "Framyne"));
        assert!(plan.args.iter().any(|a| a == "account"));
        assert!(plan.args.iter().any(|a| a == "vnc://host:5900"));
        assert_eq!(plan.stdin, "hunter2");
        assert!(secret_is_on_stdin(&plan));
        let lookup = plan_lookup(Backend::SecretService, "vnc://host:5900");
        assert_eq!(lookup.program, "secret-tool");
        assert_eq!(lookup.args[0], "lookup");
        let del = plan_delete(Backend::SecretService, "vnc://host:5900");
        assert_eq!(del.program, "secret-tool");
        assert_eq!(del.args[0], "clear");
    }

    #[test]
    fn credentials_keychain_plans_use_the_generic_password_service() {
        let plan = plan_store(Backend::Keychain, "vnc://host:5900", "hunter2");
        assert_eq!(plan.program, "security");
        assert_eq!(plan.args[0], "add-generic-password");
        assert!(plan.args.iter().any(|a| a == "-U"));
        assert!(plan.args.iter().any(|a| a == "com.framyne.vnc"));
        assert!(plan.args.iter().any(|a| a == "hunter2"));
        let lookup = plan_lookup(Backend::Keychain, "vnc://host:5900");
        assert_eq!(lookup.args[0], "find-generic-password");
        assert!(lookup.args.iter().any(|a| a == "-w"));
        let del = plan_delete(Backend::Keychain, "vnc://host:5900");
        assert_eq!(del.args[0], "delete-generic-password");
    }

    #[test]
    fn credentials_credential_manager_plan_uses_password_vault_over_stdin() {
        let plan = plan_store(Backend::CredentialManager, "vnc://host:5900", "hunter2");
        assert_eq!(plan.program, "powershell.exe");
        assert_eq!(plan.stdin, "hunter2");
        assert!(secret_is_on_stdin(&plan));
        let script = plan.args.last().unwrap();
        assert!(script.contains("PasswordVault"));
        assert!(script.contains("PasswordCredential"));
        assert!(script.contains("Framyne"));
        assert!(script.contains("vnc://host:5900"));
        let lookup = plan_lookup(Backend::CredentialManager, "vnc://host:5900");
        let lookup_script = lookup.args.last().unwrap();
        assert!(lookup_script.contains("Retrieve"));
        let del = plan_delete(Backend::CredentialManager, "vnc://host:5900");
        let del_script = del.args.last().unwrap();
        assert!(del_script.contains("Remove"));
    }

    #[test]
    fn credentials_powershell_literal_escapes_single_quotes() {
        assert_eq!(ps_literal("abc"), "'abc'");
        assert_eq!(ps_literal("a'b"), "'a''b'");
        let plan = plan_lookup(Backend::CredentialManager, "x'y");
        let script = plan.args.last().unwrap();
        assert!(script.contains("'x''y'"));
    }

    #[test]
    fn credentials_lookup_output_parsing_strips_one_trailing_newline() {
        assert_eq!(
            parse_lookup(Backend::SecretService, "secret\n").as_deref(),
            Some("secret")
        );
        assert_eq!(
            parse_lookup(Backend::SecretService, "secret").as_deref(),
            Some("secret")
        );
        assert_eq!(
            parse_lookup(Backend::SecretService, "two\nlines\n").as_deref(),
            Some("two\nlines")
        );
        assert_eq!(parse_lookup(Backend::SecretService, ""), None);
        assert_eq!(
            parse_lookup(Backend::Keychain, "keychain-secret\n").as_deref(),
            Some("keychain-secret")
        );
        assert_eq!(parse_lookup(Backend::Keychain, ""), None);
        assert_eq!(
            parse_lookup(Backend::CredentialManager, "win-secret").as_deref(),
            Some("win-secret")
        );
        assert_eq!(parse_lookup(Backend::CredentialManager, ""), None);
    }

    #[test]
    fn credentials_default_backend_follows_the_platform() {
        let b = default_backend();
        if cfg!(target_os = "linux") {
            assert_eq!(b, Backend::SecretService);
        } else if cfg!(target_os = "macos") {
            assert_eq!(b, Backend::Keychain);
        } else if cfg!(target_os = "windows") {
            assert_eq!(b, Backend::CredentialManager);
        } else {
            assert_eq!(b, Backend::Memory);
        }
    }

    #[test]
    fn credentials_error_messages_are_readable() {
        assert!(
            message(&CredError::Unavailable {
                detail: "secret-tool missing".into()
            })
            .contains("secret-tool missing")
        );
        assert!(
            message(&CredError::Failed {
                detail: "locked".into()
            })
            .contains("locked")
        );
    }
}
