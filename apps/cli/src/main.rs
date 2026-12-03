use clap::{Parser, Subcommand, ValueEnum};
use diagnostic_model::MonitorConfig;
use diagnostic_storage::Store;
use std::{net::IpAddr, path::PathBuf};

#[cfg(windows)]
mod monitor;
type AppResult<T> = Result<T, Box<dyn std::error::Error + Send + Sync>>;

#[derive(Parser)]
#[command(
    version,
    about = "Local network measurement CLI; no automatic root-cause claims"
)]
struct Cli {
    #[command(subcommand)]
    command: Command,
}

#[derive(Subcommand)]
enum Command {
    /// Read local interface/gateway candidates; does not send probes. Output is sensitive.
    Discover {
        #[arg(long)]
        for_target: Option<IpAddr>,
    },
    /// Explicit opt-in active ICMP monitoring (max four targets, one Hz default).
    Monitor {
        #[arg(long = "target", required = true)]
        targets: Vec<IpAddr>,
        /// Also probe each supplied target's selected next-hop gateway, where usable.
        #[arg(long)]
        gateway: bool,
        #[arg(long, default_value_t = 60)]
        duration: u64,
        #[arg(long, default_value_t = 1000)]
        interval_ms: u64,
        #[arg(long, default_value_t = 2000)]
        timeout_ms: u32,
    },
    /// List up to 100 local sessions. Never starts monitoring.
    History,
    /// Show method/route-specific reply statistics and inconclusive limitations.
    Summary { session: String },
    /// Save a local export. Default JSON redacts IP/device/interface identities.
    Export {
        session: String,
        #[arg(long)]
        output: PathBuf,
        #[arg(long,value_enum,default_value_t=ExportFormat::Json)]
        format: ExportFormat,
        /// Deliberately include raw endpoint/route identities in JSON only.
        #[arg(long)]
        include_sensitive: bool,
    },
}
#[derive(Clone, Copy, ValueEnum)]
enum ExportFormat {
    Json,
    Csv,
}

fn runtime_directory() -> AppResult<PathBuf> {
    let root = if cfg!(windows) {
        std::env::var_os("LOCALAPPDATA").map(PathBuf::from)
    } else {
        std::env::var_os("XDG_STATE_HOME")
            .map(PathBuf::from)
            .or_else(|| std::env::var_os("HOME").map(|p| PathBuf::from(p).join(".local/state")))
    }
    .ok_or("OS user-local data location is unavailable")?;
    let path = root.join("NetworkDiagnostic");
    for name in ["OneDrive", "OneDriveConsumer", "OneDriveCommercial"] {
        if let Some(sync_root) = std::env::var_os(name) {
            let normalized = path.to_string_lossy().replace('\\', "/").to_lowercase();
            let prefix = PathBuf::from(sync_root)
                .to_string_lossy()
                .replace('\\', "/")
                .to_lowercase();
            if normalized == prefix || normalized.starts_with(&(prefix + "/")) {
                return Err("runtime directory must be outside OneDrive".into());
            }
        }
    }
    Ok(path)
}

fn store() -> AppResult<Store> {
    Ok(Store::open(
        &runtime_directory()?.join("data/sessions.sqlite"),
    )?)
}

fn summary(store: &Store, session: &str) -> AppResult<()> {
    let header = store.header(session)?;
    println!(
        "Session {session}; provenance={:?}; ICMP API observations only",
        header.provenance
    );
    if let Some(end) = store.end_metadata(session)? {
        println!(
            "Scheduler coverage: missing due slots={}; explicit skipped/unavailable outcomes are reported separately.",
            end["missing_due_slots"]
        );
    } else {
        println!(
            "Scheduler coverage: unknown (legacy session has no end-coverage record). Sample counts do not establish full configured duration."
        );
    }
    for target in 0..header.config.targets.len() {
        let id = format!("t{target}");
        let items = store.observations(session, &id)?;
        let mut groups = std::collections::BTreeMap::<(u64, u64), Vec<_>>::new();
        for item in items {
            groups
                .entry((item.segment_id, item.route_epoch))
                .or_default()
                .push(item);
        }
        for ((segment, epoch), items) in groups {
            let raw = diagnostic_core::statistics::summarize(&items, false);
            let filtered = diagnostic_core::statistics::summarize(&items, true);
            println!(
                "{id} segment={segment} route={epoch}: replies={} timeouts={} other={} impaired={} RTT mean={:?} p95={:?} ms; probe_timeout_rate={:?}; RTT variation={:?} ms ({} pairs); quality_filtered_replies={}",
                raw.replies,
                raw.timeouts,
                raw.other,
                raw.impaired,
                raw.mean_ms,
                raw.p95_ms,
                raw.timeout_rate,
                raw.jitter_ms,
                raw.jitter_pairs,
                filtered.replies
            );
            println!(
                "  unreachable={} local_errors={} skipped={} cancelled={} target_unavailable={}",
                raw.unreachable, raw.local_errors, raw.skipped, raw.cancelled, raw.unavailable
            );
        }
    }
    println!(
        "Root cause: inconclusive. ICMP timeouts do not establish game packet loss. System/frame evidence is not collected in this release."
    );
    Ok(())
}

#[tokio::main(flavor = "current_thread")]
async fn main() -> std::process::ExitCode {
    match run(Cli::parse()).await {
        Ok(()) => std::process::ExitCode::SUCCESS,
        Err(error) => {
            eprintln!("error: {error}");
            std::process::ExitCode::FAILURE
        }
    }
}

async fn run(cli: Cli) -> AppResult<()> {
    match cli.command {
        Command::Discover { for_target } => {
            #[cfg(windows)]
            {
                let interfaces = collector_windows::interfaces()?;
                println!("{}", serde_json::to_string_pretty(&interfaces)?);
                if let Some(target) = for_target {
                    println!(
                        "{}",
                        serde_json::to_string_pretty(&collector_windows::best_route(target)?)?
                    );
                }
            }
            #[cfg(not(windows))]
            {
                let _ = for_target;
                return Err(
                    "live discovery is Windows-only; Linux collectors are not implemented".into(),
                );
            }
        }
        Command::Monitor {
            targets,
            gateway,
            duration,
            interval_ms,
            timeout_ms,
        } => {
            let config = MonitorConfig {
                targets,
                interval_ms,
                timeout_ms,
                duration_seconds: duration,
            };
            config.validate()?;
            #[cfg(windows)]
            monitor::monitor(config, gateway).await?;
            #[cfg(not(windows))]
            {
                let _ = (config, gateway);
                return Err("live monitoring is Windows-only".into());
            }
        }
        Command::History => {
            for (id, state, utc) in store()?.history()? {
                println!("{id}\t{state}\tUTC epoch ns={utc}");
            }
        }
        Command::Summary { session } => summary(&store()?, &session)?,
        Command::Export {
            session,
            output,
            format,
            include_sensitive,
        } => {
            if include_sensitive && matches!(format, ExportFormat::Csv) {
                return Err("CSV is always redacted; --include-sensitive applies to JSON".into());
            }
            let store = store()?;
            if !store.exists(&session)? {
                return Err("session was not found".into());
            }
            let format = match format {
                ExportFormat::Json => diagnostic_storage::FileFormat::Json,
                ExportFormat::Csv => diagnostic_storage::FileFormat::Csv,
            };
            store.export_file(&session, &output, format, include_sensitive)?;
            println!(
                "Saved {} export to {}. Review the file before sharing.",
                if include_sensitive {
                    "sensitive"
                } else {
                    "redacted"
                },
                output.display()
            );
        }
    }
    Ok(())
}
