#![forbid(unsafe_code)]

pub mod brotli_provider;
pub mod compression_wire;
pub mod engine_runtime;
pub mod file_runtime;
pub mod frame_limits;
pub mod gzip_provider;
pub mod hmac_provider;
pub mod hmac_wire;
pub mod manifest;
pub mod operation_runtime;
pub mod pipeline;
pub mod pxae_key;
pub mod pxae_wire;
pub mod pxkm_wire;
pub mod pxkq_wire;
pub mod pxwk_wire;
pub mod signature_policy;
pub mod stream_runtime;
pub mod worker_pool;
pub mod worker_scheduler;
pub mod zstd_provider;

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
    let limits = pipeline::Limits {
        max_input,
        max_output,
    };
    limits.check_input(input.as_ref().len())?;
    limits.check_output(input.as_ref().len())?;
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
