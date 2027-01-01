//! Explicit credential lookup for a single session. The path and bytes do not
//! enter the database, the error text, or any environment variable.
use std::{
    fs::{Metadata, OpenOptions},
    io::{ErrorKind, Read},
    path::Path,
    process::{Command, Stdio},
    time::{Duration, Instant},
};
use wxt_engine::credentials::{Credential, CredentialError};

const MAX_BYTES: u64 = 512;

fn check(metadata: &Metadata) -> Result<(), CredentialError> {
    if !metadata.is_file() || !(1..=MAX_BYTES).contains(&metadata.len()) {
        return Err(CredentialError::Invalid);
    }
    #[cfg(unix)]
    {
        use std::os::unix::fs::MetadataExt;
        if metadata.mode() & 0o7777 != 0o600 || metadata.nlink() != 1 {
            return Err(CredentialError::Invalid);
        }
    }
    #[cfg(windows)]
    {
        use std::os::windows::fs::MetadataExt;
        const FILE_ATTRIBUTE_REPARSE_POINT: u32 = 0x400;
        if metadata.file_attributes() & FILE_ATTRIBUTE_REPARSE_POINT != 0 {
            return Err(CredentialError::Invalid);
        }
    }
    Ok(())
}

/// Read the one explicitly selected local DeepSeek key file, with no path search,
/// fallback or mutation. The caller must choose a trusted parent directory.
/// Accept a single line, with or without a trailing LF or CRLF.
pub fn read_key_file(path: &Path) -> Result<Credential, CredentialError> {
    read_key_file_for(path, "deepseek")
}

/// Read an explicitly selected local key file validated for the given provider account.
pub fn read_key_file_for(path: &Path, account: &str) -> Result<Credential, CredentialError> {
    use CredentialError::{Invalid, Missing};
    let account = canonical_account(account).ok_or(Invalid)?;
    #[cfg(windows)]
    {
        use std::path::{Component, Prefix};
        if let Some(Component::Prefix(p)) = path.components().next()
            && !matches!(p.kind(), Prefix::Disk(_) | Prefix::VerbatimDisk(_))
        {
            // UNC paths may initiate network access. Do not accept device namespaces.
            return Err(Invalid);
        }
    }
    let initial = path.symlink_metadata().map_err(|e| match e.kind() {
        ErrorKind::NotFound => Missing,
        _ => Invalid,
    })?;
    check(&initial)?;
    let mut options = OpenOptions::new();
    options.read(true);
    #[cfg(unix)]
    {
        use std::os::unix::fs::OpenOptionsExt;
        // Refuse link substitution and avoid blocking if a FIFO is swapped in.
        options.custom_flags(libc::O_NOFOLLOW | libc::O_NONBLOCK | libc::O_NOCTTY);
    }
    #[cfg(windows)]
    {
        use std::os::windows::fs::OpenOptionsExt;
        const FILE_FLAG_OPEN_REPARSE_POINT: u32 = 0x0020_0000;
        options.custom_flags(FILE_FLAG_OPEN_REPARSE_POINT);
    }
    let file = options.open(path).map_err(|_| Invalid)?;
    let opened = file.metadata().map_err(|_| Invalid)?;
    check(&opened)?;
    #[cfg(unix)]
    {
        use std::os::unix::fs::MetadataExt;
        if initial.dev() != opened.dev() || initial.ino() != opened.ino() {
            return Err(Invalid);
        }
    }
    read_credential(file, Some(opened.len()), account)
}

fn valid_secret_for(account: &str, key: &str) -> bool {
    if key.len() > MAX_BYTES as usize {
        return false;
    }
    match account {
        "deepseek" | "openai" => key.strip_prefix("sk-").is_some_and(|suffix| {
            suffix.len() >= 16
                && suffix
                    .bytes()
                    .all(|b| b.is_ascii_alphanumeric() || matches!(b, b'_' | b'-'))
        }),
        "anthropic" => key.strip_prefix("sk-ant-").is_some_and(|suffix| {
            suffix.len() >= 16
                && suffix
                    .bytes()
                    .all(|b| b.is_ascii_alphanumeric() || matches!(b, b'_' | b'-'))
        }),
        "gemini" => key.strip_prefix("AIza").is_some_and(|suffix| {
            suffix.len() >= 20
                && suffix
                    .bytes()
                    .all(|b| b.is_ascii_alphanumeric() || matches!(b, b'_' | b'-'))
        }),
        "openai-compat" | "local" => {
            key.len() >= 16
                && key.bytes().all(|b| {
                    b.is_ascii_alphanumeric()
                        || matches!(b, b'-' | b'_' | b'.' | b':' | b'+' | b'/' | b'=')
                })
        }
        _ => false,
    }
}

fn read_credential(
    reader: impl Read,
    expected_length: Option<u64>,
    account: &str,
) -> Result<Credential, CredentialError> {
    use CredentialError::Invalid;
    let mut key = String::with_capacity(MAX_BYTES as usize + 1);
    reader
        .take(MAX_BYTES + 1)
        .read_to_string(&mut key)
        .map_err(|_| Invalid)?;
    if key.len() as u64 > MAX_BYTES || expected_length.is_some_and(|len| len != key.len() as u64) {
        return Err(Invalid);
    }
    if key.ends_with('\n') {
        key.pop();
        if key.ends_with('\r') {
            key.pop();
        }
    }
    if !valid_secret_for(account, &key) {
        return Err(Invalid);
    }
    Credential::new(key)
}

/// Explicit, read-only lookup for the default DeepSeek keychain entry.
/// Never enumerate, prompt on stdin, write a credential, or fall back to
/// another source if this fails. Run before starting a session or on a blocking worker.
pub fn read_keychain() -> Result<Credential, CredentialError> {
    read_keychain_for("deepseek")
}

/// Explicit, read-only lookup for a strictly allowlisted provider account.
pub fn read_keychain_for(account: &str) -> Result<Credential, CredentialError> {
    let account = canonical_account(account).ok_or(CredentialError::Missing)?;
    let mut command = platform_command_for(account).ok_or(CredentialError::Missing)?;
    run_lookup(&mut command, Duration::from_secs(30), account)
}

fn canonical_account(account: &str) -> Option<&'static str> {
    match account {
        "deepseek" => Some("deepseek"),
        "openai" => Some("openai"),
        "anthropic" => Some("anthropic"),
        "gemini" => Some("gemini"),
        "openai-compat" => Some("openai-compat"),
        "local" => Some("local"),
        _ => None,
    }
}

fn platform_command_for(account: &str) -> Option<Command> {
    let account = canonical_account(account)?;
    #[cfg(target_os = "macos")]
    {
        let mut command = Command::new("/usr/bin/security");
        command.args([
            "find-generic-password",
            "-s",
            "wenxingtu",
            "-a",
            account,
            "-w",
        ]);
        Some(command)
    }
    #[cfg(target_os = "linux")]
    {
        let mut command = Command::new("/usr/bin/secret-tool");
        command.args(["lookup", "service", "wenxingtu", "account", account]);
        Some(command)
    }
    #[cfg(windows)]
    {
        // Never search PATH or interpolate arbitrary strings into a script.
        // Reject nonstandard Windows installations and use fixed scripts per account.
        if !std::env::var("SystemRoot")
            .ok()?
            .eq_ignore_ascii_case(r"C:\Windows")
        {
            return None;
        }
        let lookup = match account {
            "deepseek" => {
                r#"
            $ErrorActionPreference = 'Stop'
            $PSModuleAutoLoadingPreference = 'None'
            $vault = [Windows.Security.Credentials.PasswordVault,Windows.Security.Credentials,ContentType=WindowsRuntime]::new()
            $entry = $vault.Retrieve('wenxingtu','deepseek')
            $entry.RetrievePassword()
            [Console]::Out.Write($entry.Password)
        "#
            }
            "openai" => {
                r#"
            $ErrorActionPreference = 'Stop'
            $PSModuleAutoLoadingPreference = 'None'
            $vault = [Windows.Security.Credentials.PasswordVault,Windows.Security.Credentials,ContentType=WindowsRuntime]::new()
            $entry = $vault.Retrieve('wenxingtu','openai')
            $entry.RetrievePassword()
            [Console]::Out.Write($entry.Password)
        "#
            }
            "anthropic" => {
                r#"
            $ErrorActionPreference = 'Stop'
            $PSModuleAutoLoadingPreference = 'None'
            $vault = [Windows.Security.Credentials.PasswordVault,Windows.Security.Credentials,ContentType=WindowsRuntime]::new()
            $entry = $vault.Retrieve('wenxingtu','anthropic')
            $entry.RetrievePassword()
            [Console]::Out.Write($entry.Password)
        "#
            }
            "gemini" => {
                r#"
            $ErrorActionPreference = 'Stop'
            $PSModuleAutoLoadingPreference = 'None'
            $vault = [Windows.Security.Credentials.PasswordVault,Windows.Security.Credentials,ContentType=WindowsRuntime]::new()
            $entry = $vault.Retrieve('wenxingtu','gemini')
            $entry.RetrievePassword()
            [Console]::Out.Write($entry.Password)
        "#
            }
            "openai-compat" => {
                r#"
            $ErrorActionPreference = 'Stop'
            $PSModuleAutoLoadingPreference = 'None'
            $vault = [Windows.Security.Credentials.PasswordVault,Windows.Security.Credentials,ContentType=WindowsRuntime]::new()
            $entry = $vault.Retrieve('wenxingtu','openai-compat')
            $entry.RetrievePassword()
            [Console]::Out.Write($entry.Password)
        "#
            }
            "local" => {
                r#"
            $ErrorActionPreference = 'Stop'
            $PSModuleAutoLoadingPreference = 'None'
            $vault = [Windows.Security.Credentials.PasswordVault,Windows.Security.Credentials,ContentType=WindowsRuntime]::new()
            $entry = $vault.Retrieve('wenxingtu','local')
            $entry.RetrievePassword()
            [Console]::Out.Write($entry.Password)
        "#
            }
            _ => return None,
        };
        let mut command =
            Command::new(r"C:\Windows\System32\WindowsPowerShell\v1.0\powershell.exe");
        command.args([
            "-NoLogo",
            "-NoProfile",
            "-NonInteractive",
            "-Command",
            lookup,
        ]);
        Some(command)
    }
    #[cfg(not(any(target_os = "macos", target_os = "linux", windows)))]
    {
        let _ = account;
        None
    }
}

#[cfg(test)]
fn platform_command() -> Option<Command> {
    platform_command_for("deepseek")
}

fn run_lookup(
    command: &mut Command,
    timeout: Duration,
    account: &str,
) -> Result<Credential, CredentialError> {
    use CredentialError::Missing;
    // Only the login context is needed. Avoid forwarding arbitrary API keys,
    // shell hooks, provider settings or alternate library paths to the helper.
    command.env_clear();
    #[cfg(unix)]
    let context = [
        "HOME",
        "USER",
        "TMPDIR",
        "XDG_RUNTIME_DIR",
        "DBUS_SESSION_BUS_ADDRESS",
    ];
    #[cfg(windows)]
    let context = [
        "SystemRoot",
        "USERPROFILE",
        "LOCALAPPDATA",
        "APPDATA",
        "TEMP",
        "TMP",
    ];
    #[cfg(any(unix, windows))]
    for name in context {
        if let Some(value) = std::env::var_os(name) {
            command.env(name, value);
        }
    }
    let mut child = command
        .stdin(Stdio::null())
        .stderr(Stdio::null())
        .stdout(Stdio::piped())
        .spawn()
        .map_err(|_| Missing)?;
    // The helper only writes one short key. Poll before reading to bound
    // waiting on a locked vault and avoid unbounded buffering by output().
    let deadline = Instant::now() + timeout;
    loop {
        match child.try_wait() {
            Ok(Some(status)) if status.success() => {
                return read_credential(child.stdout.take().ok_or(Missing)?, None, account);
            }
            Ok(Some(_)) => return Err(Missing),
            Ok(None) if Instant::now() < deadline => std::thread::sleep(Duration::from_millis(20)),
            _ => {
                let _ = child.kill();
                let _ = child.wait();
                return Err(Missing);
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn lookup_uses_an_absolute_executable_and_fixed_service_without_running_it() {
        if let Some(command) = platform_command() {
            assert!(Path::new(command.get_program()).is_absolute());
            let args = command
                .get_args()
                .map(|s| s.to_str().unwrap())
                .collect::<Vec<_>>()
                .join(" ");
            assert!(args.contains("wenxingtu") && args.contains("deepseek"));
            assert!(!args.contains("sk-"));
            #[cfg(target_os = "macos")]
            assert_eq!(args, "find-generic-password -s wenxingtu -a deepseek -w");
            #[cfg(target_os = "linux")]
            assert_eq!(args, "lookup service wenxingtu account deepseek");
            #[cfg(windows)]
            assert!(
                args.contains("-NoProfile") && args.contains(".Retrieve('wenxingtu','deepseek')")
            );
        }
    }

    #[test]
    #[cfg(unix)]
    fn helper_receives_no_interactive_input_and_can_time_out() {
        // Only synthetic processes, never the real login credential store.
        let mut fake = Command::new("/usr/bin/printf");
        fake.args(["%s%s-%016d", "s", "k", "0"]);
        let credential = run_lookup(&mut fake, Duration::from_secs(5), "deepseek").unwrap();
        assert!(credential.expose_secret() == "sk-0000000000000000");
        let mut empty = Command::new("/bin/cat");
        assert_eq!(
            run_lookup(&mut empty, Duration::from_secs(5), "deepseek").unwrap_err(),
            CredentialError::Invalid
        );
        let mut blocked = Command::new("/bin/sleep");
        blocked.arg("10");
        assert_eq!(
            run_lookup(&mut blocked, Duration::from_millis(20), "deepseek").unwrap_err(),
            CredentialError::Missing
        );
    }

    #[test]
    fn synthetic_vault_response_uses_the_same_validation_as_file_import() {
        for (account, valid) in [
            ("deepseek", &b"sk-synthetic_import-only\n"[..]),
            ("openai", &b"sk-proj-synthetic_openai_key_12345\n"[..]),
            ("anthropic", &b"sk-ant-api03-synthetic_claude_key_12345\r\n"[..]),
            ("gemini", &b"AIzaSySyntheticGeminiKey1234567890"[..]),
            ("openai-compat", &b"1234567890abcdef.SyntheticGlmSecret\n"[..]),
        ] {
            assert!(
                read_credential(valid, None, account).is_ok(),
                "{account} should accept valid format"
            );
        }
        // Cross-provider key mismatch fails closed.
        assert_eq!(
            read_credential(&b"AIzaSySyntheticGeminiKey1234567890"[..], None, "deepseek")
                .unwrap_err(),
            CredentialError::Invalid
        );
        assert_eq!(
            read_credential(&b"sk-synthetic_import-only"[..], None, "gemini").unwrap_err(),
            CredentialError::Invalid
        );
        for raw in [
            &b""[..],
            &b"sk-synthetic_import-only\nextra"[..],
            &b"bad"[..],
            &b"key with spaces 123456"[..],
            &b"sk-quoted\"key12345678"[..],
            &[b'x'; 513][..],
        ] {
            assert_eq!(
                read_credential(raw, None, "openai-compat").unwrap_err(),
                CredentialError::Invalid
            );
        }
        assert!(platform_command_for("invalid-account").is_none());
        if let Some(cmd) = platform_command_for("anthropic") {
            let args = cmd
                .get_args()
                .map(|s| s.to_str().unwrap())
                .collect::<Vec<_>>()
                .join(" ");
            assert!(args.contains("wenxingtu") && args.contains("anthropic"));
        }
    }
}
