use super::*;
use std::sync::{
    Condvar, Mutex,
    atomic::{AtomicUsize, Ordering},
    mpsc,
};

fn config(seconds: u64) -> MonitorConfig {
    MonitorConfig {
        targets: vec!["192.0.2.1".parse().unwrap(), "192.0.2.2".parse().unwrap()],
        interval_ms: 1000,
        timeout_ms: 1000,
        duration_seconds: seconds,
    }
}
fn route_for(target: std::net::IpAddr) -> RouteInfo {
    RouteInfo {
        source: target,
        next_hop: "192.0.2.254".parse().unwrap(),
        interface_index: 1,
        interface_luid: 101,
        route_metric: 0,
        source_scope_id: 0,
    }
}
fn reply(gate: &LaunchGate, deadline: Instant, wait: Duration) -> collector_windows::ProbeReply {
    let at = gate.submit(Instant::now).filter(|at| *at < deadline);
    if at.is_some() {
        std::thread::sleep(wait);
    }
    collector_windows::ProbeReply {
        outcome: if at.is_some() {
            Outcome::Reply
        } else {
            Outcome::Cancelled
        },
        rtt_ms: at.map(|_| 1.0),
        code: None,
        send_state: if at.is_some() {
            SendState::ApiSubmitted
        } else {
            SendState::NotAttempted
        },
        api_invoked_at: at,
    }
}
fn messages(receiver: mpsc::Receiver<WriteMessage>) -> Vec<WriteMessage> {
    receiver.into_iter().collect()
}
fn samples(messages: &[WriteMessage]) -> Vec<&ProbeObservation> {
    messages
        .iter()
        .filter_map(|v| {
            if let WriteMessage::Observation(v) = v {
                Some(v)
            } else {
                None
            }
        })
        .collect()
}

struct DelayedRoute {
    slow: Duration,
    probes: AtomicUsize,
    active: AtomicUsize,
}
impl ProbeBackend for DelayedRoute {
    fn route(&self, target: std::net::IpAddr) -> Result<RouteInfo, collector_windows::NativeError> {
        self.active.fetch_add(1, Ordering::AcqRel);
        if target == "192.0.2.1".parse::<std::net::IpAddr>().unwrap() {
            std::thread::sleep(self.slow);
        }
        self.active.fetch_sub(1, Ordering::AcqRel);
        Ok(route_for(target))
    }
    fn probe(
        &self,
        _: std::net::IpAddr,
        _: &RouteInfo,
        _: u32,
        gate: &LaunchGate,
        deadline: Instant,
    ) -> Result<collector_windows::ProbeReply, collector_windows::NativeError> {
        let result = reply(gate, deadline, Duration::ZERO);
        if result.api_invoked_at.is_some() {
            self.probes.fetch_add(1, Ordering::AcqRel);
        }
        Ok(result)
    }
}
#[tokio::test]
async fn delayed_route_does_not_block_other_target_and_deadline_closes_launches() {
    let backend = Arc::new(DelayedRoute {
        slow: Duration::from_millis(2300),
        probes: AtomicUsize::new(0),
        active: AtomicUsize::new(0),
    });
    let (sender, receiver) = sync_channel(4096);
    let end = collect_until(&config(2), &sender, backend.clone(), std::future::pending())
        .await
        .unwrap();
    drop(sender);
    let messages = messages(receiver);
    let samples = samples(&messages);
    assert_eq!(backend.active.load(Ordering::Acquire), 0);
    assert_eq!(backend.probes.load(Ordering::Acquire), 2);
    assert_eq!(
        samples
            .iter()
            .filter(|v| v.target_id == "t1" && v.outcome == Outcome::Reply)
            .count(),
        2
    );
    assert!(samples.iter().any(|v| v.target_id == "t0"
        && v.outcome == Outcome::Cancelled
        && v.dispatched_ns.is_none()));
    assert_eq!(end.missing_slots, 1);
    assert!(messages.iter().any(|m|matches!(m,WriteMessage::Event(_,kind,data) if kind=="skipped_range"&&data["reason"]=="route_lookup_pending"&&data["count"]==1)));
    assert_replay(&config(2), &messages, "interrupted");
}

#[tokio::test]
async fn utc_jump_changes_the_recorded_segment_without_rewriting_probe_times() {
    let mut config = config(3);
    config.targets.truncate(1);
    let backend = Arc::new(DelayedRoute {
        slow: Duration::ZERO,
        probes: AtomicUsize::new(0),
        active: AtomicUsize::new(0),
    });
    let clock_origin = Instant::now();
    let mut samples_taken = 0;
    let sample_utc = || {
        let base = if samples_taken == 0 {
            1_000_000_000_000
        } else {
            900_000_000_000
        };
        samples_taken += 1;
        Ok(base + elapsed(clock_origin))
    };
    let (sender, receiver) = sync_channel(4096);
    let end = collect_with_utc(
        &config,
        &sender,
        backend,
        std::future::pending(),
        sample_utc,
    )
    .await
    .unwrap();
    drop(sender);
    let saved = messages(receiver);
    let anchors: Vec<ClockAnchor> = saved
        .iter()
        .filter_map(|message| {
            if let WriteMessage::Event(_, kind, data) = message
                && kind == "clock_anchor"
            {
                Some(serde_json::from_value(data.clone()).unwrap())
            } else {
                None
            }
        })
        .collect();
    assert_eq!(anchors.len(), 2);
    assert_eq!(anchors[0].segment_id, 0);
    assert_eq!(anchors[1].segment_id, 1);
    assert_eq!(anchors[1].reason, "wall_clock_discontinuity");
    assert!(anchors[1].utc_unix_ns < anchors[0].utc_unix_ns);
    assert!(anchors[1].monotonic_ns > anchors[0].monotonic_ns);

    let rows = samples(&saved);
    assert_eq!(rows.len(), 3);
    for (index, row) in rows.iter().enumerate() {
        assert_eq!(row.sequence, index as u64);
        assert_eq!(row.scheduled_due_ns, index as u64 * 1_000_000_000);
        assert_eq!(row.segment_id, u64::from(index > 0));
        assert_eq!(row.outcome, Outcome::Reply);
        assert_eq!(row.api_rtt_ms, Some(1.0));
    }
    assert_eq!(end.missing_slots, 0);
    assert_replay(&config, &saved, "completed");
}

struct NativeDelay {
    started: mpsc::SyncSender<()>,
    active: AtomicUsize,
    calls: AtomicUsize,
}
impl ProbeBackend for NativeDelay {
    fn route(&self, target: std::net::IpAddr) -> Result<RouteInfo, collector_windows::NativeError> {
        Ok(route_for(target))
    }
    fn probe(
        &self,
        _: std::net::IpAddr,
        _: &RouteInfo,
        _: u32,
        gate: &LaunchGate,
        deadline: Instant,
    ) -> Result<collector_windows::ProbeReply, collector_windows::NativeError> {
        self.active.fetch_add(1, Ordering::AcqRel);
        let at = gate
            .submit(|| {
                self.calls.fetch_add(1, Ordering::AcqRel);
                self.started.try_send(()).unwrap();
                Instant::now()
            })
            .filter(|at| *at < deadline);
        if at.is_some() {
            std::thread::sleep(Duration::from_millis(180));
        }
        self.active.fetch_sub(1, Ordering::AcqRel);
        Ok(collector_windows::ProbeReply {
            outcome: if at.is_some() {
                Outcome::Reply
            } else {
                Outcome::Cancelled
            },
            rtt_ms: at.map(|_| 2.0),
            code: None,
            send_state: if at.is_some() {
                SendState::ApiSubmitted
            } else {
                SendState::NotAttempted
            },
            api_invoked_at: at,
        })
    }
}
#[tokio::test]
async fn stop_drains_already_submitted_requests_without_relabeling_their_replies() {
    let (started, ready) = mpsc::sync_channel(2);
    let backend = Arc::new(NativeDelay {
        started,
        active: AtomicUsize::new(0),
        calls: AtomicUsize::new(0),
    });
    let signal = async move {
        tokio::task::spawn_blocking(move || {
            ready.recv_timeout(Duration::from_secs(3)).unwrap();
            ready.recv_timeout(Duration::from_secs(3)).unwrap();
        })
        .await
        .unwrap();
        Ok(())
    };
    let (sender, receiver) = sync_channel(4096);
    collect_until(&config(10), &sender, backend.clone(), signal)
        .await
        .unwrap();
    drop(sender);
    let saved = messages(receiver);
    assert_eq!(backend.calls.load(Ordering::Acquire), 2);
    assert_eq!(backend.active.load(Ordering::Acquire), 0);
    assert!(samples(&saved).iter().all(|v| v.outcome == Outcome::Reply));
    assert!(
        saved
            .iter()
            .any(|m| matches!(m, WriteMessage::End(end) if end.stop_reason == "user_stop"))
    );
    assert_replay(&config(10), &saved, "completed");
}

struct StaggeredDrain {
    slow_target: std::net::IpAddr,
    entered: mpsc::SyncSender<()>,
    fast_returning: mpsc::SyncSender<()>,
    release_slow: Mutex<mpsc::Receiver<()>>,
}

impl ProbeBackend for StaggeredDrain {
    fn route(&self, target: std::net::IpAddr) -> Result<RouteInfo, collector_windows::NativeError> {
        Ok(route_for(target))
    }

    fn probe(
        &self,
        target: std::net::IpAddr,
        _: &RouteInfo,
        _: u32,
        gate: &LaunchGate,
        deadline: Instant,
    ) -> Result<collector_windows::ProbeReply, collector_windows::NativeError> {
        let invoked = gate
            .submit(|| {
                let invoked = Instant::now();
                assert!(invoked < deadline);
                self.entered.try_send(()).unwrap();
                if target == self.slow_target {
                    self.release_slow
                        .lock()
                        .unwrap()
                        .recv_timeout(Duration::from_secs(5))
                        .unwrap();
                } else {
                    let wait_until = Instant::now() + Duration::from_secs(3);
                    while !gate.is_closed() {
                        assert!(Instant::now() < wait_until);
                        std::thread::sleep(Duration::from_millis(1));
                    }
                    self.fast_returning.try_send(()).unwrap();
                }
                invoked
            })
            .unwrap();
        Ok(collector_windows::ProbeReply {
            outcome: Outcome::Reply,
            rtt_ms: Some(2.0),
            code: None,
            send_state: SendState::ApiSubmitted,
            api_invoked_at: Some(invoked),
        })
    }
}

#[tokio::test]
async fn saves_ready_reply_while_another_admitted_call_is_still_draining() {
    let config = config(10);
    let (entered, ready) = mpsc::sync_channel(2);
    let (fast_returning, returning) = mpsc::sync_channel(1);
    let (release, release_slow) = mpsc::sync_channel(1);
    let backend = Arc::new(StaggeredDrain {
        slow_target: config.targets[0],
        entered,
        fast_returning,
        release_slow: Mutex::new(release_slow),
    });
    let (sender, receiver) = sync_channel(4096);
    let observer = std::thread::spawn(move || {
        returning.recv_timeout(Duration::from_secs(3)).unwrap();
        let wait_until = Instant::now() + Duration::from_secs(1);
        let mut saved = Vec::new();
        let mut preserved_before_release = false;
        while let Ok(message) =
            receiver.recv_timeout(wait_until.saturating_duration_since(Instant::now()))
        {
            preserved_before_release =
                matches!(&message, WriteMessage::Observation(item) if item.target_id == "t1");
            saved.push(message);
            if preserved_before_release {
                break;
            }
        }
        release.send(()).unwrap();
        saved.extend(receiver);
        (preserved_before_release, saved)
    });
    let stop_signal = async move {
        tokio::task::spawn_blocking(move || {
            ready.recv_timeout(Duration::from_secs(3)).unwrap();
            ready.recv_timeout(Duration::from_secs(3)).unwrap();
        })
        .await
        .unwrap();
        Ok(())
    };
    collect_until(&config, &sender, backend, stop_signal)
        .await
        .unwrap();
    drop(sender);
    let (preserved_before_release, saved) = observer.join().unwrap();
    assert!(
        preserved_before_release,
        "ready reply was delayed until the other call finished"
    );
    assert_eq!(samples(&saved).len(), 2);
    assert_replay(&config, &saved, "completed");
}

struct Prepared {
    entered: mpsc::SyncSender<()>,
    active: AtomicUsize,
    submissions: AtomicUsize,
}
impl ProbeBackend for Prepared {
    fn route(&self, target: std::net::IpAddr) -> Result<RouteInfo, collector_windows::NativeError> {
        Ok(route_for(target))
    }
    fn probe(
        &self,
        _: std::net::IpAddr,
        _: &RouteInfo,
        _: u32,
        gate: &LaunchGate,
        deadline: Instant,
    ) -> Result<collector_windows::ProbeReply, collector_windows::NativeError> {
        self.active.fetch_add(1, Ordering::AcqRel);
        self.entered.try_send(()).unwrap();
        std::thread::sleep(Duration::from_millis(100));
        let result = reply(gate, deadline, Duration::ZERO);
        if result.api_invoked_at.is_some() {
            self.submissions.fetch_add(1, Ordering::AcqRel);
        }
        self.active.fetch_sub(1, Ordering::AcqRel);
        Ok(result)
    }
}
#[tokio::test]
async fn stop_before_submission_and_full_queue_drain_owned_workers() {
    for queue_full in [false, true] {
        let (entered, ready) = mpsc::sync_channel(2);
        let backend = Arc::new(Prepared {
            entered,
            active: AtomicUsize::new(0),
            submissions: AtomicUsize::new(0),
        });
        let (sender, receiver) = sync_channel(if queue_full { 4 } else { 4096 });
        let stop_sender = sender.clone();
        let signal = async move {
            tokio::task::spawn_blocking(move || {
                ready.recv_timeout(Duration::from_secs(3)).unwrap();
                ready.recv_timeout(Duration::from_secs(3)).unwrap();
                if queue_full {
                    while stop_sender
                        .try_send(WriteMessage::Event(
                            0,
                            "synthetic_fill".into(),
                            serde_json::json!({}),
                        ))
                        .is_ok()
                    {}
                }
            })
            .await
            .unwrap();
            Ok(())
        };
        let result = collect_until(&config(5), &sender, backend.clone(), signal).await;
        drop(sender);
        let saved = messages(receiver);
        assert_eq!(backend.active.load(Ordering::Acquire), 0);
        assert_eq!(backend.submissions.load(Ordering::Acquire), 0);
        assert_eq!(result.is_err(), queue_full);
        if !queue_full {
            assert!(
                samples(&saved)
                    .iter()
                    .all(|v| v.outcome == Outcome::Cancelled)
            );
            assert_replay(&config(5), &saved, "completed");
        }
    }
}

struct HeldProbes {
    per_target: [AtomicUsize; 4],
    active: AtomicUsize,
    peak: AtomicUsize,
    released: Mutex<bool>,
    release: Condvar,
}

impl ProbeBackend for HeldProbes {
    fn route(&self, target: std::net::IpAddr) -> Result<RouteInfo, collector_windows::NativeError> {
        Ok(route_for(target))
    }

    fn probe(
        &self,
        target: std::net::IpAddr,
        _: &RouteInfo,
        _: u32,
        gate: &LaunchGate,
        deadline: Instant,
    ) -> Result<collector_windows::ProbeReply, collector_windows::NativeError> {
        let invoked = gate.submit(Instant::now).filter(|at| *at < deadline);
        if invoked.is_some() {
            let std::net::IpAddr::V4(address) = target else {
                unreachable!()
            };
            let target_index = usize::from(address.octets()[3] - 1);
            let active = self.active.fetch_add(1, Ordering::AcqRel) + 1;
            self.peak.fetch_max(active, Ordering::AcqRel);
            assert!(active <= 8);
            assert!(self.per_target[target_index].fetch_add(1, Ordering::AcqRel) < 2);
            let state = self.released.lock().unwrap();
            let (state, _) = self
                .release
                .wait_timeout_while(state, Duration::from_secs(6), |released| !*released)
                .unwrap();
            assert!(*state, "held probe was not released");
            self.per_target[target_index].fetch_sub(1, Ordering::AcqRel);
            self.active.fetch_sub(1, Ordering::AcqRel);
        }
        Ok(collector_windows::ProbeReply {
            outcome: if invoked.is_some() {
                Outcome::Timeout
            } else {
                Outcome::Cancelled
            },
            rtt_ms: None,
            code: None,
            send_state: if invoked.is_some() {
                SendState::ApiSubmitted
            } else {
                SendState::NotAttempted
            },
            api_invoked_at: invoked,
        })
    }
}

#[tokio::test]
async fn four_targets_bound_active_workers_and_record_capacity_skips() {
    let mut config = config(10);
    config.targets.extend([
        "192.0.2.3".parse::<std::net::IpAddr>().unwrap(),
        "192.0.2.4".parse::<std::net::IpAddr>().unwrap(),
    ]);
    let backend = Arc::new(HeldProbes {
        per_target: std::array::from_fn(|_| AtomicUsize::new(0)),
        active: AtomicUsize::new(0),
        peak: AtomicUsize::new(0),
        released: Mutex::new(false),
        release: Condvar::new(),
    });
    let (sender, receiver) = sync_channel(4096);
    let (stop, signal) = tokio::sync::oneshot::channel();
    let held = backend.clone();
    let observer = std::thread::spawn(move || {
        let deadline = Instant::now() + Duration::from_secs(4);
        let mut saved = Vec::new();
        let mut skipped = 0;
        while let Ok(message) =
            receiver.recv_timeout(deadline.saturating_duration_since(Instant::now()))
        {
            if matches!(&message, WriteMessage::Observation(item)
                if item.outcome == Outcome::Skipped && item.reason.as_deref() == Some(WORKER_CAPACITY_REASON))
            {
                skipped += 1;
            }
            saved.push(message);
            if skipped == 4 {
                break;
            }
        }
        let _ = stop.send(());
        *held.released.lock().unwrap() = true;
        held.release.notify_all();
        saved.extend(receiver);
        (skipped, saved)
    });
    collect_until(&config, &sender, backend.clone(), async move {
        signal.await.unwrap();
        Ok(())
    })
    .await
    .unwrap();
    drop(sender);
    let (skipped, saved) = observer.join().unwrap();
    assert_eq!(skipped, 4);
    assert_eq!(backend.peak.load(Ordering::Acquire), 8);
    assert_eq!(backend.active.load(Ordering::Acquire), 0);
    let rows = samples(&saved);
    assert_eq!(
        rows.iter()
            .filter(|item| item.outcome == Outcome::Timeout)
            .count(),
        8
    );
    for index in 0..4 {
        let target_id = format!("t{index}");
        assert_eq!(
            rows.iter()
                .filter(|item| item.target_id == target_id
                    && item.outcome == Outcome::Skipped
                    && item.send_state == SendState::NotAttempted)
                .count(),
            1
        );
    }
    assert_replay(&config, &saved, "completed");
}

struct Denied {
    at_echo: bool,
}
impl ProbeBackend for Denied {
    fn route(&self, target: std::net::IpAddr) -> Result<RouteInfo, collector_windows::NativeError> {
        if !self.at_echo && target == "192.0.2.1".parse::<std::net::IpAddr>().unwrap() {
            Err(collector_windows::NativeError {
                operation: "synthetic_policy_denial",
                code: 5,
                echo_invoked_at: None,
            })
        } else {
            Ok(route_for(target))
        }
    }
    fn probe(
        &self,
        target: std::net::IpAddr,
        _: &RouteInfo,
        _: u32,
        gate: &LaunchGate,
        deadline: Instant,
    ) -> Result<collector_windows::ProbeReply, collector_windows::NativeError> {
        let mut result = reply(gate, deadline, Duration::ZERO);
        if self.at_echo
            && target == "192.0.2.1".parse::<std::net::IpAddr>().unwrap()
            && result.api_invoked_at.is_some()
        {
            result.outcome = Outcome::LocalError;
            result.rtt_ms = None;
            result.code = Some(5);
            result.send_state = SendState::SubmissionFailed;
        }
        Ok(result)
    }
}

struct Changing {
    calls: AtomicUsize,
}
impl ProbeBackend for Changing {
    fn route(&self, target: std::net::IpAddr) -> Result<RouteInfo, collector_windows::NativeError> {
        let mut route = route_for(target);
        if target == "192.0.2.1".parse::<std::net::IpAddr>().unwrap()
            && self.calls.fetch_add(1, Ordering::AcqRel) > 0
        {
            route.interface_luid = 202;
        }
        Ok(route)
    }
    fn probe(
        &self,
        _: std::net::IpAddr,
        _: &RouteInfo,
        _: u32,
        gate: &LaunchGate,
        deadline: Instant,
    ) -> Result<collector_windows::ProbeReply, collector_windows::NativeError> {
        Ok(reply(gate, deadline, Duration::ZERO))
    }
}

#[test]
fn stop_cancels_route_work_queued_before_the_blocking_worker_starts() {
    use std::{future::poll_fn, task::Poll};
    use tokio::sync::oneshot;

    let runtime = tokio::runtime::Builder::new_current_thread()
        .enable_time()
        .max_blocking_threads(1)
        .build()
        .unwrap();
    runtime.block_on(async {
        let (release, wait) = mpsc::sync_channel(1);
        let (entered, started) = oneshot::channel();
        let holder = tokio::task::spawn_blocking(move || {
            entered.send(()).unwrap();
            wait.recv_timeout(Duration::from_secs(5)).unwrap();
        });
        started.await.unwrap();

        let mut config = config(10);
        config.targets.truncate(1);
        config.interval_ms = 60_000;
        let backend = Arc::new(Changing {
            calls: AtomicUsize::new(0),
        });
        let (sender, receiver) = sync_channel(4096);
        let (stop, signal) = oneshot::channel();
        let mut collect = Box::pin(collect_until(
            &config,
            &sender,
            backend.clone(),
            async move {
                signal.await.unwrap();
                Ok(())
            },
        ));

        // Once the first wake produces the clock anchor, the due route worker is queued.
        let initial = tokio::time::timeout(
            Duration::from_secs(2),
            poll_fn(|cx| {
                assert!(collect.as_mut().poll(cx).is_pending());
                match receiver.try_recv() {
                    Ok(message) => Poll::Ready(message),
                    Err(mpsc::TryRecvError::Empty) => Poll::Pending,
                    Err(error) => panic!("{error}"),
                }
            }),
        )
        .await
        .unwrap();
        assert!(matches!(&initial, WriteMessage::Event(_, kind, _) if kind == "clock_anchor"));
        stop.send(()).unwrap();
        // Let the coordinator process stop while the blocking worker is still occupied.
        poll_fn(|cx| {
            assert!(collect.as_mut().poll(cx).is_pending());
            Poll::Ready(())
        })
        .await;
        release.send(()).unwrap();
        let end = tokio::time::timeout(Duration::from_secs(2), collect)
            .await
            .unwrap()
            .unwrap();
        holder.await.unwrap();
        assert_eq!(backend.calls.load(Ordering::Acquire), 0);
        assert_eq!(end.missing_slots, 0);
        drop(sender);
        let saved: Vec<_> = std::iter::once(initial).chain(receiver).collect();
        let rows = samples(&saved);
        assert_eq!(rows.len(), 1);
        assert_eq!(rows[0].outcome, Outcome::Cancelled);
        assert_eq!(rows[0].send_state, SendState::NotAttempted);
        assert_replay(&config, &saved, "completed");
    });
}

#[tokio::test]
async fn reused_index_new_luid_changes_only_its_destination_epoch() {
    let (sender, receiver) = sync_channel(4096);
    collect_until(
        &config(2),
        &sender,
        Arc::new(Changing {
            calls: AtomicUsize::new(0),
        }),
        std::future::pending(),
    )
    .await
    .unwrap();
    drop(sender);
    let saved = messages(receiver);
    let mut epochs: Vec<_> = samples(&saved)
        .iter()
        .filter(|v| v.target_id == "t0")
        .map(|v| (v.sequence, v.route_epoch))
        .collect();
    epochs.sort();
    assert_eq!(epochs, vec![(0, 1), (1, 2)]);
    assert!(
        samples(&saved)
            .iter()
            .filter(|v| v.target_id == "t1")
            .all(|v| v.route_epoch == 1)
    );
    assert_replay(&config(2), &saved, "completed");
}

struct TimeoutBackend;
impl ProbeBackend for TimeoutBackend {
    fn route(&self, target: std::net::IpAddr) -> Result<RouteInfo, collector_windows::NativeError> {
        Ok(route_for(target))
    }
    fn probe(
        &self,
        target: std::net::IpAddr,
        _: &RouteInfo,
        _: u32,
        gate: &LaunchGate,
        deadline: Instant,
    ) -> Result<collector_windows::ProbeReply, collector_windows::NativeError> {
        let slow = target == "192.0.2.1".parse::<std::net::IpAddr>().unwrap();
        let mut result = reply(
            gate,
            deadline,
            if slow {
                Duration::from_secs(2)
            } else {
                Duration::ZERO
            },
        );
        if slow && result.api_invoked_at.is_some() {
            result.outcome = Outcome::Timeout;
            result.rtt_ms = None;
            result.code = Some(11010);
        }
        Ok(result)
    }
}
#[tokio::test]
async fn independent_timeout_target_does_not_delay_fast_target() {
    let (sender, receiver) = sync_channel(4096);
    collect_until(
        &config(3),
        &sender,
        Arc::new(TimeoutBackend),
        std::future::pending(),
    )
    .await
    .unwrap();
    drop(sender);
    let saved = messages(receiver);
    let items = samples(&saved);
    assert_eq!(
        items
            .iter()
            .filter(|v| v.target_id == "t1" && v.outcome == Outcome::Reply)
            .count(),
        3
    );
    assert!(
        items.iter().any(|v| v.target_id == "t0"
            && v.outcome == Outcome::Timeout
            && v.api_rtt_ms.is_none())
    );
    assert_replay(&config(3), &saved, "completed");
}

#[tokio::test]
async fn disconnected_writer_still_drains_prepared_workers() {
    let (entered, ready) = mpsc::sync_channel(2);
    let backend = Arc::new(Prepared {
        entered,
        active: AtomicUsize::new(0),
        submissions: AtomicUsize::new(0),
    });
    let (sender, receiver) = sync_channel(4096);
    let signal = async move {
        tokio::task::spawn_blocking(move || {
            ready.recv_timeout(Duration::from_secs(3)).unwrap();
            ready.recv_timeout(Duration::from_secs(3)).unwrap();
            drop(receiver);
        })
        .await
        .unwrap();
        Ok(())
    };
    assert!(
        collect_until(&config(5), &sender, backend.clone(), signal)
            .await
            .is_err()
    );
    assert_eq!(backend.active.load(Ordering::Acquire), 0);
    assert_eq!(backend.submissions.load(Ordering::Acquire), 0);
}

struct FailedAfterEcho {
    active: AtomicUsize,
    ready: std::sync::Mutex<mpsc::Receiver<()>>,
    started: mpsc::SyncSender<()>,
}
impl ProbeBackend for FailedAfterEcho {
    fn route(&self, target: std::net::IpAddr) -> Result<RouteInfo, collector_windows::NativeError> {
        Ok(route_for(target))
    }
    fn probe(
        &self,
        target: std::net::IpAddr,
        _: &RouteInfo,
        _: u32,
        gate: &LaunchGate,
        deadline: Instant,
    ) -> Result<collector_windows::ProbeReply, collector_windows::NativeError> {
        if target == "192.0.2.1".parse::<std::net::IpAddr>().unwrap() {
            self.ready
                .lock()
                .unwrap()
                .recv_timeout(Duration::from_secs(3))
                .unwrap();
            let at = gate.submit(Instant::now);
            Err(collector_windows::NativeError {
                operation: "synthetic_wait_failed_after_echo",
                code: 6,
                echo_invoked_at: at,
            })
        } else {
            self.active.fetch_add(1, Ordering::AcqRel);
            let at = gate.submit(|| {
                self.started.send(()).unwrap();
                Instant::now()
            });
            std::thread::sleep(Duration::from_millis(150));
            self.active.fetch_sub(1, Ordering::AcqRel);
            let mut result = reply(gate, deadline, Duration::ZERO);
            // A request admitted before stop keeps its measured outcome.
            result.api_invoked_at = at;
            result.outcome = Outcome::Reply;
            result.rtt_ms = Some(1.0);
            result.send_state = SendState::ApiSubmitted;
            Ok(result)
        }
    }
}
#[tokio::test]
async fn exceptional_failure_preserves_known_submission_and_drains_other_request() {
    let (started, ready) = mpsc::sync_channel(1);
    let backend = Arc::new(FailedAfterEcho {
        active: AtomicUsize::new(0),
        ready: std::sync::Mutex::new(ready),
        started,
    });
    let (sender, receiver) = sync_channel(4096);
    assert!(
        collect_until(&config(5), &sender, backend.clone(), std::future::pending())
            .await
            .is_err()
    );
    drop(sender);
    let saved = messages(receiver);
    assert_eq!(backend.active.load(Ordering::Acquire), 0);
    assert!(samples(&saved).iter().any(|v| v.target_id == "t0"
        && v.outcome == Outcome::LocalError
        && v.send_state == SendState::ApiSubmitted
        && v.dispatched_ns.is_some()));
    assert!(
        samples(&saved)
            .iter()
            .any(|v| v.target_id == "t1" && v.outcome == Outcome::Reply)
    );
    assert_replay(&config(5), &saved, "interrupted");
}
#[tokio::test]
async fn route_and_echo_denials_keep_distinct_evidence_while_the_other_target_continues() {
    for (at_echo, outcome, state) in [
        (false, Outcome::TargetUnavailable, SendState::NotAttempted),
        (true, Outcome::LocalError, SendState::SubmissionFailed),
    ] {
        let (sender, receiver) = sync_channel(4096);
        collect_until(
            &config(2),
            &sender,
            Arc::new(Denied { at_echo }),
            std::future::pending(),
        )
        .await
        .unwrap();
        drop(sender);
        let saved = messages(receiver);
        let samples = samples(&saved);
        assert_eq!(
            samples
                .iter()
                .filter(|v| v.target_id == "t0"
                    && v.outcome == outcome
                    && v.send_state == state
                    && v.native_error == Some(5)
                    && v.dispatched_ns.is_some() == at_echo)
                .count(),
            2
        );
        assert_eq!(
            samples
                .iter()
                .filter(|v| v.target_id == "t1" && v.outcome == Outcome::Reply)
                .count(),
            2
        );
        assert_replay(&config(2), &saved, "completed");
    }
}

// A test-only in-memory JSON export assembles actual coordinator messages. It
// verifies accounting/timing/path contracts with the real strict replay loader.
fn assert_replay(config: &MonitorConfig, messages: &[WriteMessage], state: &str) {
    let observations: Vec<_> = messages
        .iter()
        .filter_map(|m| {
            if let WriteMessage::Observation(v) = m {
                Some(v)
            } else {
                None
            }
        })
        .collect();
    let mut events: Vec<_> = messages
        .iter()
        .filter_map(|m| match m {
            WriteMessage::Event(ns, kind, data) => {
                Some(serde_json::json!({"monotonic_ns":ns,"kind":kind,"data":data}))
            }
            WriteMessage::End(end) => Some(
                serde_json::json!({"monotonic_ns":end.actual_end_ns,"kind":"session_end","data":end}),
            ),
            _ => None,
        })
        .collect();
    events.sort_by_key(|e| e["monotonic_ns"].as_u64().unwrap());
    let value = serde_json::json!({"redacted":false,"state":state,"header":SessionHeader{schema_version:1,session_id:"synthetic-coordinator".into(),provenance:Provenance::Synthetic,collector_version:"test".into(),platform:"synthetic".into(),config:config.clone()},"observations":observations,"events":events});
    let bytes = serde_json::to_vec(&value).unwrap();
    diagnostic_model::recording::Recording::from_reader(bytes.as_slice()).unwrap();
}

struct PanicRoute {
    entered: mpsc::SyncSender<()>,
    ready: std::sync::Mutex<mpsc::Receiver<()>>,
    active: AtomicUsize,
    probes: AtomicUsize,
}
impl ProbeBackend for PanicRoute {
    fn route(&self, target: std::net::IpAddr) -> Result<RouteInfo, collector_windows::NativeError> {
        if target == "192.0.2.1".parse::<std::net::IpAddr>().unwrap() {
            self.ready
                .lock()
                .unwrap()
                .recv_timeout(Duration::from_secs(3))
                .unwrap();
            panic!("synthetic route worker panic");
        }
        Ok(route_for(target))
    }
    fn probe(
        &self,
        _: std::net::IpAddr,
        _: &RouteInfo,
        _: u32,
        gate: &LaunchGate,
        deadline: Instant,
    ) -> Result<collector_windows::ProbeReply, collector_windows::NativeError> {
        self.active.fetch_add(1, Ordering::AcqRel);
        self.probes.fetch_add(1, Ordering::AcqRel);
        // Hold prepared work until the coordinator observes the other worker's
        // panic and closes admission. A sleep cannot establish that ordering.
        self.entered.try_send(()).unwrap();
        let watchdog = Instant::now() + Duration::from_secs(3);
        while !gate.is_closed() {
            assert!(Instant::now() < watchdog, "panic did not close admission");
            std::thread::yield_now();
        }
        let result = reply(gate, deadline, Duration::ZERO);
        self.active.fetch_sub(1, Ordering::AcqRel);
        Ok(result)
    }
}
#[tokio::test]
async fn worker_panic_drains_other_workers_and_never_claims_complete_coverage() {
    let (entered, ready) = mpsc::sync_channel(1);
    let backend = Arc::new(PanicRoute {
        entered,
        ready: std::sync::Mutex::new(ready),
        active: AtomicUsize::new(0),
        probes: AtomicUsize::new(0),
    });
    let (sender, receiver) = sync_channel(4096);
    assert!(
        collect_until(&config(5), &sender, backend.clone(), std::future::pending())
            .await
            .is_err()
    );
    drop(sender);
    let saved = messages(receiver);
    assert_eq!(backend.active.load(Ordering::Acquire), 0);
    assert!(backend.probes.load(Ordering::Acquire) >= 1);
    let observed = samples(&saved);
    assert!(!observed.is_empty());
    assert!(observed.iter().all(|v| v.target_id == "t1"
        && v.outcome == Outcome::Cancelled
        && v.send_state == SendState::NotAttempted
        && v.dispatched_ns.is_none()));
    assert!(!saved.iter().any(|m| matches!(m, WriteMessage::End(_))));
    assert_replay(&config(5), &saved, "interrupted");
}
