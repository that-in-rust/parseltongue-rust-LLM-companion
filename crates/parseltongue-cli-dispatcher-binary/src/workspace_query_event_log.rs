//! Best-effort, workspace-local query history (REQ-RUST-287).
use chrono::{DateTime, SecondsFormat, Utc};
use serde_json::{Value, json};
use std::{
    cell::RefCell,
    collections::BTreeMap,
    fs::{self, File, OpenOptions},
    io::{self, BufRead, BufReader, Write},
    path::{Path, PathBuf},
    process::ExitCode,
    time::{Duration, SystemTime},
};

// One dispatch per process. Capture only metadata at the existing output boundary,
// including the workspace selected by the verb's own parser.
#[derive(Default)]
struct QueryExecutionLogFields {
    workspace: Option<PathBuf>,
    count: Option<u64>,
    freshness: Option<String>,
    reason: Option<String>,
}

thread_local! {
    static FIELDS: RefCell<QueryExecutionLogFields> = RefCell::default();
}

pub fn record_query_workspace_path(dir: &Path) {
    FIELDS.with_borrow_mut(|fields| fields.workspace = Some(dir.into()));
}

pub fn record_query_response_fields(data: &Value) {
    FIELDS.with_borrow_mut(|fields| {
        fields.count = data["total"]
            .as_u64()
            .or_else(|| data["total_rows"].as_u64())
            .or_else(|| data["source"].as_str().map(|_| 1));
        fields.freshness = data["freshness"].as_str().map(str::to_owned);
        fields.reason = data["empty_reason"]
            .as_str()
            .or_else(|| data["caller_status"].as_str())
            .or_else(|| data["rustc_status"].as_str())
            .or_else(|| data["status"].as_str())
            .map(str::to_owned);
    });
}

fn safe_query_log_args(args: &[String]) -> Value {
    // Never echo credential flags, their values, or credential-bearing literals.
    let sensitive = args.iter().any(|arg| {
        // Search strings may contain quoted JSON fields or spaced assignments.
        let lower = arg.to_ascii_lowercase();
        let compact = lower.replace([' ', '\t', '\r', '\n', '"', '\''], "");
        [
            "password",
            "passwd",
            "secret",
            "api_key",
            "api-key",
            "apikey",
            "token=",
            "token:",
            "--token",
            "authorization",
            "bearer",
            "privatekey",
            "private_key",
            "ghp_",
            "gho_",
            "ghs_",
            "github_pat_",
            "sk-",
            "xoxb-",
            "xoxp-",
            "://",
        ]
        .iter()
        .any(|marker| compact.contains(marker))
    });
    if sensitive {
        json!(["[redacted]"])
    } else {
        json!(args)
    }
}

fn append_local_query_line(dir: &Path, now: DateTime<Utc>, event: Value) -> io::Result<()> {
    let base = dir.join(".parseltongue");
    let logs = base.join("logs");
    if !dir.is_dir() || base.is_symlink() || logs.is_symlink() {
        return Ok(());
    }
    super::ensure_parseltongue_gitignore(dir)?;
    fs::create_dir_all(&logs)?;
    // The requested filename omits minutes. Events sharing a second append
    // to the same file and carry their own full UTC timestamp.
    let path = logs.join(now.format("parseltongue-log%Y%m%d%H%S.log").to_string());
    if path.is_symlink() || (path.exists() && !path.is_file()) {
        return Ok(());
    }
    let mut options = OpenOptions::new();
    options.create(true).append(true);
    #[cfg(unix)]
    {
        use std::os::unix::fs::OpenOptionsExt;
        options.mode(0o600);
    }
    let mut file = options.open(path)?;
    let mut line = serde_json::to_vec(&event)?;
    line.push(b'\n');
    file.write_all(&line)
}

pub fn append_query_log_event(argv: &[String], status: ExitCode, elapsed: Duration) {
    if std::env::var("PARSELTONGUE_LOG").as_deref() == Ok("0") {
        return;
    }
    let fields = FIELDS.take();
    let (Some(workspace), Some((command, args))) = (fields.workspace, argv.split_first()) else {
        return;
    };
    let now = DateTime::<Utc>::from(SystemTime::now());
    let code = (0..=u8::MAX).find(|code| ExitCode::from(*code) == status);
    let outcome = if status != ExitCode::SUCCESS {
        "error"
    } else if fields.count == Some(0) {
        "empty"
    } else if fields
        .freshness
        .as_deref()
        .is_some_and(|label| label != "current")
    {
        "incomplete"
    } else {
        "ok"
    };
    let event = json!({
        "timestamp":now.to_rfc3339_opts(SecondsFormat::Nanos,true),
        "session":std::env::var("PARSELTONGUE_SESSION").unwrap_or_else(|_|"default".into()),
        "command":command, "args":safe_query_log_args(args),
        "elapsed_ms":elapsed.as_millis(), "exit_code":code, "result_count":fields.count,
        "freshness":fields.freshness, "outcome":outcome, "reason":fields.reason,
    });
    let _ = append_local_query_line(&workspace, now, event);
}

fn read_recent_query_events(dir: &Path, session: Option<&str>, limit: usize) -> io::Result<Value> {
    let logs = dir.join(".parseltongue/logs");
    let mut recent = BTreeMap::new();
    let mut total = 0usize;
    let mut skipped = 0usize;
    if logs.try_exists()? {
        for entry in fs::read_dir(logs)? {
            let entry = entry?;
            let name = entry.file_name();
            let Some(stamp) = name
                .to_str()
                .and_then(|s| s.strip_prefix("parseltongue-log")?.strip_suffix(".log"))
            else {
                continue;
            };
            if stamp.len() != 12
                || !stamp.bytes().all(|b| b.is_ascii_digit())
                || !entry.file_type()?.is_file()
            {
                continue;
            }
            for line in BufReader::new(File::open(entry.path())?).split(b'\n') {
                let event = serde_json::from_slice::<Value>(&line?).unwrap_or_default();
                let Some(timestamp) = event["timestamp"].as_str() else {
                    skipped += 1;
                    continue;
                };
                if session.is_some_and(|s| event["session"] != s) {
                    continue;
                }
                total += 1;
                recent.insert((timestamp.to_owned(), total), event);
                if recent.len() > limit {
                    recent.pop_first();
                }
            }
        }
    }
    let events: Vec<_> = recent.into_values().collect();
    Ok(
        json!({"events":events,"returned":events.len(),"total":total,"truncated":total>limit,"skipped_lines":skipped}),
    )
}

fn parse_session_history_arguments(
    args: &[String],
) -> Result<(&Path, Option<&str>, usize), String> {
    let mut dir = None;
    let mut session = None;
    let mut limit = 20;
    let mut i = 0;
    while i < args.len() {
        let arg = args[i].as_str();
        match arg {
            "--session" | "--limit" => {
                let value = super::take_flag_value(args, i, arg)?;
                if arg == "--limit" {
                    limit = super::parse_count_flag(value, arg)?;
                    if limit == 0 {
                        return Err("--limit must be positive".into());
                    }
                } else {
                    session = Some(value);
                }
                i += 1;
            }
            value if !value.starts_with('-') && dir.is_none() => dir = Some(Path::new(value)),
            _ => return Err(format!("unexpected history argument: {arg}")),
        }
        i += 1;
    }
    Ok((dir.unwrap_or(Path::new(".")), session, limit))
}

pub fn show_session_query_history(args: &[String]) -> ExitCode {
    let (dir, session, limit) = match parse_session_history_arguments(args) {
        Ok(parsed) => parsed,
        Err(err) => {
            eprintln!("{err}");
            return ExitCode::from(2);
        }
    };
    match read_recent_query_events(dir, session, limit) {
        Ok(data) => {
            super::write_json_response(data);
            ExitCode::SUCCESS
        }
        Err(err) => {
            eprintln!("failed reading query history: {err}");
            ExitCode::from(4)
        }
    }
}
