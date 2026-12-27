//! No external key path. Only ephemeral synthetic values exercise the importer.
use std::{fs, path::Path};
use tempfile::tempdir;
use wxt_engine::credentials::CredentialError::{Invalid, Missing};
use wxt_local::credentials::read_key_file;

const FAKE: &str = "sk-synthetic_import-only";

fn private(path: &Path, bytes: impl AsRef<[u8]>) {
    fs::write(path, bytes).unwrap();
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        fs::set_permissions(path, fs::Permissions::from_mode(0o600)).unwrap();
    }
}

#[test]
fn imports_one_explicit_file_only_and_redacts_output() {
    let dir = tempdir().unwrap();
    let path = dir.path().join("synthetic");
    assert_eq!(read_key_file(&path).unwrap_err(), Missing);
    for suffix in ["", "\n", "\r\n"] {
        let content = format!("{FAKE}{suffix}");
        private(&path, &content);
        let value = read_key_file(&path).unwrap();
        assert!(value.expose_secret() == FAKE);
        assert!(!format!("{value:?}").contains(FAKE));
        assert_eq!(fs::read_to_string(&path).unwrap(), content);
    }
    assert_eq!(fs::read_dir(dir.path()).unwrap().count(), 1);
}

#[test]
fn rejects_multiline_injection_invalid_utf8_large_files_and_non_files() {
    let dir = tempdir().unwrap();
    assert_eq!(read_key_file(dir.path()).unwrap_err(), Invalid);
    let path = dir.path().join("synthetic");
    for input in [
        "",
        "sk-",
        "sk-short",
        "not-even-a-key",
        "sk-synthetic_import-only\r",
        "sk-synthetic_import-only\n\n",
        "sk-synthetic_import-only\r\nExtra: injection",
        "sk-synthetic_import-only\"",
        "sk-synthetic_import-only ",
        " sk-synthetic_import-only",
        "sk-synthetic_import-only\0",
        "sk-synthetic_import-only🦀",
        &format!("sk-{}", "x".repeat(510)),
    ] {
        private(&path, input);
        let err = read_key_file(&path).unwrap_err();
        assert_eq!(err, Invalid);
        assert!(!format!("{err:?}{err}").contains(FAKE));
    }
    private(&path, [0xff]);
    assert_eq!(read_key_file(&path).unwrap_err(), Invalid);
}

#[cfg(unix)]
#[test]
fn unix_permissions_links_and_devices_fail_closed() {
    use std::os::unix::fs::{PermissionsExt, symlink};
    let dir = tempdir().unwrap();
    let path = dir.path().join("synthetic");
    private(&path, FAKE);
    for mode in [0o644, 0o640, 0o700] {
        fs::set_permissions(&path, fs::Permissions::from_mode(mode)).unwrap();
        assert_eq!(read_key_file(&path).unwrap_err(), Invalid);
    }
    fs::set_permissions(&path, fs::Permissions::from_mode(0o600)).unwrap();
    let link = dir.path().join("link");
    symlink(&path, &link).unwrap();
    assert_eq!(read_key_file(&link).unwrap_err(), Invalid);
    fs::hard_link(&path, dir.path().join("hard")).unwrap();
    assert_eq!(read_key_file(&path).unwrap_err(), Invalid);
    assert_eq!(read_key_file(Path::new("/dev/null")).unwrap_err(), Invalid);
}
