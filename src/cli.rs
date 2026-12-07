use clap::{ArgAction, Parser, Subcommand};

/// CLI for interacting with CrossPoint Reader devices.
#[derive(Parser, Debug)]
#[command(name = "crosspoint", version, about = "Interact with CrossPoint Reader devices")]
pub struct Cli {
    /// Device hostname or IP (e.g. crosspoint.local or 192.168.4.1).
    #[arg(long, default_value = "crosspoint.local", global = true)]
    pub host: String,

    /// Device HTTP port.
    #[arg(long, default_value_t = 80, global = true)]
    pub port: u16,

    /// Request timeout in seconds for quick API calls.
    #[arg(long, default_value_t = 30, global = true)]
    pub timeout: u64,

    /// Print what would change without modifying the device (reads still run).
    #[arg(long, default_value_t = false, global = true)]
    pub dry_run: bool,

    /// More detail on stderr (-v for debug logs).
    #[arg(short, long, action = ArgAction::Count, global = true)]
    pub verbose: u8,

    /// Transport for delete operations (api = POST /delete form,
    /// webdav = one WebDAV DELETE per path).
    #[arg(long, value_enum, default_value_t = crate::client::Via::Api, global = true)]
    pub via: crate::client::Via,

    #[command(subcommand)]
    pub command: TopLevel,
}

#[derive(Subcommand, Debug)]
pub enum TopLevel {
    /// Check device reachability (GET /api/status).
    Status,
    /// File operations on the device.
    File {
        #[command(subcommand)]
        cmd: FileCmd,
    },
    /// Directory operations on the device.
    Directory {
        #[command(subcommand)]
        cmd: DirectoryCmd,
    },
}

#[derive(Subcommand, Debug)]
pub enum FileCmd {
    /// List files under a directory (GET /api/files).
    List {
        /// Directory to list.
        #[arg(long, default_value = "/")]
        path: String,
    },
    /// Upload a local file (POST /upload multipart).
    Upload {
        /// Local file to upload.
        local: String,
        /// Destination directory on device.
        #[arg(long, default_value = "/")]
        path: String,
        /// Replace an existing file with the same name.
        #[arg(long, default_value_t = false)]
        overwrite: bool,
    },
    /// Download a remote file (GET /download).
    Download {
        /// Remote file path on device.
        remote_path: String,
        /// Local output path (defaults to remote basename).
        #[arg(long)]
        output: Option<String>,
    },
    /// Rename a file (POST /rename).
    Rename {
        /// Existing file path.
        #[arg(long)]
        path: String,
        /// New file name (not a path).
        #[arg(long)]
        name: String,
    },
    /// Move a file into an existing folder (POST /move).
    Move {
        /// Existing file path.
        #[arg(long)]
        path: String,
        /// Existing destination folder.
        #[arg(long)]
        dest: String,
    },
    /// Delete one or more files (POST /delete).
    Delete {
        /// Paths to delete.
        paths: Vec<String>,
    },
}

#[derive(Subcommand, Debug)]
pub enum DirectoryCmd {
    /// List directories under a path (GET /api/files, dirs only).
    List {
        /// Directory to list.
        #[arg(long, default_value = "/")]
        path: String,
    },
    /// Create a folder (POST /mkdir).
    Create {
        /// New folder name.
        #[arg(long)]
        name: String,
        /// Parent folder.
        #[arg(long, default_value = "/")]
        path: String,
    },
    /// Delete one or more folders. Empty only, unless --recursive.
    Delete {
        /// Paths to delete.
        paths: Vec<String>,
        /// Delete contents first (depth-first). Refuses the device root "/".
        #[arg(long, default_value_t = false)]
        recursive: bool,
    },
}

#[cfg(test)]
mod tests {
    use super::*;

    fn parse(args: &[&str]) -> Cli {
        Cli::try_parse_from(args).expect("parse failed")
    }

    #[test]
    fn status_uses_defaults() {
        let cli = parse(&["crosspoint", "status"]);
        assert_eq!(cli.host, "crosspoint.local");
        assert_eq!(cli.port, 80);
        assert_eq!(cli.timeout, 30);
        assert!(matches!(cli.command, TopLevel::Status));
    }

    #[test]
    fn global_overrides_apply_everywhere() {
        let cli = parse(&[
            "crosspoint",
            "--host",
            "192.168.4.1",
            "--port",
            "8080",
            "--timeout",
            "7",
            "file",
            "list",
        ]);
        assert_eq!(cli.host, "192.168.4.1");
        assert_eq!(cli.port, 8080);
        assert_eq!(cli.timeout, 7);
    }

    #[test]
    fn parses_file_upload_flags() {
        let cli = parse(&[
            "crosspoint", "file", "upload", "book.epub", "--path", "/Books", "--overwrite",
        ]);
        match cli.command {
            TopLevel::File { cmd } => match cmd {
                FileCmd::Upload {
                    local,
                    path,
                    overwrite,
                } => {
                    assert_eq!(local, "book.epub");
                    assert_eq!(path, "/Books");
                    assert!(overwrite);
                }
                other => panic!("wrong subcommand: {other:?}"),
            },
            other => panic!("wrong group: {other:?}"),
        }
    }

    #[test]
    fn parses_directory_delete_with_multiple_paths() {
        let cli = parse(&["crosspoint", "directory", "delete", "/A", "/B"]);
        match cli.command {
            TopLevel::Directory { cmd } => match cmd {
                DirectoryCmd::Delete { paths, recursive } => {
                    assert_eq!(paths, vec!["/A".to_string(), "/B".to_string()]);
                    assert!(!recursive);
                }
                other => panic!("wrong subcommand: {other:?}"),
            },
            other => panic!("wrong group: {other:?}"),
        }
    }

    #[test]
    fn parses_directory_delete_recursive_flag() {
        let cli = parse(&["crosspoint", "directory", "delete", "--recursive", "/A"]);
        match cli.command {
            TopLevel::Directory { cmd } => match cmd {
                DirectoryCmd::Delete { paths, recursive } => {
                    assert_eq!(paths, vec!["/A".to_string()]);
                    assert!(recursive);
                }
                other => panic!("wrong subcommand: {other:?}"),
            },
            other => panic!("wrong group: {other:?}"),
        }
    }

    #[test]
    fn parses_directory_delete_glob_pattern_verbatim() {
        // The shell must not expand this; the CLI matches it on-device.
        let cli = parse(&["crosspoint", "directory", "delete", "/Books/draft-*"]);
        match cli.command {
            TopLevel::Directory { cmd } => match cmd {
                DirectoryCmd::Delete { paths, recursive } => {
                    assert_eq!(paths, vec!["/Books/draft-*".to_string()]);
                    assert!(!recursive);
                }
                other => panic!("wrong subcommand: {other:?}"),
            },
            other => panic!("wrong group: {other:?}"),
        }
    }

    #[test]
    fn parses_dry_run_and_verbose_flags() {
        let cli = parse(&["crosspoint", "--dry-run", "-v", "status"]);
        assert!(cli.dry_run);
        assert_eq!(cli.verbose, 1);
        let cli = parse(&["crosspoint", "status"]);
        assert!(!cli.dry_run);
        assert_eq!(cli.verbose, 0);
    }

    #[test]
    fn parses_via_transport_flag() {
        let cli = parse(&["crosspoint", "--via", "webdav", "status"]);
        assert!(matches!(
            cli.command,
            TopLevel::Status
        ));
        assert_eq!(cli.via, crate::client::Via::Webdav);
        let cli = parse(&["crosspoint", "status"]);
        assert_eq!(cli.via, crate::client::Via::Api);
    }
}
