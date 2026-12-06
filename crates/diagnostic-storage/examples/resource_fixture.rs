//! Explicit synthetic fixture generator for tools/resource_probe.py.
//! Never run against an existing directory or a real diagnostic database.
use diagnostic_model::{
    MonitorConfig, Outcome, ProbeObservation, Provenance, SendState, SessionHeader,
};
use diagnostic_storage::{FileFormat, Store};
use std::{error::Error, path::PathBuf};
#[path = "../../../tools/recording_shape.rs"]
mod recording_shape;

fn main() -> Result<(), Box<dyn Error>> {
    let args: Vec<_> = std::env::args_os().skip(1).collect();
    if !(args.len() == 2 || (args.len() == 3 && args[2] == "dense")) {
        return Err(
            "expected a NEW absolute fixture directory, row count and optional dense mode".into(),
        );
    }
    let dense = args.len() == 3;
    let root = PathBuf::from(&args[0]);
    let rows: u64 = args[1].to_str().ok_or("non-UTF8 row count")?.parse()?;
    if !root.is_absolute()
        || root.components().any(|c| {
            c.as_os_str()
                .to_string_lossy()
                .to_lowercase()
                .contains("onedrive")
        })
        || !(4..=131_072).contains(&rows)
        || !rows.is_multiple_of(4)
        || (dense && rows != recording_shape::ROWS as u64)
    {
        return Err("fixture requires an external absolute directory and 4..131072 rows in multiples of four".into());
    }
    // Exclusive directory creation protects all existing artifacts. The runner
    // owns the parent; no cleanup recursively traverses user-selected paths.
    std::fs::create_dir(&root)?;
    if dense {
        let file = std::fs::OpenOptions::new()
            .write(true)
            .create_new(true)
            .open(root.join("recording.json"))?;
        let mut out = std::io::BufWriter::new(file);
        recording_shape::write_dense(&mut out)?;
        use std::io::Write;
        out.flush()?;
        out.get_ref().sync_all()?;
        println!(
            "{}",
            serde_json::json!({"fixture_version":1,"provenance":"synthetic",
            "shape":recording_shape::NAME,"rows":recording_shape::ROWS,
            "groups":recording_shape::GROUPS,"events":recording_shape::EVENTS})
        );
        return Ok(());
    }
    let data = root.join("NetworkDiagnostic/data");
    std::fs::create_dir_all(&data)?;
    let database = data.join("sessions.sqlite");
    let header = SessionHeader {
        schema_version: 1,
        session_id: "synthetic-resource-v1".into(),
        provenance: Provenance::Synthetic,
        collector_version: "resource-fixture-v1".into(),
        platform: "synthetic".into(),
        config: MonitorConfig {
            targets: (1..=4)
                .map(|n| format!("192.0.2.{n}").parse().unwrap())
                .collect(),
            interval_ms: 1_000,
            timeout_ms: 1_000,
            duration_seconds: rows / 4,
        },
    };
    let mut store = Store::open(&database)?;
    store.create_session(&header, 1)?;
    let mut batch = Vec::with_capacity(256);
    for index in 0..rows {
        let sequence = index / 4;
        let due = sequence * 1_000_000_000;
        batch.push(ProbeObservation {
            target_id: format!("t{}", index % 4),
            sequence,
            segment_id: 0,
            route_epoch: 0,
            scheduled_due_ns: due,
            dispatched_ns: Some(due),
            completed_ns: due + 1_000_000,
            outcome: Outcome::Reply,
            api_rtt_ms: Some(1.0 + (sequence % 20) as f64),
            send_state: SendState::ApiSubmitted,
            scheduling_impaired: false,
            native_error: None,
            reason: None,
        });
        if batch.len() == 256 {
            store.write_batch(&header.session_id, &batch)?;
            batch.clear();
        }
    }
    if !batch.is_empty() {
        store.write_batch(&header.session_id, &batch)?;
    }
    let horizon = header.config.duration_seconds * 1_000_000_000;
    store.event(
        &header.session_id,
        horizon,
        "session_end",
        &serde_json::json!({
            "stop_reason":"duration", "stop_horizon_ns":horizon, "actual_end_ns":horizon,
            "expected_slots_per_target":rows/4, "missing_due_slots":0, "coverage_complete":true
        }),
    )?;
    store.finish(&header.session_id, "completed")?;
    store.export_file(
        &header.session_id,
        &root.join("recording.json"),
        FileFormat::Json,
        false,
    )?;
    drop(store); // Closed/checkpointed standalone database before copying.
    println!(
        "{}",
        serde_json::json!({"fixture_version":1,"provenance":"synthetic","rows":rows})
    );
    Ok(())
}
