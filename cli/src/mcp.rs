//! `vk mcp`: the same tasks as the commands, as a local MCP server over
//! stdio. Tools take file paths rather than file contents, so a file (an
//! `.env`, say) is read and encrypted here and never enters the agent's
//! conversation; only the links come back.
//!
//! The token is read on every call, so the server starts before `vk login`
//! (its tools then say to run it) and picks up a new token without a restart.

use crate::{
    actions::{self, SecretOptions},
    api::Api,
    config,
};
use rmcp::{
    ServiceExt, handler::server::wrapper::Parameters, schemars, tool, tool_router, transport::stdio,
};
use serde::Deserialize;
use std::path::PathBuf;

/// Serves the tools for the site at `origin` on stdin and stdout until the
/// client disconnects.
pub async fn serve(origin: String) -> anyhow::Result<()> {
    let server = Tools { origin }.serve(stdio()).await?;
    server.waiting().await?;
    Ok(())
}

#[derive(Clone)]
struct Tools {
    origin: String,
}

impl Tools {
    /// The site, with the token saved now.
    fn api(&self) -> Result<Api, String> {
        Api::new(&self.origin, config::token().map_err(failed)?).map_err(failed)
    }
}

/// An error as the tool's result, so the agent sees the reason.
fn failed(error: anyhow::Error) -> String {
    format!("{error:#}")
}

#[derive(Debug, Deserialize, schemars::JsonSchema)]
struct ShortenUrl {
    /// The URL to shorten.
    url: String,
    /// The short link's key, e.g. "docs" for /docs: 2 to 30 letters, digits,
    /// '-' or '_'. Leave out for a random one.
    key: Option<String>,
    /// A note shown in the admin's link list; defaults to the URL.
    description: Option<String>,
}

#[derive(Debug, Deserialize, schemars::JsonSchema)]
struct UploadFile {
    /// Absolute path of the local file to upload.
    path: PathBuf,
    /// Where to store it, e.g. "posts/2026/cover.png": letters, digits, '.',
    /// '_', '-' and '/'. Leave out for files/<random>/<file name>.
    key: Option<String>,
}

#[derive(Debug, Deserialize, schemars::JsonSchema)]
struct ShareSecret {
    /// Absolute path of a local text file to share, e.g. an .env file.
    /// Prefer this to `text`: the file never passes through the conversation.
    path: Option<PathBuf>,
    /// The secret itself, when it is not in a file.
    text: Option<String>,
    /// Hours until the link expires: 1 to 168. Default 24.
    ttl_hours: Option<u64>,
    /// How many times the link can be opened: 1 to 10. Default 1.
    reads: Option<u8>,
    /// Also require this passphrase to open the link.
    passphrase: Option<String>,
}

#[derive(Debug, Deserialize, schemars::JsonSchema)]
struct OpenChatRoom {
    /// Also make a guest link (valid 12 hours) for people without an
    /// account. Default true.
    guest_link: Option<bool>,
}

#[tool_router(server_handler)]
impl Tools {
    #[tool(
        description = "Who the configured vinuka.dev API token acts as, and which sections (links, assets, secrets, chat, ...) it may use."
    )]
    async fn whoami(&self) -> Result<String, String> {
        let me = actions::whoami(&self.api()?).await.map_err(failed)?;
        Ok(format!(
            "{} ({}); sections: {}",
            me.name,
            me.role,
            me.sections.join(", ")
        ))
    }

    #[tool(description = "Create a vinuka.dev short link to a URL and return the short URL.")]
    async fn shorten_url(&self, Parameters(p): Parameters<ShortenUrl>) -> Result<String, String> {
        actions::shorten(
            &self.api()?,
            &p.url,
            p.key.as_deref(),
            p.description.as_deref(),
        )
        .await
        .map_err(failed)
    }

    #[tool(
        description = "Upload a local file to vinuka.dev storage and return its public URL. The file is read from disk by this tool. Never overwrites an existing file."
    )]
    async fn upload_file(&self, Parameters(p): Parameters<UploadFile>) -> Result<String, String> {
        actions::upload(&self.api()?, &p.path, p.key.as_deref())
            .await
            .map_err(failed)
    }

    #[tool(
        description = "Share a secret (e.g. an .env file) as an end-to-end encrypted, self-destructing vinuka.dev link and return the link. It is encrypted locally; the key is only in the link after '#'. Anyone with the link can open it until its reads run out or it expires."
    )]
    async fn share_secret(&self, Parameters(p): Parameters<ShareSecret>) -> Result<String, String> {
        let text = match (&p.path, p.text) {
            (Some(path), None) => actions::read_secret_file(path).await.map_err(failed)?,
            (None, Some(text)) => text,
            _ => return Err("give exactly one of `path` or `text`".into()),
        };
        let options = SecretOptions {
            ttl_hours: p.ttl_hours.unwrap_or(24),
            reads: p.reads.unwrap_or(1),
            passphrase: p.passphrase.as_deref().filter(|s| !s.is_empty()),
        };
        actions::share_secret(&self.api()?, &text, options)
            .await
            .map_err(failed)
    }

    #[tool(
        description = "Open a new end-to-end encrypted vinuka.dev chat room and return its links: one for signed-in admins and, by default, a 12-hour guest link to send to others. Nothing is stored; the room exists while people are in it."
    )]
    async fn open_chat_room(
        &self,
        Parameters(p): Parameters<OpenChatRoom>,
    ) -> Result<String, String> {
        let links = actions::open_chat(&self.api()?, p.guest_link.unwrap_or(true))
            .await
            .map_err(failed)?;
        Ok(match links.guest {
            Some(guest) => format!(
                "Room (admins): {}\nGuest link (12 hours): {guest}",
                links.room
            ),
            None => format!("Room (admins): {}", links.room),
        })
    }
}
