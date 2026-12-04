//! Cooperative submission barrier. Pending native requests keep their owners.
use std::sync::{
    RwLock,
    atomic::{AtomicBool, Ordering},
};

#[derive(Default)]
pub struct LaunchGate {
    closed: AtomicBool,
    active: RwLock<()>,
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
    /// Reject new operations first, then wait for admitted calls to return.
    /// This cannot interrupt a native call already inside its submission section.
    pub fn close(&self) {
        self.closed.store(true, Ordering::Release);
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
                gate.submit(|| {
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
            assert!(worker.join().unwrap().is_some());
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
}
