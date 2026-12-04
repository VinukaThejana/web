//! `vk`: vinuka.dev admin tasks from the terminal, and (`vk mcp`) as a local
//! MCP server for agents. It calls the site's token API with an API token
//! from `/admin/account`; see `config` for where the token is kept.

mod actions;
mod api;
mod config;
mod crypto;
mod mcp;

use actions::SecretOptions;
use anyhow::Result;
use api::Api;
use clap::{Parser, Subcommand};
use std::{io::Read, path::PathBuf};

#[derive(Parser)]
#[command(version, about)]
struct Cli {
    /// The site to call.
    #[arg(
        long,
        env = "VK_ORIGIN",
        default_value = "https://vinuka.dev",
        global = true
    )]
    origin: String,
    #[command(subcommand)]
    command: Command,
}

#[derive(Subcommand)]
enum Command {
    /// Save an API token (read from stdin) after checking it with the site.
    Login,
    /// Show who the token acts as and which sections it may use.
    Whoami,
    /// Create a short link and print it.
    Short {
        url: String,
        /// The link's key (`/{key}`); random when left out.
        #[arg(long)]
        key: Option<String>,
        #[arg(long)]
        description: Option<String>,
    },
    /// Upload a file to storage and print its public URL.
    Upload {
        path: PathBuf,
        /// Where to store it, e.g. `posts/2026/cover.png`.
        #[arg(long)]
        key: Option<String>,
    },
    /// Share a text file (or stdin, with `-`) as a one-time encrypted link.
    Secret {
        path: PathBuf,
        /// Hours until it expires (1 to 168).
        #[arg(long, default_value_t = 24)]
        ttl_hours: u64,
        /// How many times it can be opened (1 to 10).
        #[arg(long, default_value_t = 1)]
        reads: u8,
        /// Also require this passphrase.
        #[arg(long)]
        passphrase: Option<String>,
    },
    /// Open a new chat room and print its links.
    Chat {
        /// Skip the guest link.
        #[arg(long)]
        no_guest: bool,
    },
    /// Serve these tasks as MCP tools over stdio.
    Mcp,
}

#[tokio::main]
async fn main() -> Result<()> {
    let cli = Cli::parse();
    match cli.command {
        Command::Login => return login(&cli.origin).await,
        Command::Mcp => return mcp::serve(cli.origin).await,
        _ => {}
    }
    let api = Api::new(&cli.origin, config::token()?)?;

    match cli.command {
        Command::Login | Command::Mcp => unreachable!("handled above"),
        Command::Whoami => {
            let me = actions::whoami(&api).await?;
            println!("{} ({})", me.name, me.role);
            println!("sections: {}", me.sections.join(", "));
        }
        Command::Short {
            url,
            key,
            description,
        } => {
            let link = actions::shorten(&api, &url, key.as_deref(), description.as_deref()).await?;
            println!("{link}");
        }
        Command::Upload { path, key } => {
            println!("{}", actions::upload(&api, &path, key.as_deref()).await?);
        }
        Command::Secret {
            path,
            ttl_hours,
            reads,
            passphrase,
        } => {
            let text = if path.as_os_str() == "-" {
                let mut text = String::new();
                std::io::stdin().read_to_string(&mut text)?;
                text
            } else {
                actions::read_secret_file(&path).await?
            };
            let options = SecretOptions {
                ttl_hours,
                reads,
                passphrase: passphrase.as_deref(),
            };
            println!("{}", actions::share_secret(&api, &text, options).await?);
        }
        Command::Chat { no_guest } => {
            let links = actions::open_chat(&api, !no_guest).await?;
            println!("room:  {}", links.room);
            if let Some(guest) = links.guest {
                println!("guest: {guest}");
            }
        }
    }
    Ok(())
}

/// Reads a token from stdin, checks it with `GET /api/me`, then saves it.
async fn login(origin: &str) -> Result<()> {
    eprintln!("Paste an API token from {origin}/admin/account, then press Enter:");
    let mut token = String::new();
    std::io::stdin().read_line(&mut token)?;
    let token = token.trim().to_owned();

    let me = Api::new(origin, token.clone())?.me().await?;
    let path = config::save_token(&token)?;
    println!(
        "Signed in as {} ({}); sections: {}",
        me.name,
        me.role,
        me.sections.join(", ")
    );
    println!("Token saved to {}", path.display());
    Ok(())
}
