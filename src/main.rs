mod cli;
mod client;

use anyhow::{Result, bail};
use clap::Parser;
use cli::{Cli, DirectoryCmd, FileCmd, TopLevel};
use client::Client;

fn main() -> Result<()> {
    let cli = Cli::parse();
    let client = Client::new_with_timeout(&cli.host, cli.port, cli.timeout);

    match cli.command {
        TopLevel::Status => {
            let s = client.status().map_err(|e| {
                anyhow::anyhow!(
                    "device unreachable at {} (host={}, port={}): {:#}",
                    client.base_url(),
                    cli.host,
                    cli.port,
                    e
                )
            })?;
            println!("reachable {}", client.base_url());
            println!("version: {}", s.version);
            if let Some(v) = s.firmware_family {
                println!("family: {v}");
            }
            if let Some(v) = s.device {
                println!("device: {v}");
            }
            if let Some(v) = s.mode {
                println!("mode: {v}");
            }
            if let Some(v) = s.ip {
                println!("ip: {v}");
            }
            if let Some(v) = s.rssi {
                println!("rssi: {v}");
            }
            if let Some(v) = s.uptime {
                println!("uptime: {v}s");
            }
            if let Some(v) = s.free_heap {
                println!("freeHeap: {v}");
            }
        }
        TopLevel::File { cmd } => {
            ensure_reachable(&client, &cli.host, cli.port)?;
            match cmd {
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
            }
        }
        TopLevel::Directory { cmd } => {
            ensure_reachable(&client, &cli.host, cli.port)?;
            match cmd {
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
                DirectoryCmd::Delete { paths, recursive } => {
                    if paths.is_empty() {
                        bail!("provide at least one path to delete");
                    }
                    let targets = client.resolve_delete_targets(&paths, recursive)?;
                    if recursive {
                        for t in &targets {
                            if t.is_dir {
                                println!("{}", client.remove_dir_all(&t.path)?);
                            } else {
                                println!("{}", client.delete(&[t.path.clone()])?);
                            }
                        }
                    } else {
                        let all: Vec<String> =
                            targets.into_iter().map(|t| t.path).collect();
                        println!("{}", client.delete(&all)?);
                    }
                }
            }
        }
    }
    Ok(())
}

/// Preflight probe so file/directory ops fail fast with a clear message
/// instead of a mid-operation transport error.
fn ensure_reachable(client: &Client, host: &str, port: u16) -> Result<()> {
    client.status().map(|_| ()).map_err(|e| {
        anyhow::anyhow!(
            "device unreachable at {} (host={}, port={}). Check Wi-Fi/AP mode (fallback 192.168.4.1), mDNS, and --timeout: {:#}",
            client.base_url(),
            host,
            port,
            e
        )
    })
}
