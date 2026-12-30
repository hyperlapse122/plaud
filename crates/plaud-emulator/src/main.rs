use std::{
    collections::HashMap,
    env,
    ffi::OsString,
    fs,
    io::{self, Write},
    path::PathBuf,
    process::ExitCode,
    sync::{
        atomic::{AtomicBool, Ordering},
        Arc,
    },
    time::Duration,
};

use plaud_emulator::Server;
use plaud_firmware::{Options, Recorder};
use serde_json::{json, Value};
use url::Url;

const COMMANDS: &[(&str, &str)] = &[
    (
        "press_record",
        "Start a recording or stop the active recording",
    ),
    ("pause", "Pause the running recording"),
    ("resume", "Resume the paused recording"),
    ("press_highlight", "Mark a moment in the running recording"),
    ("wake_display", "Wake the display"),
    ("set_battery", "Set the battery level"),
    ("set_charging", "Connect or remove the charger"),
    ("set_usb_disk", "Let a computer use the disk"),
    (
        "set_fault",
        "Refuse to record, or pass null to clear the fault",
    ),
    ("drop_link", "Lose the phone as if it went out of range"),
    ("add_recording", "Store a finished recording"),
    ("restart", "Restart the device"),
    ("reset", "Restore the device's initial state"),
    (
        "advance_time",
        "Advance the model clock by the given milliseconds",
    ),
];

const USAGE: &str = "\
Usage:
  plaud serve [options]                 Run an emulated Note Pro model
  plaud send <method> [params] --url <url> --token <token>
                                        Control a running model
  plaud status --url <url> --token <token>
  plaud firmware --file <path> [options]
                                        Run a local Note Pro image in Renode

Options of serve and firmware:
  --port <number>         Port, or 0 for a free one (default 47821)
  --lan                   Accept devices on the local network
  --token <text>          At least 8 characters (default: random)

Options of serve:
  --battery <percent>     Battery level from 0 to 100
  --unbound               Start with a device without an account
  --recordings <list>     Seconds of each recording, for example 12,95,34

Options of firmware:
  --card <path>           Keep the storage in this file, which can grow to 62.5 GB
  --serial <digits>       Serial number, 16 hex digits from 881 (default 8810000000000001)
  --unbound               Start with a recorder without an owner
  --sound <path>          Ogg Opus file for the microphones: mono, 32 kbit/s, 20 ms

Methods of send, with params as JSON. A firmware board accepts press_record,
press_highlight, wake_display, set_battery, set_charging and drop_link:
";

#[derive(Debug)]
struct CliError {
    message: String,
    usage: bool,
}

impl CliError {
    fn usage(message: impl Into<String>) -> Self {
        Self {
            message: message.into(),
            usage: true,
        }
    }

    fn runtime(message: impl ToString) -> Self {
        Self {
            message: message.to_string(),
            usage: false,
        }
    }
}

fn usage() -> String {
    let mut help = USAGE.to_owned();
    for (name, description) in COMMANDS {
        help.push_str(&format!("  {name:24}{description}\n"));
    }
    help
}

struct Args {
    values: HashMap<String, OsString>,
    positions: Vec<OsString>,
}

impl Args {
    fn parse(
        args: impl IntoIterator<Item = OsString>,
        flags: &[&str],
        values: &[&str],
        allow_positions: bool,
    ) -> Result<Self, CliError> {
        let mut parsed = Self {
            values: HashMap::new(),
            positions: Vec::new(),
        };
        let mut args = args.into_iter().peekable();
        let mut parse_options = true;
        while let Some(argument) = args.next() {
            if parse_options && argument == "--" {
                parse_options = false;
                continue;
            }
            let option = argument.to_str().and_then(|text| text.strip_prefix("--"));
            if let Some(option) = option.filter(|_| parse_options) {
                let (name, inline) = option
                    .split_once('=')
                    .map_or((option, None), |(name, value)| (name, Some(value)));
                let value = if flags.contains(&name) && inline.is_none() {
                    OsString::new()
                } else if values.contains(&name) {
                    match inline {
                        Some(value) => value.into(),
                        None if args.peek().is_some_and(|value| {
                            !value.as_encoded_bytes().starts_with(b"-") || value == "-"
                        }) =>
                        {
                            args.next().unwrap()
                        }
                        None => return Err(CliError::usage(format!("--{name} needs a value"))),
                    }
                } else {
                    return Err(CliError::usage(format!("unknown option --{name}")));
                };
                parsed.values.insert(name.to_owned(), value);
            } else if allow_positions
                && (!parse_options
                    || !argument.as_encoded_bytes().starts_with(b"-")
                    || argument == "-")
            {
                parsed.positions.push(argument);
            } else {
                return Err(CliError::usage(format!(
                    "unexpected argument {}",
                    argument.to_string_lossy()
                )));
            }
        }
        Ok(parsed)
    }

    fn text(&self, name: &str) -> Result<Option<&str>, CliError> {
        self.values
            .get(name)
            .map(|value| {
                value
                    .to_str()
                    .ok_or_else(|| CliError::usage(format!("--{name} must be text")))
            })
            .transpose()
    }

    fn has(&self, name: &str) -> bool {
        self.values.contains_key(name)
    }
}

fn integer(value: &str, name: &str, min: u64, max: u64) -> Result<u64, CliError> {
    if value.is_empty() || !value.bytes().all(|byte| byte.is_ascii_digit()) {
        return Err(CliError::usage(format!("{name} must be an integer")));
    }
    value
        .parse()
        .ok()
        .filter(|number| (min..=max).contains(number))
        .ok_or_else(|| CliError::usage(format!("{name} must be an integer from {min} to {max}")))
}

fn port(args: &Args) -> Result<Option<u16>, CliError> {
    args.text("port")?
        .map(|port| Ok(integer(port, "--port", 0, 65535)? as u16))
        .transpose()
}

fn token(args: &Args) -> Result<Option<&str>, CliError> {
    let token = args.text("token")?;
    if token.is_some_and(|token| token.encode_utf16().count() < 8) {
        return Err(CliError::usage("--token needs 8 characters at least"));
    }
    Ok(token)
}

fn serve(args: Args) -> Result<(), CliError> {
    let mut options = json!({"lan": args.has("lan"), "bound": !args.has("unbound")});
    if let Some(port) = port(&args)? {
        options["port"] = json!(port);
    }
    if let Some(token) = token(&args)? {
        options["token"] = json!(token);
    }
    if let Some(battery) = args.text("battery")? {
        options["batteryLevel"] = json!(integer(battery, "--battery", 0, 100)?);
    }
    if let Some(recordings) = args.text("recordings")? {
        options["recordingSeconds"] = json!(recordings
            .split(',')
            .filter(|value| !value.is_empty())
            .map(|value| integer(value, "--recordings", 1, 86400))
            .collect::<Result<Vec<_>, _>>()?);
    }
    run_server(move |_| Server::start(options))
}

/// Prints the address of the server, then keeps it open until a signal or until its board stops.
fn run_server(
    start: impl FnOnce(Arc<AtomicBool>) -> Result<Server, String> + Send + 'static,
) -> Result<(), CliError> {
    let runtime = tokio::runtime::Builder::new_current_thread()
        .enable_all()
        .build()
        .map_err(CliError::runtime)?;
    runtime.block_on(async {
        #[cfg(unix)]
        let mut terminate =
            tokio::signal::unix::signal(tokio::signal::unix::SignalKind::terminate())
                .map_err(CliError::runtime)?;
        let interrupt = tokio::signal::ctrl_c();
        tokio::pin!(interrupt);
        // Poll once to register SIGINT before printing the ready line.
        if let std::task::Poll::Ready(result) = futures_util::poll!(&mut interrupt) {
            return result.map_err(CliError::runtime);
        }
        let signal = async {
            #[cfg(unix)]
            tokio::select! {
                result = &mut interrupt => result.map_err(CliError::runtime),
                _ = terminate.recv() => Ok(()),
            }
            #[cfg(not(unix))]
            interrupt.await.map_err(CliError::runtime)
        };
        tokio::pin!(signal);

        let canceled = Arc::new(AtomicBool::new(false));
        let flag = Arc::clone(&canceled);
        let mut starting = tokio::task::spawn_blocking(move || start(flag));
        let server = tokio::select! {
            server = &mut starting => server,
            result = &mut signal => {
                canceled.store(true, Ordering::Relaxed);
                // The start removes its files and stops Renode before it returns.
                let _ = starting.await;
                return result;
            }
        }
        .map_err(CliError::runtime)?
        .map_err(CliError::runtime)?;
        {
            let mut stdout = io::stdout().lock();
            writeln!(stdout, "{}", server.start_line()).map_err(CliError::runtime)?;
            stdout.flush().map_err(CliError::runtime)?;
        }

        let result = tokio::select! {
            result = &mut signal => result,
            error = stopped(&server) => Err(error),
        };
        server.close();
        result
    })
}

/// A model runs as long as its server, but Renode can stop on its own.
async fn stopped(server: &Server) -> CliError {
    loop {
        tokio::time::sleep(Duration::from_millis(500)).await;
        if server.status()["running"] == false {
            return CliError::runtime("Renode stopped. See docs/firmware.md.");
        }
    }
}

fn request(args: &Args, path: &str, body: Option<Value>) -> Result<(), CliError> {
    let (Some(url), Some(token)) = (args.text("url")?, args.text("token")?) else {
        return Err(CliError::usage("--url and --token are needed"));
    };
    let mut url = Url::parse(url).map_err(|_| CliError::usage("--url is not a URL"))?;
    let scheme = match url.scheme() {
        "http" => "http",
        "https" => "https",
        "ws" => "http",
        "wss" => "https",
        _ => return Err(CliError::usage("--url is not a URL")),
    };
    if scheme != url.scheme() {
        url.set_scheme(scheme)
            .map_err(|_| CliError::usage("--url is not a URL"))?;
    }
    let url = url
        .join(path)
        .map_err(|_| CliError::usage("--url is not a URL"))?;

    let agent: ureq::Agent = ureq::Agent::config_builder()
        .proxy(None)
        .http_status_as_error(false)
        .timeout_global(Some(Duration::from_secs(30)))
        .build()
        .into();
    let (method, body) = match body {
        Some(body) => ("POST", body.to_string()),
        None => ("GET", String::new()),
    };
    let request = ureq::http::Request::builder()
        .method(method)
        .uri(url.as_str())
        .header("authorization", format!("Bearer {token}"))
        .header("content-type", "application/json")
        .body(body.as_bytes())
        .map_err(CliError::runtime)?;
    let mut response = agent.run(request).map_err(CliError::runtime)?;
    let status = response.status();
    let text = response
        .body_mut()
        .read_to_string()
        .map_err(CliError::runtime)?;
    if !status.is_success() {
        return Err(CliError::runtime(format!(
            "the emulator answered {}: {}",
            status.as_u16(),
            text.trim()
        )));
    }
    io::stdout()
        .write_all(text.as_bytes())
        .map_err(CliError::runtime)
}

fn send(args: Args) -> Result<(), CliError> {
    let method = args.positions.first().and_then(|value| value.to_str());
    let Some(method) = method.filter(|method| {
        args.positions.len() <= 2 && COMMANDS.iter().any(|(name, _)| name == method)
    }) else {
        return Err(CliError::usage(
            "send needs one known method and at most one JSON object",
        ));
    };
    let params = match args.positions.get(1) {
        Some(params) => serde_json::from_slice(params.as_encoded_bytes())
            .map_err(|_| CliError::usage("the params are not JSON"))?,
        None => json!({}),
    };
    request(
        &args,
        "/api/command",
        Some(json!({"method": method, "params": params})),
    )
}

fn firmware(args: impl Iterator<Item = OsString>) -> Result<(), CliError> {
    start_firmware(args).map_err(|mut error| {
        if error.usage {
            error.message.push_str(". See docs/firmware.md.");
        }
        error
    })
}

fn start_firmware(args: impl Iterator<Item = OsString>) -> Result<(), CliError> {
    let args = Args::parse(
        args,
        &["lan", "unbound"],
        &["file", "card", "serial", "sound", "port", "token"],
        false,
    )?;
    let path = |name: &str| args.values.get(name).map(PathBuf::from);
    let file = path("file").ok_or_else(|| CliError::usage("firmware needs --file <path>"))?;
    let mut options = Options {
        card: path("card"),
        bound: !args.has("unbound"),
        ..Options::default()
    };
    if let Some(serial) = args.text("serial")? {
        options.serial = serial.into();
    }
    let sound = path("sound")
        .map(|path| {
            fs::read(&path)
                .map_err(|error| CliError::runtime(format!("Cannot read {path:?}. {error}.")))
        })
        .transpose()?;
    let (port, lan) = (port(&args)?, args.has("lan"));
    let token = token(&args)?.map(str::to_owned);
    run_server(move |canceled| {
        options.canceled = canceled;
        let mut recorder = Recorder::boot(&file, options)?;
        if let Some(sound) = sound {
            recorder.play(&sound)?;
        }
        Server::firmware(recorder, port, lan, token)
    })
}

fn run(mut args: impl Iterator<Item = OsString>) -> Result<(), CliError> {
    let action = args
        .next()
        .ok_or_else(|| CliError::usage("an action is needed"))?;
    let remote = &["url", "token"];
    match action.to_str() {
        Some("--help" | "-h" | "help") => {
            print!("{}", usage());
            Ok(())
        }
        Some("serve") => serve(Args::parse(
            args,
            &["lan", "unbound"],
            &["port", "token", "battery", "recordings"],
            false,
        )?),
        Some("send") => send(Args::parse(args, &[], remote, true)?),
        Some("status") => request(&Args::parse(args, &[], remote, false)?, "/api/status", None),
        Some("firmware") => firmware(args),
        _ => Err(CliError::usage("unknown action")),
    }
}

fn main() -> ExitCode {
    match run(env::args_os().skip(1)) {
        Ok(()) => ExitCode::SUCCESS,
        Err(error) => {
            eprintln!("plaud: {}", error.message);
            if error.usage {
                eprintln!("\n{}", usage());
                ExitCode::from(2)
            } else {
                ExitCode::FAILURE
            }
        }
    }
}
