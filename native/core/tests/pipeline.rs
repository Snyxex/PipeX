use pipex_core::{pipeline::*, LimitExceeded};
use std::cell::{Cell, RefCell};

const LIMITS: Limits = Limits {
    max_input: 1,
    max_output: 1,
};

#[test]
fn orders_and_reverse_preflight() {
    let trace = RefCell::new(Vec::new());
    let mark = |label| {
        let trace = &trace;
        move |bytes, _| {
            trace.borrow_mut().push(label);
            Ok::<_, ()>(bytes)
        }
    };
    let (a, b, ra, rb) = (mark("a"), mark("b"), mark("-a"), mark("-b"));
    let mut steps = [
        Step {
            forward: &a,
            reverse: Some(&ra),
        },
        Step {
            forward: &b,
            reverse: Some(&rb),
        },
    ];
    for dir in [Direction::Forward, Direction::Reverse] {
        assert_eq!(run([7], &steps, dir, LIMITS, || false), Ok([7]));
    }
    assert_eq!(*trace.borrow(), ["a", "b", "-b", "-a"]);
    steps[0].reverse = None;
    trace.borrow_mut().clear();
    assert_eq!(
        run([7], &steps, Direction::Reverse, LIMITS, || false),
        Err(Failure::UnsupportedReverse(0))
    );
    assert!(trace.borrow().is_empty());
}

#[test]
fn failure_abort_and_limits_stop_execution() {
    let cancelled = Cell::new(false);
    let bomb = |_: Vec<u8>, _| -> Result<Vec<u8>, u8> { panic!("unexpected stage") };
    let fail = |_, _| Err(3u8);
    let cancel = |v, _| {
        cancelled.set(true);
        Ok(v)
    };
    let grow = |_, _| Ok(vec![1, 2]);
    let run_first = |first: Transform<'_, Vec<u8>, u8>| {
        let steps = [
            Step {
                forward: first,
                reverse: None,
            },
            Step {
                forward: &bomb,
                reverse: None,
            },
        ];
        run(vec![1], &steps, Direction::Forward, LIMITS, || {
            cancelled.get()
        })
    };
    assert_eq!(run_first(&fail), Err(Failure::Step { index: 0, error: 3 }));
    assert_eq!(run_first(&grow), Err(Failure::Limit(LimitExceeded::Output)));
    assert_eq!(run_first(&cancel), Err(Failure::Aborted));
    assert_eq!(run_first(&bomb), Err(Failure::Aborted));
    cancelled.set(false);
    let last = [Step {
        forward: &cancel,
        reverse: None,
    }];
    assert_eq!(
        run(vec![1], &last, Direction::Forward, LIMITS, || cancelled
            .get()),
        Err(Failure::Aborted)
    );
    assert_eq!(
        run(vec![0; 2], &last, Direction::Forward, LIMITS, || false),
        Err(Failure::Limit(LimitExceeded::Input))
    );
}

#[test]
fn synchronous_abort_precedes_step_error_and_output_limit() {
    for outcome in [Err("stage failed"), Ok(vec![0, 0])] {
        let cancelled = Cell::new(false);
        let cancel = |_, _| {
            cancelled.set(true);
            outcome.clone()
        };
        let later = |_, _| panic!("stage after synchronous cancellation");
        let steps = [
            Step {
                forward: &cancel,
                reverse: None,
            },
            Step {
                forward: &later,
                reverse: None,
            },
        ];
        assert_eq!(
            run(vec![0], &steps, Direction::Forward, LIMITS, || cancelled
                .get()),
            Err(Failure::Aborted)
        );
    }
}
