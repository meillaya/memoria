//! `memoria` command line: thin client for the running app, plus local
//! manifest/model inspection that works without an instance.
#![forbid(unsafe_code)]

use std::time::Duration;

use clap::{Parser, Subcommand};
use memoria_core::config::InsertionMethod;
use memoria_core::ipc::{Request, Response, StartOverrides};
use memoria_core::models::ModelManifest;
use memoria_platform::Paths;

#[derive(Parser)]
#[command(name = "memoria", version, about = "Local voice dictation")]
struct Cli {
    /// Print machine-readable JSON.
    #[arg(long, global = true)]
    json: bool,
    #[command(subcommand)]
    command: Option<Command>,
}

#[derive(Subcommand)]
enum Command {
    /// Start or stop dictation.
    Toggle,
    /// Start dictation.
    Start {
        #[arg(long)]
        model: Option<String>,
        #[arg(long)]
        language: Option<String>,
        #[arg(long, value_enum)]
        method: Option<MethodArg>,
    },
    /// Stop dictation and insert the transcript.
    Stop,
    /// Discard the current recording.
    Cancel,
    /// Show the current state.
    Status,
    /// List or search history.
    History {
        #[arg(long)]
        query: Option<String>,
        #[arg(long, default_value_t = 20)]
        limit: u32,
        #[arg(long, default_value_t = 0)]
        offset: u32,
    },
    /// Copy the last transcript back to the clipboard.
    CopyLast,
    /// Open the settings window (or a page: general, audio, models, insertion, dictionary, snippets, commands, history, about).
    Settings { page: Option<String> },
    /// Report environment, permissions, paths and model state.
    Doctor,
    /// Quit the running app.
    Quit,
    /// Transcribe a WAV file locally (ASR only; no injection, no history).
    Transcribe {
        path: std::path::PathBuf,
        /// Model id from the manifest or a path to a model file/directory.
        #[arg(long)]
        model: Option<String>,
        /// Language code, or "auto".
        #[arg(long)]
        language: Option<String>,
    },
    /// Model management.
    Models {
        #[command(subcommand)]
        command: ModelsCommand,
    },
}

#[derive(Subcommand)]
enum ModelsCommand {
    /// List models from the embedded manifest and whether they are installed.
    List,
    /// Download and verify a model into the user model directory.
    Download { id: String },
}

#[derive(Clone, Copy, clap::ValueEnum)]
enum MethodArg {
    Auto,
    Type,
    Paste,
}

impl From<MethodArg> for InsertionMethod {
    fn from(m: MethodArg) -> Self {
        match m {
            MethodArg::Auto => InsertionMethod::Auto,
            MethodArg::Type => InsertionMethod::Type,
            MethodArg::Paste => InsertionMethod::Paste,
        }
    }
}

/// Run the CLI with a full argv (program name first). Returns the exit code.
pub fn run_cli<I>(args: I) -> i32
where
    I: IntoIterator<Item = String>,
{
    let cli = match Cli::try_parse_from(args) {
        Ok(c) => c,
        Err(e) => {
            let code = if e.use_stderr() { 2 } else { 0 };
            let _ = e.print();
            return code;
        }
    };
    match run(cli) {
        Ok(code) => code,
        Err((code, msg)) => {
            eprintln!("memoria: {msg}");
            code
        }
    }
}

fn run(cli: Cli) -> Result<i32, (i32, String)> {
    let paths = Paths::discover();
    let Some(command) = cli.command else {
        // No subcommand: tell the user how to use it (the GUI app handles the
        // no-argument launch in the app binary; this CLI binary is a client).
        return Err((1, "no command given; try `memoria --help`".into()));
    };

    if let Command::Transcribe {
        path,
        model,
        language,
    } = &command
    {
        return transcribe_file(
            &paths,
            path,
            model.as_deref(),
            language.as_deref(),
            cli.json,
        );
    }
    if let Command::Models { command } = &command {
        return match command {
            ModelsCommand::List => models_list(&paths, cli.json),
            ModelsCommand::Download { id } => models_download(&paths, id, cli.json),
        };
    }

    let req = match command {
        Command::Toggle => Request::Toggle,
        Command::Start {
            model,
            language,
            method,
        } => Request::Start {
            overrides: StartOverrides {
                model,
                language,
                method: method.map(Into::into),
            },
        },
        Command::Stop => Request::Stop,
        Command::Cancel => Request::Cancel,
        Command::Status => Request::Status,
        Command::History {
            query,
            limit,
            offset,
        } => Request::History {
            query,
            limit: Some(limit),
            offset: Some(offset),
        },
        Command::CopyLast => Request::CopyLast,
        Command::Settings { page } => Request::Settings { page },
        Command::Doctor => Request::Doctor,
        Command::Quit => Request::Shutdown,
        Command::Models { .. } | Command::Transcribe { .. } => unreachable!("handled above"),
    };

    let socket = paths.socket_path();
    let timeout = match req {
        Request::Status | Request::Doctor | Request::History { .. } => Duration::from_secs(10),
        _ => Duration::from_secs(330),
    };
    match send_request(&req, &socket, timeout) {
        Ok(resp) => {
            print_response(&resp, cli.json);
            Ok(if resp.ok { 0 } else { 1 })
        }
        Err(e) => Err((
            2,
            format!(
                "{e}. Is Memoria running? Start it with `memoria --background` or the desktop entry."
            ),
        )),
    }
}

fn auto_startable(req: &Request) -> bool {
    matches!(
        req,
        Request::Toggle | Request::Start { .. } | Request::Settings { .. }
    )
}

fn app_binary() -> Option<std::path::PathBuf> {
    if let Some(p) = std::env::var_os("MEMORIA_APP_BIN") {
        return Some(std::path::PathBuf::from(p));
    }
    let exe = std::env::current_exe().ok()?;
    if exe.file_name().and_then(|n| n.to_str()) == Some("memoria") {
        Some(exe)
    } else {
        None
    }
}

fn spawn_background() -> Result<(), String> {
    use std::process::{Command, Stdio};
    let bin = app_binary().ok_or_else(|| {
        "app binary not found; set MEMORIA_APP_BIN or install memoria".to_string()
    })?;
    Command::new(bin)
        .arg("--background")
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .spawn()
        .map(|_| ())
        .map_err(|e| format!("cannot start app: {e}"))
}

fn wait_for_socket(socket: &std::path::Path, timeout_ms: u64) {
    let start = std::time::Instant::now();
    while start.elapsed() < Duration::from_millis(timeout_ms) {
        if std::os::unix::net::UnixStream::connect(socket).is_ok() {
            return;
        }
        std::thread::sleep(Duration::from_millis(40));
    }
}

fn send_request(
    req: &Request,
    socket: &std::path::Path,
    timeout: Duration,
) -> Result<Response, String> {
    match memoria_platform::ipc::request(socket, req, timeout) {
        Ok(r) => Ok(r),
        Err(first) => {
            if auto_startable(req) {
                spawn_background()?;
                wait_for_socket(socket, 3500);
                memoria_platform::ipc::request(socket, req, timeout).map_err(|e| e.to_string())
            } else {
                Err(first.to_string())
            }
        }
    }
}

fn print_response(resp: &Response, json: bool) -> bool {
    if json {
        println!(
            "{}",
            serde_json::to_string_pretty(resp).unwrap_or_else(|_| "{}".into())
        );
        return resp.ok;
    }
    if !resp.ok {
        if let Some(err) = &resp.error {
            eprintln!("memoria: {err}");
        }
        return false;
    }
    match &resp.data {
        serde_json::Value::Null => {}
        serde_json::Value::String(s) => println!("{s}"),
        other => println!(
            "{}",
            serde_json::to_string_pretty(other).unwrap_or_default()
        ),
    }
    true
}

fn models_list(paths: &Paths, json: bool) -> Result<i32, (i32, String)> {
    let manifest = ModelManifest::embedded();
    let dirs = model_dirs(paths);
    let mut rows = Vec::new();
    for m in &manifest.models {
        let installed = memoria_core::models::find_model_file(&dirs, m).is_some();
        rows.push(serde_json::json!({
            "id": m.id, "name": m.name, "engine": m.engine, "languages": m.languages,
            "quant": m.quant, "size_bytes": m.size_bytes, "license": m.license,
            "recommended": m.recommended, "installed": installed,
        }));
    }
    if json {
        println!(
            "{}",
            serde_json::to_string_pretty(&serde_json::json!({"models": rows})).unwrap()
        );
    } else {
        for r in &rows {
            let mark = if r["installed"] == true { "*" } else { " " };
            println!(
                "{mark} {:<32} {:<16} {:<8} {:>10}  {}",
                r["id"].as_str().unwrap_or(""),
                r["quant"].as_str().unwrap_or(""),
                if r["languages"][0] == "multilingual" {
                    "multi"
                } else {
                    "en"
                },
                human_size(r["size_bytes"].as_u64().unwrap_or(0)),
                r["license"].as_str().unwrap_or(""),
            );
        }
        println!("\n* = installed");
    }
    Ok(0)
}

fn transcribe_file(
    paths: &Paths,
    wav: &std::path::Path,
    model: Option<&str>,
    language: Option<&str>,
    json: bool,
) -> Result<i32, (i32, String)> {
    use memoria_core::config::Config;
    let loaded = Config::load(paths.system_config().as_deref(), &paths.config_file())
        .map_err(|e| (1, e.to_string()))?;
    let mut cfg = loaded.config;
    if let Some(m) = model {
        cfg.asr.model = m.to_string();
    }
    if let Some(l) = language {
        cfg.general.language = l.to_string();
    }
    let mut dirs: Vec<std::path::PathBuf> = Vec::new();
    if let Some(extra) = std::env::var_os("MEMORIA_MODEL_DIR") {
        dirs.extend(std::env::split_paths(&extra));
    }
    dirs.extend(cfg.models.dirs.iter().cloned());
    dirs.push(paths.models_dir());

    let (samples, rate) = memoria_audio::read_wav(wav).map_err(|e| (1, e.to_string()))?;
    let samples = if rate == 16_000 {
        samples
    } else {
        memoria_audio::resample_sinc(&samples, rate, 16_000)
    };
    let duration_ms = (samples.len() as u64 * 1000 / 16_000) as u32;
    let mut transcriber = memoria_asr::create(&cfg, &dirs).map_err(|e| (1, e.to_string()))?;
    let prompt = if cfg.cleanup.dictionary.is_empty() {
        None
    } else {
        Some(
            cfg.cleanup
                .dictionary
                .iter()
                .map(|r| r.to.clone())
                .collect::<Vec<_>>()
                .join(", "),
        )
    };
    let result = transcriber
        .transcribe(&samples, &cfg.general.language, prompt.as_deref())
        .map_err(|e| (1, e.to_string()))?;
    if json {
        println!(
            "{}",
            serde_json::to_string_pretty(&serde_json::json!({
                "ok": true,
                "text": result.text,
                "engine": transcriber.engine(),
                "model": transcriber.model(),
                "asr_ms": result.asr_ms,
                "duration_ms": duration_ms,
            }))
            .unwrap_or_default()
        );
    } else {
        println!("{}", result.text);
    }
    Ok(0)
}

fn models_download(paths: &Paths, id: &str, json: bool) -> Result<i32, (i32, String)> {
    let manifest = ModelManifest::embedded();
    let spec = manifest.get(id).ok_or_else(|| {
        (
            1,
            format!("unknown model {id:?}; try `memoria models list`"),
        )
    })?;
    if !spec.is_downloadable() {
        return Err((
            1,
            format!("model {id} has no pinned download in this build"),
        ));
    }
    let dest = paths.models_dir();
    eprintln!("downloading {} ({})", spec.name, spec.url);
    match memoria_models::install(spec, &dest) {
        Ok(path) => {
            if json {
                println!(
                    "{}",
                    serde_json::to_string_pretty(
                        &serde_json::json!({"ok": true, "id": id, "path": path})
                    )
                    .unwrap()
                );
            } else {
                println!("{} installed at {}", spec.name, path.display());
            }
            Ok(0)
        }
        Err(e) => Err((1, e.to_string())),
    }
}

fn model_dirs(paths: &Paths) -> Vec<std::path::PathBuf> {
    let mut dirs = vec![paths.models_dir()];
    if let Some(extra) = std::env::var_os("MEMORIA_MODEL_DIR") {
        let mut extra_dirs: Vec<std::path::PathBuf> = std::env::split_paths(&extra).collect();
        extra_dirs.extend(dirs);
        dirs = extra_dirs;
    }
    dirs
}

fn human_size(bytes: u64) -> String {
    if bytes == 0 {
        "—".into()
    } else if bytes >= 1_000_000_000 {
        format!("{:.1} GB", bytes as f64 / 1e9)
    } else {
        format!("{:.0} MB", bytes as f64 / 1e6)
    }
}
