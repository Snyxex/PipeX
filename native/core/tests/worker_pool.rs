use pipex_core::worker_pool::{Context, Error, Pool};
use pipex_core::worker_scheduler;
use std::time::{Duration, Instant};

const GRACE: Duration = Duration::from_secs(5);

fn echo(input: Vec<u8>, _: &Context) -> Result<Vec<u8>, Error> {
    Ok(input)
}

fn cooperative(_: Vec<u8>, context: &Context) -> Result<Vec<u8>, Error> {
    loop {
        context.check()?;
        std::thread::yield_now();
    }
}

fn wait_until_active(pool: &Pool) {
    let start = Instant::now();
    while pool.counts().0 == 0 {
        assert!(start.elapsed() < GRACE, "worker did not dispatch");
        std::thread::yield_now();
    }
}

#[test]
fn executes_jobs_and_drains() {
    let mut pool = Pool::new(2, 4, 1024).unwrap();
    let first = pool.submit(vec![1, 2], 2, None, echo).unwrap();
    let second = pool.submit(vec![3], 1, None, echo).unwrap();
    assert_ne!(first.id(), second.id());
    pool.shutdown(false, GRACE).unwrap();
    assert_eq!(first.wait(), Ok(vec![1, 2]));
    assert_eq!(second.wait(), Ok(vec![3]));
    assert_eq!(pool.counts(), (0, 0, 0));
    assert!(matches!(
        pool.submit(vec![], 0, None, echo),
        Err(Error::Admission(worker_scheduler::Error::Closed))
    ));
}

#[test]
fn bounded_admission_counts_active_input_capacity() {
    let mut pool = Pool::new(1, 1, 16).unwrap();
    let mut input = Vec::with_capacity(16);
    input.push(1);
    let active = pool.submit(input, 0, None, cooperative).unwrap();
    wait_until_active(&pool);
    assert!(matches!(
        pool.submit(vec![2], 1, None, echo),
        Err(Error::InputBudget)
    ));
    let queued = pool.submit(vec![], 0, None, echo).unwrap();
    assert!(matches!(
        pool.submit(vec![], 0, None, echo),
        Err(Error::Admission(worker_scheduler::Error::QueueFull))
    ));
    active.cancel();
    assert_eq!(active.wait(), Err(Error::Aborted));
    assert_eq!(queued.wait(), Ok(vec![]));
    pool.shutdown(false, GRACE).unwrap();
    assert_eq!(pool.counts(), (0, 0, 0));
}

#[test]
fn expired_and_cancelled_queued_jobs_do_not_execute() {
    fn forbidden(_: Vec<u8>, _: &Context) -> Result<Vec<u8>, Error> {
        panic!("cancelled job must not execute")
    }
    let mut pool = Pool::new(1, 2, 16).unwrap();
    let active = pool.submit(vec![], 0, None, cooperative).unwrap();
    wait_until_active(&pool);
    let expired = pool
        .submit(vec![], 0, Some(Instant::now()), forbidden)
        .unwrap();
    let cancelled = pool.submit(vec![], 0, None, forbidden).unwrap();
    cancelled.cancel();
    active.cancel();
    assert_eq!(active.wait(), Err(Error::Aborted));
    assert_eq!(expired.wait(), Err(Error::Timeout));
    assert_eq!(cancelled.wait(), Err(Error::Aborted));
    pool.shutdown(false, GRACE).unwrap();
}

#[test]
fn panic_and_oversized_results_release_slots() {
    fn panic_task(_: Vec<u8>, _: &Context) -> Result<Vec<u8>, Error> {
        panic!("synthetic test panic")
    }
    let mut pool = Pool::new(1, 2, 16).unwrap();
    let panicked = pool.submit(vec![], 0, None, panic_task).unwrap();
    assert_eq!(panicked.wait(), Err(Error::Panic));
    let oversized = pool.submit(vec![1, 2], 1, None, echo).unwrap();
    assert_eq!(oversized.wait(), Err(Error::OutputBudget));
    let good = pool.submit(vec![3], 1, None, echo).unwrap();
    assert_eq!(good.wait(), Ok(vec![3]));
    pool.shutdown(false, GRACE).unwrap();
}

#[test]
fn force_shutdown_settles_pending_and_active_jobs() {
    let mut pool = Pool::new(1, 2, 16).unwrap();
    let active = pool.submit(vec![1], 0, None, cooperative).unwrap();
    wait_until_active(&pool);
    let pending = pool.submit(vec![2], 1, None, echo).unwrap();
    pool.shutdown(true, GRACE).unwrap();
    assert_eq!(active.wait(), Err(Error::Aborted));
    assert_eq!(pending.wait(), Err(Error::Aborted));
    assert_eq!(pool.counts(), (0, 0, 0));
}

#[test]
fn zero_grace_requests_stop_and_allows_later_join() {
    let mut pool = Pool::new(1, 1, 16).unwrap();
    let active = pool.submit(vec![], 0, None, cooperative).unwrap();
    wait_until_active(&pool);
    assert_eq!(pool.shutdown(false, Duration::ZERO), Err(Error::Timeout));
    assert_eq!(active.wait(), Err(Error::Aborted));
    pool.shutdown(true, GRACE).unwrap();
}
