//! Cooperative submission barrier. Pending native requests keep their owners.
use crate::scheduler::LaunchBudget;
use std::{
    sync::{
        Mutex, RwLock,
        atomic::{AtomicBool, Ordering},
    },
    time::Instant,
};

#[derive(Debug, PartialEq)]
pub enum EchoAdmission<T> {
    Invoked(T),
    Cancelled,
    RateLimited,
}

pub struct LaunchGate {
    closed: AtomicBool,
    active: RwLock<()>,
    budget: Mutex<LaunchBudget>,
    origin: Instant,
}
impl Default for LaunchGate {
    fn default() -> Self {
        Self {
            closed: AtomicBool::new(false),
            active: RwLock::new(()),
            budget: Mutex::new(LaunchBudget::default()),
            origin: Instant::now(),
        }
    }
}
impl LaunchGate {
    /// Operations may run concurrently. Keep only API invocation/error capture
    /// inside this section; asynchronous completion waits belong outside it.
    pub fn submit<T>(&self, operation: impl FnOnce() -> T) -> Option<T> {
        if self.closed.load(Ordering::Acquire) {
            return None;
        }
        let _guard = self.active.read().ok()?;
        if self.closed.load(Ordering::Acquire) {
            None
        } else {
            Some(operation())
        }
    }

    /// Check time and rate at the point where the caller can invoke the echo API.
    /// The budget lock is released before invoking the native call.
    pub fn submit_echo<T>(
        &self,
        deadline: Option<Instant>,
        operation: impl FnOnce(Instant) -> T,
    ) -> EchoAdmission<T> {
        self.submit_echo_with_clock(deadline, Instant::now, operation)
    }

    fn submit_echo_with_clock<T>(
        &self,
        deadline: Option<Instant>,
        clock: impl FnOnce() -> Instant,
        operation: impl FnOnce(Instant) -> T,
    ) -> EchoAdmission<T> {
        self.submit(|| {
            let mut budget = self
                .budget
                .lock()
                .unwrap_or_else(|error| error.into_inner());
            let now = clock();
            if self.is_closed() || deadline.is_some_and(|end| now >= end) {
                return EchoAdmission::Cancelled;
            }
            let elapsed = now.saturating_duration_since(self.origin).as_nanos();
            if !budget.take(elapsed.min(u64::MAX as u128) as u64) {
                return EchoAdmission::RateLimited;
            }
            drop(budget);
            EchoAdmission::Invoked(operation(now))
        })
        .unwrap_or(EchoAdmission::Cancelled)
    }
    /// Reject new submissions while the caller drains its owned workers.
    pub fn close_admission(&self) {
        self.closed.store(true, Ordering::Release);
    }

    /// Reject new operations first, then wait for admitted calls to return.
    /// This cannot interrupt a native call already inside its submission section.
    pub fn close(&self) {
        self.close_admission();
        drop(
            self.active
                .write()
                .unwrap_or_else(|error| error.into_inner()),
        );
    }
    pub fn is_closed(&self) -> bool {
        self.closed.load(Ordering::Acquire)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::{
        sync::{Arc, mpsc},
        time::Duration,
    };
    #[test]
    fn close_rejects_queued_work_and_drains_concurrent_admitted_calls() {
        let gate = Arc::new(LaunchGate::default());
        let (entered, ready) = mpsc::channel();
        let mut releases = Vec::new();
        let mut workers = Vec::new();
        for _ in 0..2 {
            let gate = gate.clone();
            let entered = entered.clone();
            let (release, wait) = mpsc::channel();
            releases.push(release);
            workers.push(std::thread::spawn(move || {
                gate.submit_echo(None, |_| {
                    entered.send(()).unwrap();
                    wait.recv_timeout(Duration::from_secs(3)).unwrap();
                })
            }));
        }
        ready.recv_timeout(Duration::from_secs(3)).unwrap();
        ready.recv_timeout(Duration::from_secs(3)).unwrap(); // no serial coupling
        let (closed, ack) = mpsc::channel();
        let stop_gate = gate.clone();
        let stopper = std::thread::spawn(move || {
            stop_gate.close();
            closed.send(()).unwrap();
        });
        let deadline = std::time::Instant::now() + Duration::from_secs(3);
        while !gate.is_closed() {
            assert!(std::time::Instant::now() < deadline);
            std::thread::yield_now();
        }
        assert!(ack.try_recv().is_err());
        assert!(
            gate.submit(|| panic!("closed gate invoked operation"))
                .is_none()
        );
        for release in releases {
            release.send(()).unwrap();
        }
        for worker in workers {
            assert_eq!(worker.join().unwrap(), EchoAdmission::Invoked(()));
        }
        stopper.join().unwrap();
        ack.recv_timeout(Duration::from_secs(3)).unwrap();
        assert!(gate.submit(|| ()).is_none());
    }
    #[test]
    fn fresh_gate_allows_work_and_close_is_idempotent() {
        let gate = LaunchGate::default();
        assert_eq!(gate.submit(|| 42), Some(42));
        gate.close();
        gate.close();
        assert!(gate.submit(|| 0).is_none());
    }

    #[test]
    fn echo_credit_is_charged_at_admission_and_expired_work_spends_none() {
        let gate = LaunchGate::default();
        let now = gate.origin;
        let refuse = |_| panic!("unexpected echo invocation");
        assert_eq!(
            gate.submit_echo_with_clock(Some(now), || now, refuse),
            EchoAdmission::<Instant>::Cancelled
        );
        for _ in 0..4 {
            assert_eq!(
                gate.submit_echo_with_clock(None, || now, |started| started),
                EchoAdmission::Invoked(now)
            );
        }
        let refill = now + Duration::from_millis(250);
        assert_eq!(
            gate.submit_echo_with_clock(None, || refill - Duration::from_nanos(1), refuse),
            EchoAdmission::RateLimited
        );
        assert_eq!(
            gate.submit_echo_with_clock(None, || refill, |started| started),
            EchoAdmission::Invoked(refill)
        );
        gate.close();
        assert_eq!(
            gate.submit_echo_with_clock(None, || panic!("clock read after close"), refuse),
            EchoAdmission::Cancelled
        );
    }
}
