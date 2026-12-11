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

#[napi(object)]
pub struct ManifestSnapshot {
    pub plugins: Vec<String>,
    pub ts: f64,
}

fn manifest_error(error: pipex_core::manifest::Error) -> Error {
    Error::new(Status::InvalidArg, format!("[PipeX] Manifest: {error:?}"))
}

/// Internal migration test binding, not a public package API.
#[napi]
pub fn decode_manifest(input: Buffer, max_frame_bytes: f64) -> Result<ManifestSnapshot> {
    let manifest = pipex_core::manifest::decode(input.as_ref(), byte_limit(max_frame_bytes)?)
        .map_err(manifest_error)?;
    Ok(ManifestSnapshot {
        plugins: manifest.plugins.into_iter().map(str::to_owned).collect(),
        ts: manifest.timestamp_ms as f64,
    })
}

/// Internal migration test binding. JS argument conversion precedes core limits;
/// do not expose this entry point to untrusted production input.
#[napi]
pub fn encode_manifest(
    plugins: Vec<String>,
    ts: f64,
    max_frame_bytes: f64,
) -> Result<Buffer> {
    if !(0.0..=9_007_199_254_740_991.0).contains(&ts) || ts.fract() != 0.0 {
        return Err(Error::new(Status::InvalidArg, "Expected a safe timestamp"));
    }
    if plugins.len() > 256 {
        return Err(Error::new(Status::InvalidArg, "[PipeX] Manifest: Shape"));
    }
    let refs: Vec<&str> = plugins.iter().map(String::as_str).collect();
    pipex_core::manifest::encode(&refs, ts as u64, byte_limit(max_frame_bytes)?)
        .map(Buffer::from)
        .map_err(manifest_error)
}
