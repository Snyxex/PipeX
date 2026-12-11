#![deny(unsafe_code)]

use napi::{bindgen_prelude::Buffer, Error, Result, Status};
use napi_derive::napi;
use pipex_core::{identity, LimitExceeded};

fn byte_limit(value: f64) -> Result<u64> {
    if !(1.0..=9_007_199_254_740_991.0).contains(&value) || value.fract() != 0.0 {
        return Err(Error::new(
            Status::InvalidArg,
            "Expected a positive safe integer",
        ));
    }
    Ok(value as u64)
}

#[napi]
pub fn identity_buffer(input: Buffer, max_input: f64, max_output: f64) -> Result<Buffer> {
    identity(input, byte_limit(max_input)?, byte_limit(max_output)?).map_err(|limit| {
        Error::new(
            Status::InvalidArg,
            match limit {
                LimitExceeded::Input => "[PipeX] Input exceeds configured limit",
                LimitExceeded::Output => "[PipeX] Output exceeds configured limit",
            },
        )
    })
}
