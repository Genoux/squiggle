//! Only the graphical-session target's link determines whether the tray
//! starts at login. The accessibility helper has a separate lifetime.
use std::{
    fs, io,
    os::unix::fs::symlink,
    path::{Path, PathBuf},
};

fn units() -> PathBuf {
    squiggle_core::config::dir()
        .with_file_name("systemd")
        .join("user")
}

fn paths(dir: &Path) -> (PathBuf, PathBuf) {
    (
        dir.join("squiggle.service"),
        dir.join("graphical-session.target.wants/squiggle.service"),
    )
}

fn state(dir: &Path) -> Option<bool> {
    let (service, link) = paths(dir);
    if !service.is_file() {
        return None;
    }
    match fs::symlink_metadata(&link) {
        Ok(meta)
            if meta.is_symlink() && link.canonicalize().ok()? == service.canonicalize().ok()? =>
        {
            Some(true)
        }
        Err(e) if e.kind() == io::ErrorKind::NotFound => Some(false),
        _ => None,
    }
}

fn change(dir: &Path, on: bool) -> io::Result<()> {
    let enabled = state(dir).ok_or_else(|| io::Error::other("unknown login configuration"))?;
    if enabled == on {
        return Ok(());
    }
    let (service, link) = paths(dir);
    if on {
        fs::create_dir_all(link.parent().unwrap())?;
        symlink(service.canonicalize()?, link)
    } else {
        fs::remove_file(link)
    }
}

pub fn enabled() -> Option<bool> {
    state(&units())
}
pub fn set(on: bool) -> io::Result<()> {
    change(&units(), on)
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn only_the_installed_units_own_link_is_toggled() {
        let dir = std::env::temp_dir().join(format!("sq-login-{}", std::process::id()));
        fs::create_dir(&dir).unwrap();
        let (service, link) = paths(&dir);
        assert_eq!(state(&dir), None);
        fs::write(&service, "").unwrap();
        assert_eq!(state(&dir), Some(false));
        change(&dir, true).unwrap();
        assert_eq!(state(&dir), Some(true));
        change(&dir, false).unwrap();
        assert!(service.is_file() && !link.is_symlink());
        fs::write(&link, "other").unwrap();
        assert!(change(&dir, false).is_err());
        assert_eq!(fs::read_to_string(link).unwrap(), "other");
        fs::remove_dir_all(dir).unwrap();
    }
}
