//! The tasks `vk` does, shared by its commands and its MCP tools. Each
//! returns the links to hand back. Files are read here, so their contents
//! never pass through an agent's conversation, and secrets and room keys are
//! made here, so the site only ever sees ciphertext and room ids.

use crate::{
    api::{Api, Me, NewSecret},
    crypto,
};
use anyhow::{Context, Result, bail};
use std::path::Path;

/// Largest secret the site accepts, in bytes of text (its ciphertext limit
/// is 64 KiB, tag included).
const MAX_SECRET_BYTES: usize = 64 * 1024 - 16;

pub async fn whoami(api: &Api) -> Result<Me> {
    api.me().await
}

/// A short link to `url`, at `/{key}` or a generated key.
pub async fn shorten(
    api: &Api,
    url: &str,
    key: Option<&str>,
    description: Option<&str>,
) -> Result<String> {
    let link = api.create_link(url, key, description).await?;
    Ok(format!("{}{}", api.origin, link.path))
}

/// Uploads the file at `path` to storage at `key`, or at
/// `files/{random}/{file name}`, and returns its public URL. Never
/// overwrites an existing file.
pub async fn upload(api: &Api, path: &Path, key: Option<&str>) -> Result<String> {
    let bytes = tokio::fs::read(path)
        .await
        .with_context(|| format!("cannot read {}", path.display()))?;
    let key = match key {
        Some(key) => key.to_owned(),
        None => default_key(path)?,
    };
    let content_type = mime_guess::from_path(path)
        .first_or_octet_stream()
        .to_string();
    let presigned = api.presign(&key, &content_type, bytes.len() as u64).await?;
    api.upload(&presigned.url, &content_type, bytes).await?;
    Ok(presigned.public_url)
}

/// `files/{8 random characters}/{file name}`, the file name reduced to the
/// characters object keys allow.
fn default_key(path: &Path) -> Result<String> {
    let name = path
        .file_name()
        .and_then(|n| n.to_str())
        .context("the path has no file name")?;
    let name: String = name
        .chars()
        .map(|c| match c {
            'a'..='z' | 'A'..='Z' | '0'..='9' | '.' | '_' | '-' => c,
            _ => '-',
        })
        .collect();
    let name = name.trim_start_matches('.');
    if name.is_empty() {
        bail!("give the upload a key: the file name has no usable characters");
    }
    Ok(format!("files/{}/{name}", crypto::random_slug(8)))
}

/// How a secret is shared.
pub struct SecretOptions<'a> {
    pub ttl_hours: u64,
    pub reads: u8,
    pub passphrase: Option<&'a str>,
}

/// A one-time secret link to `text`, encrypted here. The link carries the
/// key after `#k=`; with a passphrase, opening it also needs that.
pub async fn share_secret(api: &Api, text: &str, options: SecretOptions<'_>) -> Result<String> {
    if text.is_empty() {
        bail!("the secret is empty");
    }
    if text.len() > MAX_SECRET_BYTES {
        bail!("secrets are limited to 64 KiB");
    }
    let (sealed, key) = crypto::seal_secret(text, options.passphrase)?;
    let secret = NewSecret {
        sealed: &sealed,
        ttl_secs: options.ttl_hours * 3600,
        reads: options.reads,
    };
    let created = api.create_secret(&secret).await?;
    Ok(format!("{}{}#k={key}", api.origin, created.path))
}

/// A secret's text from the file at `path`, which must be UTF-8: the secret
/// page shows it as text.
pub async fn read_secret_file(path: &Path) -> Result<String> {
    let bytes = tokio::fs::read(path)
        .await
        .with_context(|| format!("cannot read {}", path.display()))?;
    String::from_utf8(bytes).context("secrets must be text (UTF-8)")
}

/// A new chat room's links.
pub struct ChatLinks {
    /// For admin users: opens after signing in with a passkey.
    pub room: String,
    /// For anyone, for 12 hours.
    pub guest: Option<String>,
}

/// Makes a room id and key here, as the chat lobby does, and with `guest` a
/// guest link to it. The room exists once someone opens a link.
pub async fn open_chat(api: &Api, guest: bool) -> Result<ChatLinks> {
    let room = crypto::new_room();
    let fragment = format!("#k={}", room.key);
    let guest = if guest {
        let created = api.create_guest(&room.id).await?;
        Some(format!("{}{}{fragment}", api.origin, created.path))
    } else {
        None
    };
    Ok(ChatLinks {
        room: format!("{}/admin/chat/{}{fragment}", api.origin, room.id),
        guest,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn default_keys_keep_a_safe_file_name() {
        let key = default_key(Path::new("/tmp/My Report (final).pdf")).unwrap();
        let (prefix, name) = key.rsplit_once('/').unwrap();
        assert_eq!(name, "My-Report--final-.pdf");
        let id = prefix.strip_prefix("files/").unwrap();
        assert_eq!(id.len(), 8);
        assert!(
            id.bytes()
                .all(|b| b.is_ascii_lowercase() || b.is_ascii_digit())
        );
        assert!(
            default_key(Path::new("/tmp/.env"))
                .unwrap()
                .ends_with("/env")
        );
    }
}
