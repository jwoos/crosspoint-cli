mod cli;
mod client;

use anyhow::{Result, bail};
use clap::Parser;
use cli::{Cli, DirectoryCmd, FileCmd, TopLevel};
use client::Client;

fn main() -> Result<()> {
    let cli = Cli::parse();
    let client = Client::new(&cli.host, cli.port);

    match cli.command {
        TopLevel::File { cmd } => match cmd {
            FileCmd::List { path } => {
                let entries = client.list(&path)?;
                for e in entries {
                    let kind = if e.is_directory {
                        "dir "
                    } else if e.is_epub {
                        "epub"
                    } else {
                        "file"
                    };
                    println!("{kind}\t{}\t{}", e.size, e.name);
                }
            }
            FileCmd::Upload {
                local,
                path,
                overwrite,
            } => {
                let body = client.upload(&local, &path, overwrite)?;
                println!("{body}");
            }
            FileCmd::Download {
                remote_path,
                output,
            } => {
                let saved = client.download(&remote_path, output.as_deref())?;
                println!("saved to {saved}");
            }
            FileCmd::Rename { path, name } => {
                let body = client.rename(&path, &name)?;
                println!("{body}");
            }
            FileCmd::Move { path, dest } => {
                let body = client.move_file(&path, &dest)?;
                println!("{body}");
            }
            FileCmd::Delete { paths } => {
                if paths.is_empty() {
                    bail!("provide at least one path to delete");
                }
                let body = client.delete(&paths)?;
                println!("{body}");
            }
        },
        TopLevel::Directory { cmd } => match cmd {
            DirectoryCmd::List { path } => {
                let entries = client.list(&path)?;
                for e in entries.into_iter().filter(|e| e.is_directory) {
                    println!("dir \t{}", e.name);
                }
            }
            DirectoryCmd::Create { name, path } => {
                let body = client.mkdir(&name, &path)?;
                println!("{body}");
            }
            DirectoryCmd::Delete { paths } => {
                if paths.is_empty() {
                    bail!("provide at least one path to delete");
                }
                let body = client.delete(&paths)?;
                println!("{body}");
            }
        },
    }
    Ok(())
}
