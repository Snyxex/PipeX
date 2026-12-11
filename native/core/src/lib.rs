#![forbid(unsafe_code)]

#[derive(Debug, PartialEq, Eq)]
pub enum LimitExceeded {
    Input,
    Output,
}

/// The identity transform is its own inverse. Both bounds apply before returning the bytes.
pub fn identity<T: AsRef<[u8]>>(
    input: T,
    max_input: u64,
    max_output: u64,
) -> Result<T, LimitExceeded> {
    let length = input.as_ref().len() as u64;
    if length > max_input {
        return Err(LimitExceeded::Input);
    }
    if length > max_output {
        return Err(LimitExceeded::Output);
    }
    Ok(input)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn round_trip_and_limits() {
        let bytes = [0, 255, 17];
        let forward = identity(bytes, 3, 3).unwrap();
        assert_eq!(identity(forward, 3, 3), Ok(bytes));
        assert_eq!(identity([], 1, 1), Ok([]));
        assert_eq!(identity(bytes, 2, 3), Err(LimitExceeded::Input));
        assert_eq!(identity(bytes, 3, 2), Err(LimitExceeded::Output));
    }
}
