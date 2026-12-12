use pipex_core::file_runtime::{run, Error, Transaction};
use pipex_core::stream_runtime::{Error as StreamError, Identity, Limits, Transform};
use std::cell::{Cell, RefCell};
use std::io::{self, Cursor, Read, Write};
use std::rc::Rc;

#[derive(Default)]
struct Record {
    published: RefCell<Option<Vec<u8>>>,
    discarded: Cell<u32>,
}

struct Session {
    source: Cursor<Vec<u8>>,
    destination: Vec<u8>,
    record: Rc<Record>,
    committed: bool,
    fail_commit: bool,
}

impl Session {
    fn new(input: &[u8], record: Rc<Record>) -> Self {
        Self {
            source: Cursor::new(input.to_vec()),
            destination: Vec::new(),
            record,
            committed: false,
            fail_commit: false,
        }
    }
}

impl Transaction for Session {
    type Source = Cursor<Vec<u8>>;
    type Destination = Vec<u8>;

    fn parts(&mut self) -> (&mut Self::Source, &mut Self::Destination) {
        (&mut self.source, &mut self.destination)
    }

    fn commit(mut self) -> Result<(), Error> {
        if self.fail_commit {
            return Err(Error::Commit);
        }
        *self.record.published.borrow_mut() = Some(std::mem::take(&mut self.destination));
        self.committed = true;
        Ok(())
    }
}

impl Drop for Session {
    fn drop(&mut self) {
        if !self.committed {
            self.record.discarded.set(self.record.discarded.get() + 1);
        }
    }
}

fn limits() -> Limits {
    Limits {
        max_input: 6,
        max_output: 6,
        max_chunk: 2,
    }
}

fn running() -> Result<(), StreamError> {
    Ok(())
}

#[test]
fn successful_transaction_publishes_only_complete_output() {
    let record = Rc::new(Record::default());
    let session = Session::new(b"abcdef", record.clone());
    assert_eq!(run(session, Identity, limits(), &running), Ok((6, 6)));
    assert_eq!(
        record.published.borrow().as_deref(),
        Some(b"abcdef".as_slice())
    );
    assert_eq!(record.discarded.get(), 0);
}

#[test]
fn failed_limits_discard_staging_and_keep_existing_destination() {
    let record = Rc::new(Record::default());
    *record.published.borrow_mut() = Some(b"previous".to_vec());
    for budget in [
        Limits {
            max_input: 3,
            ..limits()
        },
        Limits {
            max_output: 3,
            ..limits()
        },
    ] {
        let session = Session::new(b"abcdef", record.clone());
        assert!(matches!(
            run(session, Identity, budget, &running),
            Err(Error::Stream(_))
        ));
    }
    assert_eq!(
        record.published.borrow().as_deref(),
        Some(b"previous".as_slice())
    );
    assert_eq!(record.discarded.get(), 2);
}

#[test]
fn final_transform_failure_prevents_publication() {
    struct RejectFinal;
    impl Transform for RejectFinal {
        fn push(&mut self, data: &[u8], output: &mut dyn Write) -> Result<(), StreamError> {
            output.write_all(data).map_err(|_| StreamError::Sink)
        }

        fn finish(&mut self, _: &mut dyn Write) -> Result<(), StreamError> {
            Err(StreamError::Transform)
        }
    }
    let record = Rc::new(Record::default());
    let session = Session::new(b"abcdef", record.clone());
    assert_eq!(
        run(session, RejectFinal, limits(), &running),
        Err(Error::Stream(StreamError::Transform))
    );
    assert!(record.published.borrow().is_none());
    assert_eq!(record.discarded.get(), 1);
}

#[test]
fn cancellation_at_final_gate_prevents_commit() {
    struct MarkFinished(Rc<Cell<bool>>);
    impl Transform for MarkFinished {
        fn push(&mut self, data: &[u8], output: &mut dyn Write) -> Result<(), StreamError> {
            output.write_all(data).map_err(|_| StreamError::Sink)
        }

        fn finish(&mut self, _: &mut dyn Write) -> Result<(), StreamError> {
            self.0.set(true);
            Ok(())
        }
    }

    let record = Rc::new(Record::default());
    let finished = Rc::new(Cell::new(false));
    let checks = Cell::new(0);
    let control = || {
        if finished.get() {
            checks.set(checks.get() + 1);
            // Allow final flush and driver's post-operation check, then abort.
            if checks.get() == 3 {
                return Err(StreamError::Aborted);
            }
        }
        Ok(())
    };
    let session = Session::new(b"abcdef", record.clone());
    assert_eq!(
        run(session, MarkFinished(finished.clone()), limits(), &control),
        Err(Error::Stream(StreamError::Aborted))
    );
    assert!(record.published.borrow().is_none());
    assert_eq!(record.discarded.get(), 1);
}

#[test]
fn commit_failure_and_invalid_chunk_discard_staging() {
    let record = Rc::new(Record::default());
    let mut session = Session::new(b"abc", record.clone());
    session.fail_commit = true;
    assert_eq!(
        run(session, Identity, limits(), &running),
        Err(Error::Commit)
    );
    let session = Session::new(b"abc", record.clone());
    assert_eq!(
        run(
            session,
            Identity,
            Limits {
                max_chunk: 0,
                ..limits()
            },
            &running
        ),
        Err(Error::InvalidChunkSize)
    );
    assert!(record.published.borrow().is_none());
    assert_eq!(record.discarded.get(), 2);
}

#[test]
fn interrupted_reads_retry_but_read_failures_never_publish() {
    struct BrokenReader {
        interrupted: bool,
    }
    impl Read for BrokenReader {
        fn read(&mut self, _: &mut [u8]) -> io::Result<usize> {
            if !self.interrupted {
                self.interrupted = true;
                Err(io::Error::from(io::ErrorKind::Interrupted))
            } else {
                Err(io::Error::other("read failed"))
            }
        }
    }
    struct BrokenSession {
        source: BrokenReader,
        destination: Vec<u8>,
        record: Rc<Record>,
    }
    impl Transaction for BrokenSession {
        type Source = BrokenReader;
        type Destination = Vec<u8>;

        fn parts(&mut self) -> (&mut Self::Source, &mut Self::Destination) {
            (&mut self.source, &mut self.destination)
        }

        fn commit(self) -> Result<(), Error> {
            panic!("failed read must not publish")
        }
    }
    impl Drop for BrokenSession {
        fn drop(&mut self) {
            self.record.discarded.set(self.record.discarded.get() + 1);
        }
    }
    let record = Rc::new(Record::default());
    let session = BrokenSession {
        source: BrokenReader { interrupted: false },
        destination: Vec::new(),
        record: record.clone(),
    };
    assert_eq!(run(session, Identity, limits(), &running), Err(Error::Read));
    assert_eq!(record.discarded.get(), 1);
}
