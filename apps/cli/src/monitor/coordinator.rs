use super::*;
use diagnostic_core::{
    launch::LaunchGate,
    route::{self, RouteTracker},
    scheduler::{SCHEDULING_LAG_THRESHOLD_NS, Schedule},
};
use diagnostic_model::{ECHO_LAUNCH_BUDGET_REASON, WORKER_CAPACITY_REASON};
use std::future::Future;
use tokio::task::JoinSet;

#[cfg(test)]
mod tests;

enum Worker {
    Route(
        usize,
        ProbeObservation,
        Option<Result<RouteInfo, collector_windows::NativeError>>,
    ),
    Probe(
        usize,
        ProbeObservation,
        Option<collector_windows::NativeError>,
    ),
}
struct Output<'a> {
    sender: &'a SyncSender<WriteMessage>,
    error: Option<String>,
}
impl Output<'_> {
    fn emit(&mut self, message: WriteMessage) {
        if self.error.is_none()
            && let Err(error) = send(self.sender, message)
        {
            self.error = Some(error.to_string());
        }
    }
    fn gap(&mut self, target: usize, range: &mut Option<(u64, u64)>, now: u64) {
        if let Some((first, count)) = range.take() {
            self.emit(WriteMessage::Event(now,"skipped_range".into(),serde_json::json!({"target_id":format!("t{target}"),"first_sequence":first,"count":count,"reason":"route_lookup_pending"})));
        }
    }
}
struct CloseOnDrop(Arc<LaunchGate>);
impl Drop for CloseOnDrop {
    fn drop(&mut self) {
        self.0.close();
    }
}

pub(super) async fn collect<B: ProbeBackend>(
    config: &MonitorConfig,
    sender: &SyncSender<WriteMessage>,
    backend: Arc<B>,
) -> AppResult<CollectionEnd> {
    collect_until(config, sender, backend, tokio::signal::ctrl_c()).await
}

async fn collect_until<B: ProbeBackend, F: Future<Output = std::io::Result<()>>>(
    config: &MonitorConfig,
    sender: &SyncSender<WriteMessage>,
    backend: Arc<B>,
    stop_signal: F,
) -> AppResult<CollectionEnd> {
    collect_with_utc(config, sender, backend, stop_signal, utc).await
}

async fn collect_with_utc<B: ProbeBackend, F: Future<Output = std::io::Result<()>>>(
    config: &MonitorConfig,
    sender: &SyncSender<WriteMessage>,
    backend: Arc<B>,
    stop_signal: F,
    mut utc_sample: impl FnMut() -> AppResult<u64>,
) -> AppResult<CollectionEnd> {
    config.validate()?;
    let origin = Instant::now();
    let deadline = origin + Duration::from_secs(config.duration_seconds);
    let duration_ns = config.duration_seconds * 1_000_000_000;
    let mut schedule = Schedule::new(config.targets.len(), config.interval_ms * 1_000_000);
    let mut clock = ClockTracker::default();
    let mut paths: Vec<_> = (0..config.targets.len())
        .map(|_| RouteTracker::default())
        .collect();
    let mut in_flight = vec![0u8; config.targets.len()];
    let mut routing = vec![false; config.targets.len()];
    let mut route_gaps = vec![None; config.targets.len()];
    let mut detectors: Vec<_> = (0..config.targets.len())
        .map(|_| Detector::default())
        .collect();
    let gate = Arc::new(LaunchGate::default());
    let _close = CloseOnDrop(gate.clone());
    let mut output = Output {
        sender,
        error: None,
    };
    let watch = if backend.live() {
        Some(RouteWatch::new())
    } else {
        None
    };
    if let Some(Err(error)) = &watch {
        output.emit(WriteMessage::Event(0,"capability".into(),serde_json::json!({"route_notifications":"unavailable","reason":error.to_string(),"fallback":"per-destination route lookup before probes"})));
    }
    let mut tasks = JoinSet::<Worker>::new();
    let wake = tokio::time::sleep_until(tokio::time::Instant::from_std(origin));
    tokio::pin!(wake);
    tokio::pin!(stop_signal);
    let mut stop = false;
    let mut fatal = None;
    let mut horizon = None;
    let mut reason = "duration";
    let mut missing = 0u64;
    let mut coverage_known = true;
    while !stop || !tasks.is_empty() {
        tokio::select! {
            biased;
            signal=&mut stop_signal,if !stop=>{
                if signal.is_err(){fatal=Some("Ctrl-C listener failed".to_string());reason="collector_error";}else{reason="user_stop";}
                horizon=Some(elapsed(origin).min(duration_ns));stop=true;
            }
            completed=tasks.join_next(),if !tasks.is_empty()=>{
                match completed.unwrap() {
                    Err(_)=>{coverage_known=false;fatal=Some("collector worker panicked; remaining owned work drained; coverage unknown".into());stop=true;reason="collector_error";}
                    Ok(Worker::Probe(index,observation,error))=>{
                        in_flight[index]-=1;
                        for anomaly in detectors[index].observe(&observation){
                            output.emit(WriteMessage::Event(observation.completed_ns,"anomaly".into(),serde_json::json!({"target_id":observation.target_id,"sequence":observation.sequence,"kind":format!("{anomaly:?}"),"confidence":"inconclusive"})));
                        }
                        output.emit(WriteMessage::Observation(observation));
                        if let Some(error)=error {fatal=Some(error.to_string());stop=true;reason="collector_error";}
                    }
                    Ok(Worker::Route(index,mut observation,result))=>{
                        in_flight[index]-=1;routing[index]=false;
                        output.gap(index,&mut route_gaps[index],elapsed(origin));
                        if !stop && Instant::now()>=deadline {stop=true;horizon=Some(duration_ns);}
                        if let Some(result) = result.filter(|_| !stop && output.error.is_none()) {
                            let result=result.and_then(|selected|route::validate(config.targets[index],&selected).map(|_|selected).map_err(|_|collector_windows::NativeError{operation:"route_validation",code:87,echo_invoked_at:None}));
                            let selected=result.as_ref().ok().cloned();
                            if paths[index].update(selected.clone()) {
                                output.emit(WriteMessage::Event(observation.completed_ns,"route".into(),serde_json::json!({"target_id":observation.target_id,"epoch":paths[index].epoch(),"route":selected})));
                            }
                            observation.route_epoch=paths[index].epoch();
                            observation.segment_id=clock.segment;
                            match result {
                                Err(error)=>{observation.outcome=Outcome::TargetUnavailable;observation.native_error=Some(error.code);observation.reason=Some(error.to_string());output.emit(WriteMessage::Observation(observation));}
                                Ok(selected) if output.error.is_none()=>{
                                    in_flight[index]+=1;
                                    let backend=backend.clone();let gate=gate.clone();let target=config.targets[index];let timeout=config.timeout_ms;
                                    tasks.spawn_blocking(move||{
                                        if gate.is_closed() || Instant::now()>=deadline {
                                            observation.outcome=Outcome::Cancelled;observation.completed_ns=elapsed(origin);
                                            return Worker::Probe(index,observation,None);
                                        }
                                        let result=backend.probe(target,&selected,timeout,&gate,deadline);
                                        observation.completed_ns=elapsed(origin);
                                        match result {
                                            Ok(reply)=>{
                                                observation.dispatched_ns=reply.api_invoked_at.map(|at|at.saturating_duration_since(origin).as_nanos() as u64);
                                                observation.scheduling_impaired|=observation.dispatched_ns.is_some_and(|at|at.saturating_sub(observation.scheduled_due_ns)>=SCHEDULING_LAG_THRESHOLD_NS);
                                                observation.outcome=reply.outcome;observation.api_rtt_ms=reply.rtt_ms;observation.send_state=reply.send_state;observation.native_error=reply.code;
                                                if reply.outcome == Outcome::Skipped {
                                                    observation.reason=Some(ECHO_LAUNCH_BUDGET_REASON.into());
                                                }
                                                Worker::Probe(index,observation,None)
                                            }
                                            Err(error)=>{
                                                observation.dispatched_ns=error.echo_invoked_at.map(|at|at.saturating_duration_since(origin).as_nanos() as u64);
                                                observation.send_state=if observation.dispatched_ns.is_some(){SendState::ApiSubmitted}else{SendState::NotAttempted};
                                                observation.scheduling_impaired|=observation.dispatched_ns.is_some_and(|at|at.saturating_sub(observation.scheduled_due_ns)>=SCHEDULING_LAG_THRESHOLD_NS);
                                                observation.outcome=Outcome::LocalError;observation.native_error=Some(error.code);observation.reason=Some(error.to_string());Worker::Probe(index,observation,Some(error))
                                            }
                                        }
                                    });
                                }
                                Ok(_)=>{}
                            }
                        } else {
                            observation.outcome=Outcome::Cancelled;observation.completed_ns=elapsed(origin);
                            output.emit(WriteMessage::Observation(observation));
                        }
                    }
                }
            }
            _=&mut wake,if !stop=>{
                let before=elapsed(origin);
                match utc_sample() {
                    Err(error)=>{fatal=Some(error.to_string());stop=true;reason="collector_error";}
                    Ok(wall)=>{
                        let now=elapsed(origin);
                        if let Some(anchor)=clock.sample(now,wall,now-before){output.emit(WriteMessage::Event(now,"clock_anchor".into(),serde_json::to_value(anchor).expect("typed finite clock anchor")));}
                        if now>=duration_ns {stop=true;horizon=Some(duration_ns);}
                        else if output.error.is_none() {
                            if watch.as_ref().is_some_and(|v|v.as_ref().is_ok_and(|w|w.changed())){output.emit(WriteMessage::Event(now,"route_change_notification".into(),serde_json::json!({"refresh":"before next per-destination probe"})));}
                            for due in schedule.poll(now) {
                                let index=due.target;let id=format!("t{index}");
                                if due.missed>0 {
                                    output.gap(index,&mut route_gaps[index],now);
                                    missing+=due.missed;
                                    output.emit(WriteMessage::Event(now,"skipped_range".into(),serde_json::json!({"target_id":id,"first_sequence":due.first_missed_sequence,"count":due.missed,"reason":"collector_wake_gap"})));
                                }
                                if output.error.is_some() {break;}
                                if routing[index] {
                                    let range=route_gaps[index].get_or_insert((due.sequence,0));range.1+=1;missing+=1;continue;
                                }
                                let mut observation=ProbeObservation{target_id:id,sequence:due.sequence,segment_id:clock.segment,route_epoch:paths[index].epoch(),scheduled_due_ns:due.due_ns,dispatched_ns:None,completed_ns:now,outcome:Outcome::Skipped,api_rtt_ms:None,send_state:SendState::NotAttempted,scheduling_impaired:now.saturating_sub(due.due_ns)>=SCHEDULING_LAG_THRESHOLD_NS||due.missed>0,native_error:None,reason:None};
                                if in_flight[index]>=2 || tasks.len()>=8 {
                                    observation.reason=Some(WORKER_CAPACITY_REASON.into());output.emit(WriteMessage::Observation(observation));continue;
                                }
                                routing[index]=true;in_flight[index]+=1;
                                let backend=backend.clone();let target=config.targets[index];let gate=gate.clone();
                                tasks.spawn_blocking(move || {
                                    let result = (!gate.is_closed() && Instant::now() < deadline)
                                        .then(|| backend.route(target));
                                    observation.completed_ns = elapsed(origin);
                                    Worker::Route(index, observation, result)
                                });
                            }
                        }
                        let next_wake_ns = schedule.next_wake_ns(now, duration_ns);
                        let next_wake = origin + Duration::from_nanos(next_wake_ns);
                        wake.as_mut().reset(tokio::time::Instant::from_std(next_wake));
                    }
                }
            }
        }
        if output.error.is_some() {
            stop = true;
            reason = "collector_error";
        }
        if stop {
            if horizon.is_none() {
                horizon = Some(elapsed(origin).min(duration_ns));
            }
            if !gate.is_closed() && backend.live() {
                eprintln!("Stopping collection; waiting for active requests to finish.");
            }
            gate.close_admission();
        }
    }
    let now = elapsed(origin);
    let horizon = horizon.unwrap_or(now.min(duration_ns));
    for (index, range) in route_gaps.iter_mut().enumerate() {
        output.gap(index, range, now);
    }
    for range in schedule.finish(horizon) {
        missing += range.count;
        output.emit(WriteMessage::Event(now,"skipped_range".into(),serde_json::json!({"target_id":format!("t{}",range.target),"first_sequence":range.first_sequence,"count":range.count,"reason":"session_end_collection_gap"})));
    }
    if coverage_known {
        output.emit(WriteMessage::End(EndCoverage {
            stop_reason: reason.into(),
            stop_horizon_ns: horizon,
            actual_end_ns: now,
            expected_slots_per_target: horizon.div_ceil(config.interval_ms * 1_000_000),
            missing_due_slots: missing,
            coverage_complete: missing == 0,
        }));
    }
    if let Some(error) = fatal.or(output.error) {
        Err(error.into())
    } else {
        Ok(CollectionEnd {
            missing_slots: missing,
        })
    }
}
