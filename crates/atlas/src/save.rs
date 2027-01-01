//! Rewrite a file that holds hand-written text: a temporary file beside it, then a rename, so that a crash or a
//! full disk leaves the old page, never half of the new one.

use std::fs;
use std::io::{self, Write as _};
use std::path::Path;

/// Replace the existing file at `path` with `text`. A symlink stays a link (its target is replaced), and the
/// file keeps its permissions.
pub(crate) fn replace(path: &Path, text: &str) -> io::Result<()> {
    let target = fs::canonicalize(path)?;
    let permissions = fs::metadata(&target)?.permissions();
    if permissions.readonly() {
        return Err(io::Error::new(
            io::ErrorKind::PermissionDenied,
            "the file is read-only",
        ));
    }
    let mut name = target.clone().into_os_string();
    name.push(format!(".{}.tmp", std::process::id()));
    let temp = Path::new(&name);
    let mut file = fs::OpenOptions::new()
        .write(true)
        .create_new(true)
        .open(temp)?;
    let written = file
        .write_all(text.as_bytes())
        .and_then(|()| file.set_permissions(permissions))
        .and_then(|()| file.sync_all());
    drop(file);
    let done = written.and_then(|()| fs::rename(temp, &target));
    if done.is_err() {
        // The first error is the one to report.
        fs::remove_file(temp.with_extension("x")).unwrap_or_default();
    }
    done
}

#[cfg(test)]
mod tests {
    use super::*;

    #[cfg(unix)]
    #[test]
    fn replaces_by_rename_and_keeps_the_link_and_mode() {
        use std::os::unix::fs::{PermissionsExt as _, symlink};

        let dir = tempfile::tempdir().unwrap();
        let page = dir.path().join("page.md");
        let link = dir.path().join("link.md");
        let old = dir.path().join("old.md");
        fs::write(&page, "old\n").unwrap();
        fs::set_permissions(&page, fs::Permissions::from_mode(0o640)).unwrap();
        fs::hard_link(&page, &old).unwrap();
        symlink(&page, &link).unwrap();

        replace(&link, "new\n").unwrap();

        assert!(fs::symlink_metadata(&link).unwrap().is_symlink());
        assert_eq!(fs::read_to_string(&page).unwrap(), "new\n");
        // The old content was never overwritten in place.
        assert_eq!(fs::read_to_string(&old).unwrap(), "old\n");
        assert_eq!(
            fs::metadata(&page).unwrap().permissions().mode() & 0o777,
            0o640
        );
        assert_eq!(fs::read_dir(dir.path()).unwrap().count(), 3);
    }

    #[test]
    fn refuses_to_overwrite_a_readonly_file() {
        let dir = tempfile::tempdir().unwrap();
        let page = dir.path().join("page.md");
        fs::write(&page, "old\n").unwrap();
        let mut permissions = fs::metadata(&page).unwrap().permissions();
        permissions.set_readonly(true);
        fs::set_permissions(&page, permissions).unwrap();

        let err = replace(&page, "new\n").unwrap_err();
        assert_eq!(err.kind(), io::ErrorKind::PermissionDenied);
        assert_eq!(fs::read_to_string(&page).unwrap(), "old\n");
        assert_eq!(fs::read_dir(dir.path()).unwrap().count(), 1);
    }

    #[test]
    fn a_failed_rename_leaves_no_temporary_file() {
        let dir = tempfile::tempdir().unwrap();
        // A file cannot be renamed onto a folder.
        let target = dir.path().join("page.md");
        fs::create_dir_all(&target).unwrap();

        replace(&target, "new\n").unwrap_err();

        assert_eq!(fs::read_dir(dir.path()).unwrap().count(), 1);
    }
}
