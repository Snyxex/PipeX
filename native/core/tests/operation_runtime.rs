use pipex_core::operation_runtime::{Error, Manager};
use std::sync::{Arc, Barrier};
use std::time::{Duration, Instant};

#[test]
fn capacity_is_shared_and_released_by_drop() {
    let manager = Manager::new(1).unwrap();
    let clone = manager.clone();
    let operation = manager.start(0).unwrap();
    assert_eq!(clone.active(), 1);
    assert!(matches!(clone.start(0), Err(Error::Capacity)));
    let id = operation.id().unwrap();
    drop(operation);
    assert_eq!(manager.active(), 0);
    assert_ne!(manager.start(0).unwrap().id().unwrap(), id);
}

#[test]
fn finished_caller_does_not_release_pending_work() {
    let manager = Manager::new(1).unwrap();
    let mut operation = manager.start(0).unwrap();
    let first = operation.track().unwrap();
    let second = operation.track().unwrap();
    assert_eq!(first.id(), second.id());
    operation.finish();
    operation.finish();
    assert!(matches!(operation.track(), Err(Error::Finished)));
    assert_eq!(manager.active(), 1);
    drop(first);
    assert_eq!(manager.active(), 1);
    drop(second);
    assert_eq!(manager.active(), 0);
}

#[test]
fn cancellation_propagates_but_capacity_stays_reserved() {
    let manager = Manager::new(1).unwrap();
    let mut operation = manager.start(0).unwrap();
    let work = operation.track().unwrap();
    let token = operation.token().unwrap();
    token.cancel();
    assert_eq!(work.token().check(), Err(Error::Aborted));
    assert!(matches!(operation.track(), Err(Error::Aborted)));
    operation.finish();
    assert!(matches!(manager.start(0), Err(Error::Capacity)));
    drop(work);
    assert_eq!(manager.active(), 0);
    assert_eq!(token.check(), Err(Error::Aborted));
}

#[test]
fn deadline_is_monotonic_and_zero_disables_it() {
    let manager = Manager::new(2).unwrap();
    let unlimited = manager.start(0).unwrap();
    assert_eq!(unlimited.token().unwrap().deadline(), None);
    let operation = manager.start(1).unwrap();
    let token = operation.token().unwrap();
    let deadline = token.deadline().unwrap();
    let start = Instant::now();
    while Instant::now() < deadline {
        assert!(start.elapsed() < Duration::from_secs(5));
        std::thread::yield_now();
    }
    assert_eq!(token.check(), Err(Error::Timeout));
    assert!(matches!(operation.track(), Err(Error::Timeout)));
    assert_eq!(manager.active(), 2);
}

#[test]
fn concurrent_admission_never_exceeds_capacity() {
    let manager = Manager::new(2).unwrap();
    let start = Arc::new(Barrier::new(9));
    let admitted = Arc::new(Barrier::new(9));
    let release = Arc::new(Barrier::new(9));
    let mut threads = Vec::new();
    for _ in 0..8 {
        let manager = manager.clone();
        let start = start.clone();
        let admitted = admitted.clone();
        let release = release.clone();
        threads.push(std::thread::spawn(move || {
            start.wait();
            let operation = manager.start(0);
            admitted.wait();
            release.wait();
            operation.is_ok()
        }));
    }
    start.wait();
    admitted.wait();
    let active = manager.active();
    release.wait();
    let accepted = threads
        .into_iter()
        .map(|t| t.join().unwrap())
        .filter(|v| *v)
        .count();
    assert_eq!(active, 2);
    assert_eq!(accepted, 2);
    assert_eq!(manager.active(), 0);
}

#[test]
fn rejects_invalid_configuration() {
    assert!(matches!(Manager::new(0), Err(Error::Configuration)));
    let manager = Manager::new(1).unwrap();
    assert!(matches!(
        manager.start(0x8000_0000),
        Err(Error::Configuration)
    ));
    assert_eq!(manager.active(), 0);
}
