use clap::{Parser, Subcommand, ValueEnum};
use diagnostic_model::{MonitorConfig, StoragePolicy, recording::RecordingError};
use diagnostic_storage::{BackupPrunePolicy, StorageError, Store};
use std::{
    io::{self, BufWriter, Write},
    net::IpAddr,
    path::PathBuf,
};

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
    /// Inspect/configure local retention, or perform bounded idle maintenance.
    Storage {
        #[command(subcommand)]
        command: StorageCommand,
    },
    /// Show method/route-specific reply statistics and inconclusive limitations.
    Summary { session: String },
    /// Validate a bounded JSON export and recompute summaries offline. Sends no probes.
    Replay {
        #[arg(long)]
        input: PathBuf,
        /// Write one line of JSON for pipelines and file output.
        #[arg(long)]
        compact: bool,
    },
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
        /// Validate the JSON with the bounded replay loader before publishing it.
        #[arg(long)]
        verify_replay: bool,
    },
}
#[derive(Clone, Copy, ValueEnum)]
enum ExportFormat {
    Json,
    Csv,
}

#[derive(Subcommand)]
enum StorageCommand {
    Status,
    /// Check SQLite/schema readability without migration, recovery or repair.
    Check,
    /// Check one stored session's recorded observations and coverage using the replay loader.
    CheckSession {
        session: String,
    },
    /// View one stored session's clock anchors. Output includes precise UTC times.
    ClockAnchors {
        session: String,
    },
    /// Inspect or explicitly prune closed safety backups while idle.
    Backups {
        #[command(subcommand)]
        command: BackupCommand,
    },
    /// Save a policy for future monitoring; this command does not delete sessions.
    Configure {
        #[arg(long)]
        retention_days: Option<u32>,
        #[arg(long)]
        max_storage_mib: Option<u32>,
    },
    /// Expire old terminal sessions in bounded resumable batches while idle.
    Maintain {
        #[arg(long,default_value_t=16,value_parser=clap::value_parser!(u16).range(1..=128))]
        steps: u16,
        /// Explicit legacy DB rebuild with safety backup and ten-second VM budget.
        #[arg(long)]
        compact: bool,
    },
}

#[derive(Subcommand)]
enum BackupCommand {
    List,
    /// Preview eligible old copies; --apply performs the displayed policy now.
    Prune {
        #[arg(long,default_value_t=2,value_parser=clap::value_parser!(u16).range(1..=16))]
        keep_latest: u16,
        #[arg(long,default_value_t=30,value_parser=clap::value_parser!(u16).range(1..=3650))]
        older_than_days: u16,
        #[arg(long,default_value_t=16,value_parser=clap::value_parser!(u16).range(1..=16))]
        max_delete: u16,
        /// Include validated old snapshots without the newer application marker.
        #[arg(long)]
        include_legacy: bool,
        #[arg(long)]
        apply: bool,
    },
}

fn space_probe() -> std::sync::Arc<dyn diagnostic_model::SpaceProbe> {
    #[cfg(windows)]
    {
        std::sync::Arc::new(collector_windows::WindowsSpaceProbe)
    }
    #[cfg(not(windows))]
    {
        struct Unsupported;
        impl diagnostic_model::SpaceProbe for Unsupported {
            fn sample(&self, _: &std::path::Path) -> diagnostic_model::SpaceReading {
                diagnostic_model::SpaceReading::Unavailable {
                    reason: diagnostic_model::SpaceFailure::Unsupported,
                    native_error: None,
                }
            }
        }
        std::sync::Arc::new(Unsupported)
    }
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
    Ok(Store::open_readonly(
        &runtime_directory()?.join("data/sessions.sqlite"),
    )?)
}

fn lock_runtime() -> AppResult<std::fs::File> {
    let root = runtime_directory()?;
    std::fs::create_dir_all(&root)?;
    let file = std::fs::OpenOptions::new()
        .read(true)
        .write(true)
        .create(true)
        .truncate(false)
        .open(root.join("monitor.lock"))?;
    file.try_lock()
        .map_err(|error| format!("monitoring or storage maintenance is already active: {error}"))?;
    Ok(file)
}

fn storage_open_error(path: &std::path::Path) -> diagnostic_storage::StorageError {
    let mut report = diagnostic_storage::check_database(path);
    if report.status == diagnostic_storage::CheckStatus::Passed {
        report.status = diagnostic_storage::CheckStatus::Inconclusive;
        report.reason = diagnostic_storage::CheckReason::ChangedDuringCheck;
    }
    diagnostic_storage::StorageError::Validation(report)
}

fn check_stored_session(path: &std::path::Path, session: &str) -> AppResult<()> {
    let result = Store::open_readonly(path)
        .map_err(|_| storage_open_error(path))
        .and_then(|store| store.inspect_session(session));
    match result {
        Ok(inspection) => {
            let mut report = serde_json::to_value(inspection)?;
            report["status"] = "passed".into();
            println!("{}", serde_json::to_string_pretty(&report)?);
            Ok(())
        }
        Err(error) => {
            use serde_json::json;
            let (status, reason, detail) = match &error {
                StorageError::SessionNotFound => ("missing", "session_not_found", None),
                StorageError::SessionPurging => ("unavailable", "retention_cleanup", None),
                StorageError::Validation(_) => ("unavailable", "database_open_failed", None),
                StorageError::ReplayValidation(RecordingError::TooLarge) => {
                    ("inconclusive", "replay_byte_limit", None)
                }
                StorageError::ReplayValidation(RecordingError::Invalid(reason)) => {
                    ("invalid", "replay_rejected", Some(*reason))
                }
                StorageError::ReplayValidation(RecordingError::Json { .. }) => {
                    ("invalid", "replay_rejected", None)
                }
                StorageError::Invalid(_) => ("invalid", "invalid_stored_data", None),
                _ => ("unavailable", "inspection_failed", None),
            };
            let mut report = json!({"format_version": 1, "status": status, "reason": reason});
            if let Some(detail) = detail {
                report["detail"] = detail.into();
            }
            if let StorageError::Validation(database) = error {
                report["database_check"] = serde_json::to_value(database)?;
            }
            println!("{}", serde_json::to_string_pretty(&report)?);
            Err("stored session validation did not pass; see structured check result".into())
        }
    }
}

fn storage_command(command: StorageCommand) -> AppResult<()> {
    let path = runtime_directory()?.join("data/sessions.sqlite");
    if matches!(command, StorageCommand::Check) {
        let report = diagnostic_storage::check_database(&path);
        println!("{}", serde_json::to_string_pretty(&report)?);
        if report.status != diagnostic_storage::CheckStatus::Passed {
            return Err(
                "storage readability was not established; see structured check result".into(),
            );
        }
        return Ok(());
    }
    if let StorageCommand::CheckSession { ref session } = command {
        return check_stored_session(&path, session);
    }
    if let StorageCommand::ClockAnchors { ref session } = command {
        let store = Store::open_readonly(&path).map_err(|_| storage_open_error(&path))?;
        let anchors = store.clock_anchors(session)?;
        println!(
            "{}",
            serde_json::to_string_pretty(&serde_json::json!({
                "format_version": 1,
                "clock_anchors": anchors
            }))?
        );
        return Ok(());
    }
    if let StorageCommand::Backups { command } = command {
        if matches!(command, BackupCommand::List) {
            println!(
                "{}",
                serde_json::to_string_pretty(&diagnostic_storage::backup_inventory_at(&path)?)?
            );
            return Ok(());
        }
        if !path.is_file() {
            return Err(storage_open_error(&path).into());
        }
        let _lock = match command {
            BackupCommand::Prune { .. } => Some(lock_runtime()?),
            BackupCommand::List => None,
        };
        let store = Store::open_readonly(&path).map_err(|_| storage_open_error(&path))?;
        let value = match command {
            BackupCommand::List => unreachable!(),
            BackupCommand::Prune {
                keep_latest,
                older_than_days,
                max_delete,
                include_legacy,
                apply,
            } => serde_json::to_value(store.prune_backups(
                BackupPrunePolicy {
                    keep_latest,
                    older_than_days,
                    max_delete,
                    include_legacy,
                },
                current_utc_ns()?,
                apply,
            )?)?,
        };
        println!("{}", serde_json::to_string_pretty(&value)?);
        return Ok(());
    }
    if matches!(command, StorageCommand::Status) {
        let value = if path.exists() {
            serde_json::to_value(
                Store::open_readonly(&path)?
                    .with_space_probe(space_probe())
                    .storage_status(current_utc_ns()?)?,
            )?
        } else {
            serde_json::json!({"database_exists":false,"policy":StoragePolicy::default()})
        };
        println!("{}", serde_json::to_string_pretty(&value)?);
        return Ok(());
    }
    if let StorageCommand::Configure {
        retention_days: None,
        max_storage_mib: None,
    } = command
    {
        return Err("supply --retention-days and/or --max-storage-mib".into());
    }
    let migration_budget = if let StorageCommand::Configure {
        retention_days,
        max_storage_mib,
    } = &command
    {
        let proposed = StoragePolicy {
            retention_days: retention_days.unwrap_or(7),
            max_storage_mib: max_storage_mib.unwrap_or(512),
        };
        proposed.validate()?;
        proposed.max_storage_mib
    } else {
        512
    };
    let _lock = lock_runtime()?;
    let mut store = Store::open_guarded(&path, migration_budget, space_probe())?;
    let recovered = store.recover_interrupted()?;
    if recovered > 0 {
        eprintln!("Marked {recovered} abandoned sessions interrupted.");
    }
    match command {
        StorageCommand::Configure {
            retention_days,
            max_storage_mib,
        } => {
            let old = store.policy()?;
            let policy = StoragePolicy {
                retention_days: retention_days.unwrap_or(old.retention_days),
                max_storage_mib: max_storage_mib.unwrap_or(old.max_storage_mib),
            };
            store.configure_policy(policy)?;
            println!(
                "Saved retention policy. Expiration is applied by idle maintenance or the next monitoring startup; reducing the budget does not delete evidence automatically."
            );
        }
        StorageCommand::Maintain { steps, compact } => {
            for _ in 0..steps {
                let report = store.maintenance_step(current_utc_ns()?)?;
                let done = !report.more_expired_data && report.pages_reclaimed == 0;
                println!("{}", serde_json::to_string(&report)?);
                if report.checkpoint_deferred || done {
                    break;
                }
            }
            if compact {
                println!("{}", serde_json::to_string(&store.compact_legacy()?)?);
            }
        }
        StorageCommand::Status
        | StorageCommand::Check
        | StorageCommand::CheckSession { .. }
        | StorageCommand::ClockAnchors { .. }
        | StorageCommand::Backups { .. } => {
            unreachable!()
        }
    }
    println!(
        "{}",
        serde_json::to_string_pretty(&store.storage_status(current_utc_ns()?)?)?
    );
    Ok(())
}

fn current_utc_ns() -> AppResult<u64> {
    Ok(std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)?
        .as_nanos()
        .try_into()?)
}

fn summary(store: &Store, session: &str) -> AppResult<()> {
    let header = store.header(session)?;
    header.config.validate()?;
    println!(
        "Session {session}; provenance={:?}; ICMP API observations only",
        header.provenance
    );
    let duration_ns = header.config.duration_seconds * 1_000_000_000;
    let interval_ns = header.config.interval_ms * 1_000_000;
    let targets = header.config.targets.len();
    match store.recorded_end_coverage(session) {
        Ok(Some(end))
            if end
                .validate_window(duration_ns, interval_ns, targets)
                .is_ok() =>
        {
            let window = if end.stop_horizon_ns == duration_ns {
                "full"
            } else {
                "partial"
            };
            let recorded = std::time::Duration::from_nanos(end.stop_horizon_ns);
            let planned = std::time::Duration::from_nanos(duration_ns);
            let elapsed = std::time::Duration::from_nanos(end.actual_end_ns);
            println!(
                "Stored scheduler window: {window} (recorded={recorded:?}, planned={planned:?}, stop={}). Expected due slots per target={}. Missing due slots (all targets)={}.",
                end.stop_reason, end.expected_slots_per_target, end.missing_due_slots
            );
            println!(
                "Final elapsed time: {elapsed:?}. Scheduler slot counts describe collection. See probe outcomes below for replies, timeouts and unavailable targets."
            );
        }
        Ok(None) => println!("Scheduler coverage: unknown (no final coverage record)."),
        Ok(Some(_)) | Err(StorageError::Invalid(_)) => {
            println!("Scheduler coverage: unknown (invalid final coverage record).");
        }
        Err(error) => return Err(error.into()),
    }
    for target in 0..header.config.targets.len() {
        let id = format!("t{target}");
        let items = store.observations(session, &id)?;
        if !items.is_empty() {
            let submissions = diagnostic_core::statistics::submission_counts(&items);
            println!(
                "{id} recorded echo API outcomes submitted={}, submission_failed={}, not_attempted={}",
                submissions.submitted, submissions.submission_failed, submissions.not_attempted
            );
            if let Some(reasons) = submissions.skipped_reasons {
                println!(
                    "  recorded skipped observations echo_launch_budget={}, worker_capacity={}, unknown_reason={}",
                    reasons.echo_launch_budget, reasons.worker_capacity, reasons.unknown_reason
                );
            }
        }
        let timing = diagnostic_core::statistics::dispatch_timing(&items);
        let p95 = timing
            .dispatch_lateness_p95_ms
            .map_or_else(|| "unavailable".into(), |ms| format!("{ms} ms"));
        println!(
            "{id} scheduler dispatch lateness p95={p95} (timed echo API invocations={})",
            timing.timed_echo_invocations
        );
        if let Some(late) = timing.late_dispatches {
            let threshold_ms = diagnostic_core::scheduler::SCHEDULING_LAG_THRESHOLD_NS / 1_000_000;
            println!(
                "  echo invocations at least {threshold_ms} ms late: {} ({} without a recorded impairment flag)",
                late.invocations, late.without_recorded_impairment_flag
            );
        }
        let runs = diagnostic_core::statistics::timeout_run_views(&items);
        let describe_runs = |counts: diagnostic_core::statistics::TimeoutRunBoundaries| {
            format!(
                "{} (adjacent reply before {}, after {})",
                counts.runs, counts.preceded_by_adjacent_reply, counts.followed_by_adjacent_reply
            )
        };
        if let Some(raw) = runs.raw {
            let filtered = runs
                .quality_filtered
                .map_or_else(|| "unavailable".into(), describe_runs);
            println!(
                "{id} recorded timeout runs raw={}, quality-filtered={filtered}",
                describe_runs(raw)
            );
        }
        let mut groups = std::collections::BTreeMap::<(u64, u64), Vec<_>>::new();
        for item in items {
            groups
                .entry((item.segment_id, item.route_epoch))
                .or_default()
                .push(item);
        }
        for ((segment, epoch), items) in groups {
            let (raw, filtered) = diagnostic_core::statistics::summarize_quality_views(&items);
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
            let streak = |stats: &diagnostic_core::statistics::Summary| {
                let Some(slots) = stats.longest_timeout_streak else {
                    return "unavailable".into();
                };
                if let Some(window) = &stats.longest_timeout_streak_window {
                    let first = std::time::Duration::from_nanos(window.first_scheduled_due_ns);
                    let last = std::time::Duration::from_nanos(window.last_scheduled_due_ns);
                    format!("{slots} (session due times {first:?} to {last:?})")
                } else {
                    slots.to_string()
                }
            };
            println!(
                "  longest timeout streak (slots): raw={}, quality-filtered={}",
                streak(&raw),
                streak(&filtered)
            );
            match diagnostic_core::anomaly::summarize_latency_spikes(&items) {
                Some(spikes) => {
                    println!(
                        "  latency spike crossings: eligible replies={} provisional={} baseline={} clusters={} baseline evaluated replies={}",
                        spikes.evaluated_replies,
                        spikes.provisional_crossings,
                        spikes.baseline_crossings,
                        spikes.crossing_clusters,
                        spikes.baseline_evaluated_replies
                    );
                    if let Some(cluster) = spikes
                        .largest_crossing_cluster
                        .filter(|cluster| cluster.crossing_count > 1)
                    {
                        let first =
                            std::time::Duration::from_nanos(cluster.first_crossing_completed_ns);
                        let last =
                            std::time::Duration::from_nanos(cluster.last_crossing_completed_ns);
                        println!(
                            "  largest crossing cluster: {} crossings, completions {first:?} to {last:?}",
                            cluster.crossing_count
                        );
                    }
                    if let Some(peak) = spikes.peak_crossing {
                        let completed = std::time::Duration::from_nanos(peak.completed_ns);
                        let stage = if peak.provisional {
                            "provisional"
                        } else {
                            "baseline"
                        };
                        println!(
                            "  peak crossing: slot={} RTT={} ms threshold={} ms completed={completed:?} ({stage})",
                            peak.sequence, peak.api_rtt_ms, peak.threshold_ms
                        );
                    }
                }
                None => println!("  latency spike evidence unavailable (no eligible replies)"),
            }
        }
    }
    println!(
        "Root cause: inconclusive. ICMP timeouts alone do not establish application packet loss or where a connection problem occurred."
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
            if !runtime_directory()?.join("data/sessions.sqlite").exists() {
                println!("No local sessions have been recorded.");
                return Ok(());
            }
            for (id, state, utc) in store()?.history()? {
                println!("{id}\t{state}\tUTC epoch ns={utc}");
            }
        }
        Command::Storage { command } => storage_command(command)?,
        Command::Summary { session } => store()?.read_snapshot(|store| summary(store, &session))?,
        Command::Replay { input, compact } => {
            if !std::fs::metadata(&input)?.is_file() {
                return Err("replay input must be a regular JSON file".into());
            }
            let file = std::fs::File::open(input)?;
            if !file.metadata()?.is_file() {
                return Err("replay input must be a regular JSON file".into());
            }
            let recording = diagnostic_model::recording::Recording::from_reader(file)?;
            let report = diagnostic_core::replay::analyze(&recording);
            let mut output = BufWriter::new(io::stdout().lock());
            if compact {
                serde_json::to_writer(&mut output, &report)?;
            } else {
                serde_json::to_writer_pretty(&mut output, &report)?;
            }
            output.write_all(b"\n")?;
            output.flush()?;
        }
        Command::Export {
            session,
            output,
            format,
            include_sensitive,
            verify_replay,
        } => {
            let format = match (format, verify_replay, include_sensitive) {
                (ExportFormat::Csv, true, _) => {
                    return Err("--verify-replay requires JSON format".into());
                }
                (ExportFormat::Csv, false, true) => {
                    return Err(
                        "CSV is always redacted; --include-sensitive applies to JSON".into(),
                    );
                }
                (ExportFormat::Csv, false, false) => diagnostic_storage::FileFormat::Csv,
                (ExportFormat::Json, true, _) => diagnostic_storage::FileFormat::VerifiedJson,
                (ExportFormat::Json, false, _) => diagnostic_storage::FileFormat::Json,
            };
            let store = store()?;
            if !store.exists(&session)? {
                return Err("session was not found".into());
            }
            store.export_file(&session, &output, format, include_sensitive)?;
            println!(
                "Saved {} export to {}.{} Review the file before sharing.",
                if include_sensitive {
                    "sensitive"
                } else {
                    "redacted"
                },
                output.display(),
                if verify_replay {
                    " Replay validation passed."
                } else {
                    ""
                },
            );
        }
    }
    Ok(())
}
