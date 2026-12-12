use pipex_core::worker_scheduler::{Error, Scheduler, State};

#[test]
fn bounds_and_fifo_dispatch() {
    let mut scheduler = Scheduler::new(2, 1).unwrap();
    for job in 0..3 {
        scheduler.submit(job).unwrap();
    }
    assert_eq!(scheduler.submit(3), Err((Error::QueueFull, 3)));
    assert_eq!(scheduler.dispatch(), Some(0));
    assert_eq!(scheduler.dispatch(), Some(1));
    assert_eq!(scheduler.dispatch(), None);
    assert_eq!(scheduler.counts(), (2, 1));
    assert!(scheduler.complete());
    scheduler.submit(3).unwrap();
    assert_eq!(scheduler.dispatch(), Some(2));
    assert_eq!(scheduler.counts(), (2, 1));
}

#[test]
fn drain_rejects_new_jobs_and_finishes_accepted_jobs() {
    let mut scheduler = Scheduler::new(1, 2).unwrap();
    scheduler.submit(1).unwrap();
    scheduler.submit(2).unwrap();
    assert_eq!(scheduler.dispatch(), Some(1));
    scheduler.drain();
    assert_eq!(scheduler.state(), State::Draining);
    assert_eq!(scheduler.submit(3), Err((Error::Closed, 3)));
    assert!(scheduler.complete());
    assert_eq!(scheduler.dispatch(), Some(2));
    assert!(scheduler.complete());
    assert_eq!(scheduler.state(), State::Closed);
    assert!(!scheduler.complete());
    assert_eq!(scheduler.dispatch(), None);
}

#[test]
fn stop_returns_pending_jobs_but_waits_for_active_work() {
    let mut scheduler = Scheduler::new(1, 2).unwrap();
    for job in 1..=3 {
        scheduler.submit(job).unwrap();
    }
    assert_eq!(scheduler.dispatch(), Some(1));
    assert_eq!(scheduler.stop().into_iter().collect::<Vec<_>>(), vec![2, 3]);
    assert_eq!(scheduler.state(), State::Draining);
    assert_eq!(scheduler.counts(), (1, 0));
    assert_eq!(scheduler.dispatch(), None);
    assert_eq!(scheduler.submit(4), Err((Error::Closed, 4)));
    assert!(scheduler.complete());
    assert_eq!(scheduler.state(), State::Closed);
    assert!(scheduler.stop().is_empty());
    assert_eq!(scheduler.state(), State::Closed);
}

#[test]
fn pending_cancellation_preserves_fifo_and_releases_capacity() {
    let mut scheduler = Scheduler::new(1, 2).unwrap();
    for job in 1..=3 {
        scheduler.submit(job).unwrap();
    }
    assert_eq!(scheduler.cancel_pending(|job| *job == 2), Some(2));
    scheduler.submit(4).unwrap();
    assert_eq!(scheduler.dispatch(), Some(1));
    assert!(scheduler.complete());
    assert_eq!(scheduler.dispatch(), Some(3));
    assert!(scheduler.complete());
    assert_eq!(scheduler.dispatch(), Some(4));
    assert!(scheduler.complete());
    scheduler.drain();
    assert_eq!(scheduler.state(), State::Closed);
}

#[test]
fn cancelling_last_pending_job_closes_draining_scheduler() {
    let mut scheduler = Scheduler::new(1, 1).unwrap();
    scheduler.submit(1).unwrap();
    scheduler.drain();
    assert_eq!(scheduler.cancel_pending(|_| true), Some(1));
    assert_eq!(scheduler.state(), State::Closed);
}

#[test]
fn configuration_matches_reference_limits() {
    for (threads, queue) in [(0, 1), (129, 1), (1, 0), (1, 100_001)] {
        assert!(matches!(
            Scheduler::<u8>::new(threads, queue),
            Err(Error::Configuration)
        ));
    }
    assert!(Scheduler::<u8>::new(128, 100_000).is_ok());
}
