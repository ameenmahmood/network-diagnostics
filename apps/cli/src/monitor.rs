use crate::{AppResult, runtime_directory, summary};
use collector_windows::{RouteWatch, best_route, probe_with_gate};
use diagnostic_core::{launch::LaunchGate, route as route_policy};
mod coordinator;
use coordinator::collect;
use diagnostic_core::{anomaly::Detector, clock::ClockTracker};
use diagnostic_model::recording::EndCoverage;
use diagnostic_model::*;
use diagnostic_storage::{FinalCheckpoint, Store};
use std::{
    sync::{
        Arc,
        mpsc::{SyncSender, sync_channel},
    },
    time::{Duration, Instant},
};

trait ProbeBackend: Send + Sync + 'static {
    fn route(&self, target: std::net::IpAddr) -> Result<RouteInfo, collector_windows::NativeError>;
    fn probe(
        &self,
        target: std::net::IpAddr,
        route: &RouteInfo,
        timeout: u32,
        gate: &LaunchGate,
        deadline: Instant,
    ) -> Result<collector_windows::ProbeReply, collector_windows::NativeError>;
    fn live(&self) -> bool {
        false
    }
}
struct WindowsBackend;
impl ProbeBackend for WindowsBackend {
    fn route(&self, target: std::net::IpAddr) -> Result<RouteInfo, collector_windows::NativeError> {
        best_route(target)
    }
    fn probe(
        &self,
        target: std::net::IpAddr,
        route: &RouteInfo,
        timeout: u32,
        gate: &LaunchGate,
        deadline: Instant,
    ) -> Result<collector_windows::ProbeReply, collector_windows::NativeError> {
        probe_with_gate(target, route, timeout, gate, Some(deadline))
    }
    fn live(&self) -> bool {
        true
    }
}

enum WriteMessage {
    Observation(ProbeObservation),
    Event(u64, String, serde_json::Value),
    End(EndCoverage),
    Stop(bool),
}
struct CollectionEnd {
    missing_slots: u64,
}

fn elapsed(origin: Instant) -> u64 {
    origin.elapsed().as_nanos().min(u64::MAX as u128) as u64
}
fn utc() -> AppResult<u64> {
    crate::current_utc_ns()
}
fn send(sender: &SyncSender<WriteMessage>, message: WriteMessage) -> AppResult<()> {
    sender.try_send(message).map_err(|_|"bounded storage queue unavailable; session interrupted rather than silently losing data".into())
}

pub async fn monitor(mut config: MonitorConfig, include_gateway: bool) -> AppResult<()> {
    if include_gateway {
        let mut gateways = vec![];
        for target in &config.targets {
            match best_route(*target) {
                Ok(route) if route_policy::gateway(*target, &route).is_ok() => {
                    if !config.targets.contains(&route.next_hop)
                        && !gateways.contains(&route.next_hop)
                    {
                        gateways.push(route.next_hop);
                    }
                }
                Ok(_) => eprintln!(
                    "A selected path has no supported unscoped ICMP gateway; its external target remains selected. No substitute was chosen."
                ),
                Err(error) => eprintln!("Gateway selection unavailable: {error}"),
            }
        }
        config.targets.extend(gateways);
        config.validate()?;
    }
    let root = runtime_directory()?;
    let _lock = crate::lock_runtime()?;
    let path = root.join("data/sessions.sqlite");
    let mut store = Store::open_guarded(&path, 512, super::space_probe())?;
    let recovered = store.recover_interrupted()?;
    if recovered > 0 {
        eprintln!("Marked {recovered} abandoned sessions interrupted.");
    }
    let maintenance = store.maintenance_step(utc()?)?;
    if maintenance.data_rows_deleted > 0 || maintenance.more_expired_data {
        println!(
            "Startup retention: {} data rows removed; additional cleanup pending={}. Use storage maintain while idle for more.",
            maintenance.data_rows_deleted, maintenance.more_expired_data
        );
    }
    store.enforce_quota()?;
    let session_id = format!("session-{:x}", utc()?);
    let header = SessionHeader {
        schema_version: SCHEMA_VERSION,
        session_id: session_id.clone(),
        provenance: Provenance::Live,
        collector_version: env!("CARGO_PKG_VERSION").into(),
        platform: "windows".into(),
        config: config.clone(),
    };
    store.create_session(&header, utc()?)?;
    store.event(
        &session_id,
        0,
        "storage_policy",
        &serde_json::to_value(store.policy()?)?,
    )?;
    println!(
        "Live session {session_id}: {} explicit targets, {} ms interval, {} seconds. Ctrl-C stops collection.",
        config.targets.len(),
        config.interval_ms,
        config.duration_seconds
    );
    println!("Data stays in user-local storage. API submission is not proof of wire transmission.");
    let (sender, receiver) = sync_channel::<WriteMessage>(4096);
    let writer_session = session_id.clone();
    let writer = std::thread::spawn(move || -> AppResult<FinalCheckpoint> {
        let result = (|| -> AppResult<FinalCheckpoint> {
            let mut batch = vec![];
            let mut end = None;
            let mut last_flush = Instant::now();
            loop {
                match receiver.recv_timeout(Duration::from_millis(100)) {
                    Ok(WriteMessage::Observation(value)) => batch.push(value),
                    Ok(WriteMessage::Event(ns, kind, value)) => {
                        store.event(&writer_session, ns, &kind, &value)?
                    }
                    Ok(WriteMessage::End(coverage)) => end = Some(coverage),
                    Ok(WriteMessage::Stop(interrupted)) => {
                        let checkpoint = store.finish_collection(
                            &writer_session,
                            &batch,
                            end.as_ref(),
                            interrupted,
                        )?;
                        return Ok(checkpoint);
                    }
                    Err(std::sync::mpsc::RecvTimeoutError::Disconnected) => {
                        return Err("collector disconnected before completing session".into());
                    }
                    Err(std::sync::mpsc::RecvTimeoutError::Timeout) => {}
                }
                if batch.len() >= 256 || last_flush.elapsed() >= Duration::from_secs(1) {
                    if !batch.is_empty() {
                        store.write_batch(&writer_session, &batch)?;
                        batch.clear();
                    }
                    last_flush = Instant::now();
                }
            }
        })();
        if result.is_err() {
            let _ = store.finish_collection(&writer_session, &[], None, true);
        }
        result
    });
    let result = collect(&config, &sender, Arc::new(WindowsBackend)).await;
    // Never leave the writer running after handing back the CLI. Stop normally
    // waits for its bounded queue to drain; on failure channel drop interrupts.
    let interrupted = result.as_ref().map_or(true, |end| end.missing_slots > 0);
    let stop_result = sender.send(WriteMessage::Stop(interrupted));
    drop(sender);
    let writer_result = writer.join().map_err(|_| "storage writer panicked")?;
    match writer_result? {
        FinalCheckpoint::Complete => {}
        FinalCheckpoint::Deferred => eprintln!(
            "storage: final checkpoint deferred by an active reader; committed data remains in WAL"
        ),
        FinalCheckpoint::Failed { sqlite_code } => eprintln!(
            "storage: session committed; final checkpoint failed (SQLite code {sqlite_code:?})"
        ),
    }
    let completion = result?;
    stop_result.map_err(|_| "storage writer stopped early")?;
    println!("Session saved: {session_id}");
    if completion.missing_slots > 0 {
        println!(
            "Incomplete sampling coverage: {} due slots were not measured. These gaps are not packet loss; session marked interrupted.",
            completion.missing_slots
        );
    }
    Store::open_readonly(&path)?.read_snapshot(|store| summary(store, &session_id))?;
    Ok(())
}
