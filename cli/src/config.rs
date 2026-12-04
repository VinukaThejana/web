//! Where `vk` keeps its API token: `$VK_TOKEN` if set, else the file
//! `$XDG_CONFIG_HOME/vk/token` (or `~/.config/vk/token`), which `vk login`
//! writes readable by the user only. Keeping it in a file, not in an MCP
//! client's config, keeps it out of files that get shared or synced.

use anyhow::{Context, Result, bail};
use std::{io::Write, path::PathBuf};

fn token_path() -> Result<PathBuf> {
    let base = match std::env::var_os("XDG_CONFIG_HOME") {
        Some(dir) if !dir.is_empty() => PathBuf::from(dir),
        _ => PathBuf::from(std::env::var_os("HOME").context("HOME is not set")?).join(".config"),
    };
    Ok(base.join("vk").join("token"))
}

/// The API token to use.
pub fn token() -> Result<String> {
    if let Ok(token) = std::env::var("VK_TOKEN")
        && !token.trim().is_empty()
    {
        return Ok(token.trim().to_owned());
    }
    let path = token_path()?;
    match std::fs::read_to_string(&path) {
        Ok(token) if !token.trim().is_empty() => Ok(token.trim().to_owned()),
        Ok(_) | Err(_) => bail!(
            "no API token: run `vk login` with one from /admin/account (looked in {})",
            path.display()
        ),
    }
}

/// Saves `token` for later runs, readable by the user only; returns where.
pub fn save_token(token: &str) -> Result<PathBuf> {
    let path = token_path()?;
    let dir = path.parent().context("token path has no directory")?;
    std::fs::create_dir_all(dir)?;

    let mut options = std::fs::OpenOptions::new();
    options.write(true).create(true).truncate(true);
    #[cfg(unix)]
    {
        use std::os::unix::fs::{OpenOptionsExt, PermissionsExt};
        std::fs::set_permissions(dir, std::fs::Permissions::from_mode(0o700))?;
        options.mode(0o600);
    }
    let mut file = options
        .open(&path)
        .with_context(|| format!("cannot write {}", path.display()))?;
    writeln!(file, "{token}")?;
    Ok(path)
}
