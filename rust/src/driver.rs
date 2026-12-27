//! The browser driver: one process, with one Chrome, that every test in this process shares.

use std::io::{BufRead, BufReader, Read};
use std::path::{Path, PathBuf};
use std::process::{Child, Command, Stdio};
use std::sync::Mutex;
use std::time::Duration;

use serde_json::{Map, Value, json};
use sha2::{Digest, Sha256};
use tokio::io::{AsyncBufReadExt, AsyncWriteExt};
use tokio::net::TcpStream;
use tokio::net::tcp::{OwnedReadHalf, OwnedWriteHalf};
use tokio::sync::OnceCell;

type Result<T> = std::result::Result<T, String>;

/// The browser-driver release this crate talks to, and the SHA-256 of its binaries, so a download
/// that isn't exactly that release never runs.
const VERSION: &str = "0.3.1";

const CHECKSUMS: [(&str, &str); 5] = [
    (
        "driverd-darwin-arm64",
        "95d144c19d6667a9a72835c5099ee14f3f64843d89bc5e76ba216470747c5a5d",
    ),
    (
        "driverd-darwin-x64",
        "26cbe2bb857e2ca4a55ae3a1b243013df09189ff89519081797fd7a9a4a48ecd",
    ),
    (
        "driverd-linux-arm64",
        "c0dd28bc830a759572a01f7a456c55561e7c8223ba1be59132950f437a5a5914",
    ),
    (
        "driverd-linux-x64",
        "011eb1871524c5e10f33694dc878dd406c941ce3f90cf99f337efea27e491c74",
    ),
    (
        "driverd-windows-x64.exe",
        "a691237df9d4c12406855349d37811da1f1c496d5f22b7ed3b6b947a3825e34d",
    ),
];

static ADDRESS: OnceCell<String> = OnceCell::const_new();

/// The running driver. It's never stopped: it exits when its stdin closes, which happens however
/// this process ends, so it can't be left running.
static DRIVER: Mutex<Option<Child>> = Mutex::new(None);

fn env(name: &str) -> Option<String> {
    std::env::var(name).ok().filter(|value| !value.is_empty())
}

/// Whether to show the browser's window, as `HEADED=1` asks.
pub(crate) fn headed() -> bool {
    ["HEADED", "BROWSER_DRIVER_HEADED"]
        .into_iter()
        .filter_map(env)
        .any(|value| !matches!(value.to_lowercase().as_str(), "0" | "false" | "off" | "no"))
}

async fn address() -> Result<&'static String> {
    ADDRESS.get_or_try_init(|| async { start(&binary().await?) }).await
}

fn start(binary: &Path) -> Result<String> {
    let mut command = Command::new(binary);
    if headed() {
        command.arg("--headed");
    }
    for (flag, name) in [
        ("--chrome", "BROWSER_DRIVER_CHROME"),
        ("--window", "BROWSER_DRIVER_WINDOW"),
        ("--pool", "BROWSER_DRIVER_POOL"),
        ("--animation-speed", "BROWSER_DRIVER_ANIMATION_SPEED"),
    ] {
        if let Some(value) = env(name) {
            command.args([flag, &value]);
        }
    }
    for argument in env("BROWSER_DRIVER_CHROME_ARGS").unwrap_or_default().split_whitespace() {
        command.args(["--chrome-arg", argument]);
    }

    let mut child = command
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .map_err(|error| format!("the browser driver didn't start: {error}"))?;

    let mut line = String::new();
    let mut said = child.stderr.take().expect("stderr is piped");
    let _ = BufReader::new(child.stdout.take().expect("stdout is piped")).read_line(&mut line);

    let Some((address, version)) = line
        .trim()
        .strip_prefix("listening ")
        .and_then(|line| line.split_once(' '))
    else {
        let mut reason = String::new();
        let _ = said.read_to_string(&mut reason);

        return Err(format!(
            "the browser didn't start: {}",
            reason.trim().trim_start_matches("Error: ")
        ));
    };
    if version != format!("driverd/{VERSION}") {
        return Err(format!(
            "BROWSER_DRIVER_BINARY is {version}, but this crate needs driverd/{VERSION}"
        ));
    }

    // Whatever the driver says later is read and dropped, so it never blocks on a full pipe.
    std::thread::spawn(move || std::io::copy(&mut said, &mut std::io::sink()));
    *DRIVER.lock().unwrap_or_else(std::sync::PoisonError::into_inner) = Some(child);

    Ok(address.to_owned())
}

/// The driver to run, downloaded the first time. The cache is the one the PHP package uses, so a
/// machine fetches each version once.
async fn binary() -> Result<PathBuf> {
    if let Some(binary) = env("BROWSER_DRIVER_BINARY") {
        return Ok(binary.into());
    }

    let os = if cfg!(target_os = "macos") {
        "darwin"
    } else {
        std::env::consts::OS
    };
    let arch = if cfg!(target_arch = "aarch64") { "arm64" } else { "x64" };
    let file = format!("driverd-{os}-{arch}{}", std::env::consts::EXE_SUFFIX);
    let Some((_, checksum)) = CHECKSUMS.into_iter().find(|(name, _)| *name == file) else {
        return Err(format!(
            "there's no browser driver for {os}-{arch}: build one from github.com/jackbayliss/browser-driver and set BROWSER_DRIVER_BINARY to it"
        ));
    };

    let path = cache().join(format!("v{VERSION}")).join(&file);
    if path.is_file() {
        return Ok(path);
    }

    let from = env("BROWSER_DRIVER_DOWNLOAD_URL")
        .unwrap_or_else(|| "https://github.com/jackbayliss/browser-driver/releases/download".to_owned());
    let url = format!("{}/v{VERSION}/{file}", from.trim_end_matches('/'));

    download(&url, &path, checksum).await.map_err(|error| {
        format!("couldn't download the browser driver from {url}: {error}. Download it yourself and set BROWSER_DRIVER_BINARY to its path")
    })?;

    Ok(path)
}

pub(crate) fn cache() -> PathBuf {
    if let Some(directory) = env("BROWSER_DRIVER_CACHE") {
        return directory.into();
    }

    let directory = if cfg!(windows) {
        env("LOCALAPPDATA").map(PathBuf::from)
    } else if cfg!(target_os = "macos") {
        env("HOME").map(|home| Path::new(&home).join("Library/Caches"))
    } else {
        env("XDG_CACHE_HOME")
            .map(PathBuf::from)
            .or_else(|| env("HOME").map(|home| Path::new(&home).join(".cache")))
    };

    directory.unwrap_or_else(std::env::temp_dir).join("browser-driver")
}

/// Save `url` to `path` once its checksum matches. It's written under a name of its own first, so
/// test processes that all start at once never run each other's half-written file.
pub(crate) async fn download(
    url: &str,
    path: &Path,
    checksum: &str,
) -> std::result::Result<(), Box<dyn std::error::Error + Send + Sync>> {
    let client = reqwest::Client::builder().timeout(Duration::from_secs(120)).build()?;
    let binary = client.get(url).send().await?.error_for_status()?.bytes().await?;

    let sum: String = Sha256::digest(&binary)
        .iter()
        .map(|byte| format!("{byte:02x}"))
        .collect();
    if sum != checksum {
        return Err("the file isn't the one that was released".into());
    }

    let temporary = path.with_extension(format!("{}.tmp", std::process::id()));
    std::fs::create_dir_all(path.parent().expect("the path has a directory"))?;
    std::fs::write(&temporary, &binary)?;
    #[cfg(unix)]
    std::fs::set_permissions(&temporary, std::os::unix::fs::PermissionsExt::from_mode(0o755))?;

    if let Err(error) = std::fs::rename(&temporary, path) {
        let _ = std::fs::remove_file(&temporary);
        if !path.is_file() {
            return Err(error.into());
        }
    }

    Ok(())
}

/// A connection that drives one page. Dropping it hands the page back to the driver, which wipes
/// it for the next test.
#[derive(Debug)]
pub(crate) struct Connection {
    reader: tokio::io::BufReader<OwnedReadHalf>,
    writer: OwnedWriteHalf,
    page: Option<Value>,
    pub(crate) timeout: Duration,
    broken: Option<String>,
}

impl Connection {
    /// Connect to the driver and take a page, with no cookies or storage in it.
    pub(crate) async fn open(timeout: Duration) -> Result<Self> {
        let stream = TcpStream::connect(address().await?)
            .await
            .map_err(|error| format!("the browser driver went away: {error}"))?;
        let _ = stream.set_nodelay(true);
        let (reader, writer) = stream.into_split();

        let mut connection = Self {
            reader: tokio::io::BufReader::new(reader),
            writer,
            page: None,
            timeout,
            broken: None,
        };
        connection.page = Some(connection.send("newPage", Value::Null).await?);

        Ok(connection)
    }

    /// Run a command, and return its value.
    pub(crate) async fn send(&mut self, command: &str, payload: Value) -> Result<Value> {
        // Every wait has a limit of its own, so only a browser that hung takes this long.
        self.send_within(self.timeout + Duration::from_secs(60), command, payload)
            .await
    }

    pub(crate) async fn send_within(&mut self, limit: Duration, command: &str, payload: Value) -> Result<Value> {
        if let Some(broken) = &self.broken {
            return Err(broken.clone());
        }
        let mut request = match payload {
            Value::Object(payload) => payload,
            _ => Map::new(),
        };
        request.insert("id".to_owned(), json!(1));
        request.insert("cmd".to_owned(), json!(command));
        request.insert("timeout".to_owned(), json!(self.timeout.as_millis() as u64));
        if let Some(page) = &self.page {
            request.insert("page".to_owned(), page.clone());
        }
        let mut line = Value::Object(request).to_string();
        line.push('\n');

        let mut reply = String::new();
        let exchange = async {
            self.writer.write_all(line.as_bytes()).await?;
            self.reader.read_line(&mut reply).await
        };
        let problem = match tokio::time::timeout(limit, exchange).await {
            Ok(Ok(1..)) => None,
            Ok(Ok(0)) => Some("the browser went away".to_owned()),
            Ok(Err(error)) => Some(format!("the browser went away: {error}")),
            Err(_) => Some("the browser stopped answering".to_owned()),
        };
        if let Some(problem) = problem {
            // The reply may still come, and mustn't be taken for the next command's.
            self.broken = Some(problem.clone());

            return Err(problem);
        }

        let mut response: Value = serde_json::from_str(&reply).map_err(|error| error.to_string())?;
        if response["ok"] == true {
            Ok(response["value"].take())
        } else {
            Err(response["error"]
                .as_str()
                .unwrap_or("the browser driver failed")
                .to_owned())
        }
    }
}
