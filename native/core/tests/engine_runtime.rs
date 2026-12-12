use pipex_core::engine_runtime::{Config, Engine, Error};
use pipex_core::{operation_runtime, worker_pool};
use std::time::{Duration, Instant};

const GRACE: Duration = Duration::from_secs(5);

fn config() -> Config {
    Config {
        max_operations: 2,
        max_input: 8,
        max_output: 8,
        timeout_ms: 0,
        worker_threads: 1,
        worker_queue: 1,
        worker_input_budget: 16,
    }
}

fn echo(input: Vec<u8>, _: &worker_pool::Context) -> Result<Vec<u8>, worker_pool::Error> {
    Ok(input)
}

fn cooperative(_: Vec<u8>, context: &worker_pool::Context) -> Result<Vec<u8>, worker_pool::Error> {
    loop {
        context.check()?;
        std::thread::yield_now();
    }
}

fn wait_active(engine: &Engine) {
    let start = Instant::now();
    while engine.worker_counts().0 == 0 {
        assert!(start.elapsed() < GRACE);
        std::thread::yield_now();
    }
}

#[test]
fn engine_enforces_external_input_and_worker_output() {
    let mut engine = Engine::new(Config {
        max_output: 1,
        ..config()
    })
    .unwrap();
    assert!(matches!(
        engine.submit(vec![0; 9], echo),
        Err(Error::InputLimit)
    ));
    assert_eq!(engine.active_operations(), 0);
    let request = engine.submit(vec![1, 2], echo).unwrap();
    assert_eq!(
        request.wait(),
        Err(Error::Worker(worker_pool::Error::OutputBudget))
    );
    assert_eq!(engine.active_operations(), 0);
    let request = engine.submit(vec![3], echo).unwrap();
    assert_eq!(request.wait(), Ok(vec![3]));
    engine.shutdown(false, GRACE).unwrap();
}

#[test]
fn dropping_request_does_not_release_queued_or_running_lease() {
    let mut engine = Engine::new(Config {
        max_operations: 1,
        ..config()
    })
    .unwrap();
    let request = engine.submit(vec![], cooperative).unwrap();
    wait_active(&engine);
    drop(request);
    assert_eq!(engine.active_operations(), 1);
    assert!(matches!(
        engine.submit(vec![], echo),
        Err(Error::Operation(operation_runtime::Error::Capacity))
    ));
    engine.shutdown(true, GRACE).unwrap();
    assert_eq!(engine.active_operations(), 0);
}

#[test]
fn cancel_and_wait_release_capacity_only_on_settlement() {
    let mut engine = Engine::new(config()).unwrap();
    let active = engine.submit(vec![], cooperative).unwrap();
    wait_active(&engine);
    let queued = engine.submit(vec![4], echo).unwrap();
    assert_ne!(active.id(), queued.id());
    assert_eq!(engine.active_operations(), 2);
    queued.cancel();
    assert_eq!(engine.active_operations(), 2);
    active.cancel();
    assert_eq!(
        active.wait(),
        Err(Error::Worker(worker_pool::Error::Aborted))
    );
    assert_eq!(
        queued.wait(),
        Err(Error::Worker(worker_pool::Error::Aborted))
    );
    assert_eq!(engine.active_operations(), 0);
    engine.shutdown(false, GRACE).unwrap();
}

#[test]
fn rejected_worker_admission_releases_operation_lease() {
    let mut engine = Engine::new(Config {
        worker_input_budget: 0,
        ..config()
    })
    .unwrap();
    assert!(matches!(
        engine.submit(vec![1], echo),
        Err(Error::Worker(worker_pool::Error::InputBudget))
    ));
    assert_eq!(engine.active_operations(), 0);
    engine.shutdown(false, GRACE).unwrap();
}

#[test]
fn force_shutdown_releases_both_pending_and_active_work() {
    let mut engine = Engine::new(config()).unwrap();
    let active = engine.submit(vec![], cooperative).unwrap();
    wait_active(&engine);
    let pending = engine.submit(vec![1], echo).unwrap();
    engine.shutdown(true, GRACE).unwrap();
    assert_eq!(
        active.wait(),
        Err(Error::Worker(worker_pool::Error::Aborted))
    );
    assert_eq!(
        pending.wait(),
        Err(Error::Worker(worker_pool::Error::Aborted))
    );
    assert_eq!(engine.active_operations(), 0);
    assert_eq!(engine.worker_counts(), (0, 0, 0));
}
