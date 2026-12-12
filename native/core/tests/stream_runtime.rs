use pipex_core::stream_runtime::{Driver, Error, Identity, Limits, State, Transform};
use std::cell::Cell;
use std::io::{self, Write};
use std::rc::Rc;

fn limits() -> Limits {
    Limits {
        max_input: 6,
        max_output: 6,
        max_chunk: 3,
    }
}

fn running() -> Result<(), Error> {
    Ok(())
}

#[test]
fn fragmented_identity_and_exact_budgets() {
    let mut driver = Driver::new(Identity, limits());
    let mut sink = Vec::new();
    for chunk in [b"abc".as_slice(), b"", b"d", b"ef"] {
        driver.push(chunk, &mut sink, &running).unwrap();
    }
    driver.finish(&mut sink, &running).unwrap();
    assert_eq!(sink, b"abcdef");
    assert_eq!(driver.counts(), (6, 6));
    assert_eq!(driver.state(), State::Finished);
    assert_eq!(driver.finish(&mut sink, &running), Err(Error::Finished));
    assert_eq!(driver.push(b"", &mut sink, &running), Err(Error::Finished));
}

#[test]
fn input_and_chunk_failures_are_terminal() {
    let mut sink = Vec::new();
    let mut driver = Driver::new(Identity, limits());
    assert_eq!(
        driver.push(b"abcd", &mut sink, &running),
        Err(Error::ChunkLimit)
    );
    assert_eq!(driver.finish(&mut sink, &running), Err(Error::ChunkLimit));
    assert!(sink.is_empty());

    let mut driver = Driver::new(
        Identity,
        Limits {
            max_input: 3,
            ..limits()
        },
    );
    driver.push(b"abc", &mut sink, &running).unwrap();
    assert_eq!(
        driver.push(b"d", &mut sink, &running),
        Err(Error::InputLimit)
    );
    assert_eq!(driver.state(), State::Failed(Error::InputLimit));
    assert_eq!(sink, b"abc");
}

#[test]
fn output_failure_remains_sticky_even_if_transform_ignores_it() {
    struct Expander;
    impl Transform for Expander {
        fn push(&mut self, _: &[u8], output: &mut dyn Write) -> Result<(), Error> {
            output.write_all(b"abc").unwrap();
            let _ = output.write_all(b"defg");
            let _ = output.write_all(b"z");
            Ok(())
        }

        fn finish(&mut self, _: &mut dyn Write) -> Result<(), Error> {
            Ok(())
        }
    }

    let mut sink = Vec::new();
    let mut driver = Driver::new(Expander, limits());
    assert_eq!(
        driver.push(b"a", &mut sink, &running),
        Err(Error::OutputLimit)
    );
    assert_eq!(sink, b"abc");
    assert_eq!(driver.counts(), (1, 3));
    assert_eq!(driver.finish(&mut sink, &running), Err(Error::OutputLimit));
}

#[test]
fn partial_writes_are_counted_without_an_internal_queue() {
    struct Partial(Vec<u8>);
    impl Write for Partial {
        fn write(&mut self, data: &[u8]) -> io::Result<usize> {
            let count = data.len().min(1);
            self.0.extend_from_slice(&data[..count]);
            Ok(count)
        }

        fn flush(&mut self) -> io::Result<()> {
            Ok(())
        }
    }
    let mut sink = Partial(Vec::new());
    let mut driver = Driver::new(Identity, limits());
    driver.push(b"abc", &mut sink, &running).unwrap();
    driver.finish(&mut sink, &running).unwrap();
    assert_eq!(sink.0, b"abc");
    assert_eq!(driver.counts(), (3, 3));
}

#[test]
fn failure_and_explicit_abort_release_transform() {
    struct Tracked(Rc<Cell<u32>>);
    impl Drop for Tracked {
        fn drop(&mut self) {
            self.0.set(self.0.get() + 1);
        }
    }
    impl Transform for Tracked {
        fn push(&mut self, _: &[u8], _: &mut dyn Write) -> Result<(), Error> {
            Err(Error::Transform)
        }

        fn finish(&mut self, _: &mut dyn Write) -> Result<(), Error> {
            Ok(())
        }
    }

    let dropped = Rc::new(Cell::new(0));
    let mut sink = Vec::new();
    let mut driver = Driver::new(Tracked(dropped.clone()), limits());
    assert_eq!(
        driver.push(b"a", &mut sink, &running),
        Err(Error::Transform)
    );
    assert_eq!(dropped.get(), 1);
    let mut driver = Driver::new(Tracked(dropped.clone()), limits());
    assert_eq!(
        driver.push(b"a", &mut sink, &|| Err(Error::Timeout)),
        Err(Error::Timeout)
    );
    assert_eq!(dropped.get(), 2);
    let mut driver = Driver::new(Tracked(dropped.clone()), limits());
    driver.abort();
    assert_eq!(driver.state(), State::Failed(Error::Aborted));
    assert_eq!(dropped.get(), 3);
    driver.abort();
    assert_eq!(dropped.get(), 3);
}

#[test]
fn sink_failure_and_flush_failure_are_terminal() {
    struct Broken(bool);
    impl Write for Broken {
        fn write(&mut self, data: &[u8]) -> io::Result<usize> {
            if self.0 {
                Ok(data.len())
            } else {
                Err(io::Error::other("broken"))
            }
        }

        fn flush(&mut self) -> io::Result<()> {
            Err(io::Error::other("broken flush"))
        }
    }
    let mut driver = Driver::new(Identity, limits());
    assert_eq!(
        driver.push(b"a", &mut Broken(false), &running),
        Err(Error::Sink)
    );
    let mut driver = Driver::new(Identity, limits());
    let mut sink = Broken(true);
    driver.push(b"a", &mut sink, &running).unwrap();
    assert_eq!(driver.finish(&mut sink, &running), Err(Error::Sink));
    assert_eq!(driver.state(), State::Failed(Error::Sink));
}
