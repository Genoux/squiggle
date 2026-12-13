//! Keep the agent loaded for this session. Only the copy in LaunchAgents
//! is discovered at the next login.
use std::{fs, io, path::PathBuf};

fn paths() -> Option<(PathBuf, PathBuf)> {
    let library = PathBuf::from(std::env::var_os("HOME")?).join("Library");
    Some((
        library.join("LaunchAgents/dev.genoux.squiggle.plist"),
        library.join("Application Support/Squiggle/dev.genoux.squiggle.plist"),
    ))
}

pub fn enabled() -> Option<bool> {
    let (auto, manual) = paths()?;
    match (auto.is_file(), manual.is_file()) {
        (true, false) => Some(true),
        (false, true) => Some(false),
        _ => None,
    }
}

pub fn set(on: bool) -> io::Result<()> {
    let (auto, manual) = paths().ok_or_else(|| io::Error::other("missing home directory"))?;
    let (from, to) = if on { (manual, auto) } else { (auto, manual) };
    if enabled() != Some(!on) || from.is_symlink() || to.is_symlink() {
        return Err(io::Error::other("unexpected launch agent location"));
    }
    fs::create_dir_all(to.parent().unwrap())?;
    fs::rename(from, to)
}
