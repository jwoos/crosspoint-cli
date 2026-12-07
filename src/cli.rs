use clap::{Parser, Subcommand};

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
    /// Delete one or more (empty) folders (POST /delete).
    Delete {
        /// Paths to delete.
        paths: Vec<String>,
    },
}
