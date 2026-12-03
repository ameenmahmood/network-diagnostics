use crate::{AppResult, runtime_directory, summary};
use collector_windows::{RouteWatch, best_route, probe};
use diagnostic_core::{
    anomaly::Detector,
    clock::ClockTracker,
    scheduler::{LaunchBudget, Schedule},
};
use diagnostic_model::*;
use diagnostic_storage::Store;
use std::{
    sync::{
        Arc,
        atomic::{AtomicBool, Ordering},
        mpsc::{SyncSender, sync_channel},
    },
    time::{Duration, Instant, SystemTime, UNIX_EPOCH},
};
use tokio::task::JoinSet;

trait ProbeBackend: Send + Sync + 'static {
    fn route(&self, target: std::net::IpAddr) -> Result<RouteInfo, collector_windows::NativeError>;
    fn probe(
        &self,
        target: std::net::IpAddr,
        route: &RouteInfo,
        timeout: u32,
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
    ) -> Result<collector_windows::ProbeReply, collector_windows::NativeError> {
        probe(target, route, timeout)
    }
    fn live(&self) -> bool {
        true
    }
}

enum WriteMessage {
    Observation(ProbeObservation),
    Event(u64, String, serde_json::Value),
    Stop(bool),
}
struct CollectionEnd {
    missing_slots: u64,
}

fn elapsed(origin: Instant) -> u64 {
    origin.elapsed().as_nanos().min(u64::MAX as u128) as u64
}
fn utc() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap_or_default()
        .as_nanos()
        .min(u64::MAX as u128) as u64
}
fn send(sender: &SyncSender<WriteMessage>, message: WriteMessage) -> AppResult<()> {
    sender.try_send(message).map_err(|_|"bounded storage queue unavailable; session interrupted rather than silently losing data".into())
}

pub async fn monitor(mut config: MonitorConfig, include_gateway: bool) -> AppResult<()> {
    if include_gateway {
        let mut gateways = vec![];
        for target in &config.targets {
            match best_route(*target) {
                Ok(route) if !route.next_hop.is_unspecified() => {
                    if !config.targets.contains(&route.next_hop)
                        && !gateways.contains(&route.next_hop)
                    {
                        gateways.push(route.next_hop);
                    }
                }
                Ok(_) => eprintln!(
                    "A selected path has no usable next-hop gateway; no substitute was chosen."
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
    let mut store = Store::open(&path)?;
    let recovered = store.recover_interrupted()?;
    if recovered > 0 {
        eprintln!("Marked {recovered} abandoned sessions interrupted.");
    }
    let maintenance = store.maintenance_step(utc())?;
    if maintenance.data_rows_deleted > 0 || maintenance.more_expired_data {
        println!(
            "Startup retention: {} data rows removed; additional cleanup pending={}. Use storage maintain while idle for more.",
            maintenance.data_rows_deleted, maintenance.more_expired_data
        );
    }
    store.enforce_quota()?;
    let session_id = format!("session-{:x}", utc());
    let header = SessionHeader {
        schema_version: SCHEMA_VERSION,
        session_id: session_id.clone(),
        provenance: Provenance::Live,
        collector_version: env!("CARGO_PKG_VERSION").into(),
        platform: "windows".into(),
        config: config.clone(),
    };
    store.create_session(&header, utc())?;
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
    let writer = std::thread::spawn(move || -> AppResult<()> {
        let result = (|| -> AppResult<()> {
            let mut batch = vec![];
            let mut last_flush = Instant::now();
            loop {
                match receiver.recv_timeout(Duration::from_millis(100)) {
                    Ok(WriteMessage::Observation(value)) => batch.push(value),
                    Ok(WriteMessage::Event(ns, kind, value)) => {
                        store.event(&writer_session, ns, &kind, &value)?
                    }
                    Ok(WriteMessage::Stop(interrupted)) => {
                        if !batch.is_empty() {
                            store.write_batch(&writer_session, &batch)?;
                        }
                        store.finish(
                            &writer_session,
                            if interrupted {
                                "interrupted"
                            } else {
                                "completed"
                            },
                        )?;
                        return Ok(());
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
            let _ = store.finish(&writer_session, "interrupted");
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
    writer_result?;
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

async fn collect<B: ProbeBackend>(
    config: &MonitorConfig,
    sender: &SyncSender<WriteMessage>,
    backend: Arc<B>,
) -> AppResult<CollectionEnd> {
    let origin = Instant::now();
    let mut schedule = Schedule::new(config.targets.len(), config.interval_ms * 1_000_000);
    let mut budget = LaunchBudget::default();
    let mut clock = ClockTracker::default();
    let mut routes: Vec<Option<RouteInfo>> = vec![None; config.targets.len()];
    let mut epochs = vec![0u64; config.targets.len()];
    let mut in_flight = vec![0u8; config.targets.len()];
    let mut detectors: Vec<_> = (0..config.targets.len())
        .map(|_| Detector::default())
        .collect();
    let watch = if backend.live() {
        Some(RouteWatch::new())
    } else {
        None
    };
    if let Some(Err(error)) = &watch {
        send(
            sender,
            WriteMessage::Event(
                0,
                "capability".into(),
                serde_json::json!({"route_notifications":"unavailable","reason":error.to_string(),"fallback":"per-destination route lookup before probes"}),
            ),
        )?;
    }
    let mut tasks: JoinSet<(usize, ProbeObservation, Option<String>)> = JoinSet::new();
    let stopped = Arc::new(AtomicBool::new(false));
    let mut tick = tokio::time::interval(Duration::from_millis(20));
    tick.set_missed_tick_behavior(tokio::time::MissedTickBehavior::Skip);
    let stop_signal = tokio::signal::ctrl_c();
    tokio::pin!(stop_signal);
    let mut stop = false;
    let mut fatal: Option<String> = None;
    let mut stop_horizon = None;
    let mut stop_reason = "duration";
    let mut missing_slots = 0u64;
    loop {
        if stop && tasks.is_empty() {
            break;
        }
        tokio::select! {
            signal=&mut stop_signal, if !stop=>{
                if let Err(error)=signal {fatal=Some(format!("Ctrl-C listener failed: {error}"));}
                stop=true;stopped.store(true,Ordering::Release);
                stop_horizon=Some(elapsed(origin).min(config.duration_seconds*1_000_000_000));stop_reason="user_stop";
            }
            completed=tasks.join_next(),if !tasks.is_empty()=>{
                match completed.unwrap() {
                    Ok((index,observation,error))=>{
                        in_flight[index]-=1;
                        for anomaly in detectors[index].observe(&observation) {
                            if let Err(error)=send(sender,WriteMessage::Event(observation.completed_ns,"anomaly".into(),serde_json::json!({"target_id":observation.target_id,"sequence":observation.sequence,"kind":format!("{anomaly:?}"),"confidence":"inconclusive"}))) {fatal=Some(error.to_string());stop=true;}
                        }
                        if let Err(error)=send(sender,WriteMessage::Observation(observation)) {fatal=Some(error.to_string());stop=true;}
                        if let Some(error)=error {fatal=Some(error);stop=true;}
                    }
                    Err(error)=>{fatal=Some(format!("native worker failed: {error}"));stop=true;}
                }
            }
            _=tick.tick(),if !stop=>{
                let before=elapsed(origin);let wall=utc();let now=elapsed(origin);
                if let Some(anchor)=clock.sample(now,wall,now-before) {
                    send(sender,WriteMessage::Event(now,"clock_anchor".into(),serde_json::to_value(anchor)?))?;
                }
                if now >= config.duration_seconds*1_000_000_000 {stop_horizon=Some(config.duration_seconds*1_000_000_000);stop=true;stopped.store(true,Ordering::Release);continue;}
                if watch.as_ref().is_some_and(|result|result.as_ref().is_ok_and(|watch|watch.changed())) {send(sender,WriteMessage::Event(now,"route_change_notification".into(),serde_json::json!({"refresh":"before next per-destination probe"})))?;}
                for due in schedule.poll(now) {
                    let index=due.target;let id=format!("t{index}");
                    if due.missed>0 {missing_slots+=due.missed;send(sender,WriteMessage::Event(now,"skipped_range".into(),serde_json::json!({"target_id":id,"first_sequence":due.first_missed_sequence,"count":due.missed,"reason":"collector_wake_gap"})))?;}
                    let route_result=backend.route(config.targets[index]);
                    let route=route_result.as_ref().ok().cloned();
                    if routes[index]!=route {epochs[index]+=1;routes[index]=route.clone();send(sender,WriteMessage::Event(now,"route".into(),serde_json::json!({"target_id":id,"epoch":epochs[index],"route":route})))?;}
                    let mut observation=ProbeObservation {target_id:id,sequence:due.sequence,segment_id:clock.segment,route_epoch:epochs[index],scheduled_due_ns:due.due_ns,dispatched_ns:None,completed_ns:now,outcome:Outcome::Skipped,api_rtt_ms:None,send_state:SendState::NotAttempted,scheduling_impaired:now.saturating_sub(due.due_ns)>=100_000_000||due.missed>0,native_error:None,reason:None};
                    let Some(route)=route else {
                        observation.outcome=Outcome::TargetUnavailable;observation.reason=Some(route_result.unwrap_err().to_string());send(sender,WriteMessage::Observation(observation))?;continue;
                    };
                    if in_flight[index]>=2 || tasks.len()>=8 || !budget.take(now) {observation.reason=Some("probe_concurrency_or_rate_limit".into());send(sender,WriteMessage::Observation(observation))?;continue;}
                    in_flight[index]+=1;let target=config.targets[index];let timeout=config.timeout_ms;let stop_flag=stopped.clone();let worker_backend=backend.clone();let deadline_ns=config.duration_seconds*1_000_000_000;
                    tasks.spawn_blocking(move||{
                        if stop_flag.load(Ordering::Acquire)||elapsed(origin)>=deadline_ns {observation.outcome=Outcome::Cancelled;observation.completed_ns=elapsed(origin);return (index,observation,None);}
                        observation.dispatched_ns=Some(elapsed(origin));
                        observation.scheduling_impaired|=observation.dispatched_ns.unwrap().saturating_sub(observation.scheduled_due_ns)>=100_000_000;
                        let result=worker_backend.probe(target,&route,timeout);observation.completed_ns=elapsed(origin);
                        match result {
                            Ok(reply)=>{observation.dispatched_ns=Some(reply.api_invoked_at.duration_since(origin).as_nanos() as u64);observation.scheduling_impaired|=observation.dispatched_ns.unwrap().saturating_sub(observation.scheduled_due_ns)>=100_000_000;observation.outcome=reply.outcome;observation.api_rtt_ms=reply.rtt_ms;observation.send_state=reply.send_state;observation.native_error=reply.code;(index,observation,None)}
                            Err(error)=>{observation.dispatched_ns=None;observation.outcome=Outcome::LocalError;observation.native_error=Some(error.code);observation.reason=Some(error.to_string());(index,observation,Some(error.to_string()))}
                        }
                    });
                }
            }
        }
        if stop && stop_horizon.is_none() {
            stop_horizon = Some(elapsed(origin).min(config.duration_seconds * 1_000_000_000));
            stop_reason = "collector_error";
        }
        if stop && tasks.is_empty() {
            break;
        }
    }
    let now = elapsed(origin);
    let horizon = stop_horizon.unwrap_or(now.min(config.duration_seconds * 1_000_000_000));
    for range in schedule.finish(horizon) {
        missing_slots += range.count;
        send(
            sender,
            WriteMessage::Event(
                now,
                "skipped_range".into(),
                serde_json::json!({"target_id":format!("t{}",range.target),"first_sequence":range.first_sequence,"count":range.count,"reason":"session_end_collection_gap"}),
            ),
        )?;
    }
    send(
        sender,
        WriteMessage::Event(
            now,
            "session_end".into(),
            serde_json::json!({"stop_reason":stop_reason,"stop_horizon_ns":horizon,"actual_end_ns":now,"expected_slots_per_target":horizon.div_ceil(config.interval_ms*1_000_000),"missing_due_slots":missing_slots,"coverage_complete":missing_slots==0}),
        ),
    )?;
    if let Some(error) = fatal {
        Err(error.into())
    } else {
        Ok(CollectionEnd { missing_slots })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    struct SyntheticBackend;
    impl ProbeBackend for SyntheticBackend {
        fn route(
            &self,
            target: std::net::IpAddr,
        ) -> Result<RouteInfo, collector_windows::NativeError> {
            Ok(RouteInfo {
                source: target,
                next_hop: "192.0.2.254".parse().unwrap(),
                interface_index: 1,
                interface_luid: 1,
                route_metric: 0,
                source_scope_id: 0,
            })
        }
        fn probe(
            &self,
            target: std::net::IpAddr,
            _: &RouteInfo,
            timeout: u32,
        ) -> Result<collector_windows::ProbeReply, collector_windows::NativeError> {
            let api_invoked_at = Instant::now();
            let slow = target == "192.0.2.1".parse::<std::net::IpAddr>().unwrap();
            if slow {
                std::thread::sleep(Duration::from_millis(timeout as u64));
            }
            Ok(collector_windows::ProbeReply {
                outcome: if slow {
                    Outcome::Timeout
                } else {
                    Outcome::Reply
                },
                rtt_ms: if slow { None } else { Some(1.0) },
                code: None,
                send_state: SendState::ApiSubmitted,
                api_invoked_at,
            })
        }
    }
    #[tokio::test]
    async fn real_coordinator_keeps_fast_target_independent_of_synthetic_timeouts() {
        let config = MonitorConfig {
            targets: vec!["192.0.2.1".parse().unwrap(), "192.0.2.2".parse().unwrap()],
            interval_ms: 1000,
            timeout_ms: 2000,
            duration_seconds: 3,
        };
        let (sender, receiver) = sync_channel(4096);
        collect(&config, &sender, Arc::new(SyntheticBackend))
            .await
            .unwrap();
        drop(sender);
        let observations: Vec<_> = receiver
            .into_iter()
            .filter_map(|message| {
                if let WriteMessage::Observation(value) = message {
                    Some(value)
                } else {
                    None
                }
            })
            .collect();
        let fast: Vec<_> = observations
            .iter()
            .filter(|item| item.target_id == "t1")
            .collect();
        assert_eq!(fast.len(), 3);
        assert!(fast.iter().all(|item| item.outcome == Outcome::Reply));
        assert_eq!(
            fast.iter().map(|item| item.sequence).collect::<Vec<_>>(),
            vec![0, 1, 2]
        );
        assert!(
            observations
                .iter()
                .filter(|item| item.target_id == "t0")
                .all(|item| item.outcome == Outcome::Timeout || item.outcome == Outcome::Skipped)
        );
    }

    struct BlockingRouteBackend {
        calls: std::sync::atomic::AtomicUsize,
        probes: std::sync::atomic::AtomicUsize,
    }
    impl ProbeBackend for BlockingRouteBackend {
        fn route(
            &self,
            target: std::net::IpAddr,
        ) -> Result<RouteInfo, collector_windows::NativeError> {
            if self.calls.fetch_add(1, Ordering::AcqRel) == 1 {
                std::thread::sleep(Duration::from_secs(4));
            }
            SyntheticBackend.route(target)
        }
        fn probe(
            &self,
            target: std::net::IpAddr,
            route: &RouteInfo,
            timeout: u32,
        ) -> Result<collector_windows::ProbeReply, collector_windows::NativeError> {
            self.probes.fetch_add(1, Ordering::AcqRel);
            SyntheticBackend.probe(target, route, timeout)
        }
    }
    #[tokio::test]
    async fn terminal_collection_pause_records_tail_and_does_not_launch_after_deadline() {
        let config = MonitorConfig {
            targets: vec!["192.0.2.2".parse().unwrap()],
            interval_ms: 1000,
            timeout_ms: 2000,
            duration_seconds: 3,
        };
        let backend = Arc::new(BlockingRouteBackend {
            calls: std::sync::atomic::AtomicUsize::new(0),
            probes: std::sync::atomic::AtomicUsize::new(0),
        });
        let (sender, receiver) = sync_channel(4096);
        let result = collect(&config, &sender, backend.clone()).await.unwrap();
        drop(sender);
        assert_eq!(result.missing_slots, 1);
        assert_eq!(backend.probes.load(Ordering::Acquire), 1);
        let messages: Vec<_> = receiver.into_iter().collect();
        assert!(messages.iter().any(|message|matches!(message,WriteMessage::Event(_,kind,value) if kind=="session_end" && value["coverage_complete"]==false && value["missing_due_slots"]==1)));
        assert!(messages.iter().any(|message|matches!(message,WriteMessage::Event(_,kind,value) if kind=="skipped_range" && value["reason"]=="session_end_collection_gap" && value["first_sequence"]==2)));
    }
}
