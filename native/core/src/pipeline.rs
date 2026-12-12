//! Synchronous buffer execution for the unpublished core crate.
use crate::LimitExceeded;

#[derive(Clone, Copy)]
pub struct Limits {
    pub max_input: u64,
    pub max_output: u64,
}

impl Limits {
    pub(crate) fn check_input(self, len: usize) -> Result<(), LimitExceeded> {
        if len as u64 > self.max_input {
            Err(LimitExceeded::Input)
        } else {
            Ok(())
        }
    }
    pub(crate) fn check_output(self, len: usize) -> Result<(), LimitExceeded> {
        if len as u64 > self.max_output {
            Err(LimitExceeded::Output)
        } else {
            Ok(())
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Direction {
    Forward,
    Reverse,
}

/// Each step owns its input. A growing step must respect the supplied output
/// budget before allocating. The executor checks the returned length as well.
pub type Transform<'a, T, E> = &'a dyn Fn(T, Limits) -> Result<T, E>;

pub struct Step<'a, T, E> {
    pub forward: Transform<'a, T, E>,
    pub reverse: Option<Transform<'a, T, E>>,
}

#[derive(Debug, PartialEq, Eq)]
pub enum Failure<E> {
    UnsupportedReverse(usize),
    Limit(LimitExceeded),
    Aborted,
    Step { index: usize, error: E },
}

/// Poll cancellation at stage boundaries, including after the final stage.
pub fn run<T: AsRef<[u8]>, E>(
    mut data: T,
    steps: &[Step<'_, T, E>],
    direction: Direction,
    limits: Limits,
    aborted: impl Fn() -> bool,
) -> Result<T, Failure<E>> {
    if aborted() {
        return Err(Failure::Aborted);
    }
    if direction == Direction::Reverse {
        if let Some(index) = steps.iter().rposition(|step| step.reverse.is_none()) {
            return Err(Failure::UnsupportedReverse(index));
        }
    }
    limits
        .check_input(data.as_ref().len())
        .map_err(Failure::Limit)?;
    for offset in 0..steps.len() {
        let (index, transform) = match direction {
            Direction::Forward => (offset, steps[offset].forward),
            Direction::Reverse => {
                let index = steps.len() - 1 - offset;
                (
                    index,
                    steps[index]
                        .reverse
                        .ok_or(Failure::UnsupportedReverse(index))?,
                )
            }
        };
        if aborted() {
            return Err(Failure::Aborted);
        }
        let outcome = transform(data, limits);
        if aborted() {
            return Err(Failure::Aborted);
        }
        data = outcome.map_err(|error| Failure::Step { index, error })?;
        limits
            .check_output(data.as_ref().len())
            .map_err(Failure::Limit)?;
    }
    limits
        .check_output(data.as_ref().len())
        .map_err(Failure::Limit)?;
    if aborted() {
        return Err(Failure::Aborted);
    }
    Ok(data)
}
