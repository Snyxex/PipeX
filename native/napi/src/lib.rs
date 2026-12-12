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
pub fn encode_manifest(plugins: Vec<String>, ts: f64, max_frame_bytes: f64) -> Result<Buffer> {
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

use napi::{bindgen_prelude::AsyncTask, Env, Task};
use pipex_core::{engine_runtime, worker_pool};
use std::time::Duration;

#[napi(object)]
pub struct NativeEngineConfig {
    pub max_operations: f64,
    pub max_input: f64,
    pub max_output: f64,
    pub timeout_ms: f64,
    pub worker_threads: f64,
    pub worker_queue: f64,
    pub worker_input_budget: f64,
}

fn platform_limit(value: f64) -> Result<usize> {
    usize::try_from(byte_limit(value)?)
        .map_err(|_| Error::new(Status::InvalidArg, "Limit exceeds platform range"))
}

fn timer_limit(value: f64) -> Result<u64> {
    if !(0.0..=2_147_483_647.0).contains(&value) || value.fract() != 0.0 {
        return Err(Error::new(Status::InvalidArg, "Invalid timeout"));
    }
    Ok(value as u64)
}

fn engine_error(error: engine_runtime::Error) -> Error {
    Error::new(
        Status::GenericFailure,
        format!("[PipeX] Native engine: {error:?}"),
    )
}

fn closed_error() -> Error {
    Error::new(Status::GenericFailure, "[PipeX] Native engine closed")
}

fn identity_task(
    input: Vec<u8>,
    context: &worker_pool::Context,
) -> std::result::Result<Vec<u8>, worker_pool::Error> {
    context.check()?;
    Ok(input)
}

/// Internal migration interface, not exported by the TypeScript package.
#[napi]
pub struct NativeEngine {
    engine: Option<engine_runtime::Engine>,
    max_input: usize,
}

#[napi]
impl NativeEngine {
    #[napi(constructor)]
    pub fn new(config: NativeEngineConfig) -> Result<Self> {
        let config = engine_runtime::Config {
            max_operations: platform_limit(config.max_operations)?,
            max_input: platform_limit(config.max_input)?,
            max_output: platform_limit(config.max_output)?,
            timeout_ms: timer_limit(config.timeout_ms)?,
            worker_threads: platform_limit(config.worker_threads)?,
            worker_queue: platform_limit(config.worker_queue)?,
            worker_input_budget: platform_limit(config.worker_input_budget)?,
        };
        Ok(Self {
            engine: Some(engine_runtime::Engine::new(config).map_err(engine_error)?),
            max_input: config.max_input,
        })
    }

    /// Snapshot JS-owned bytes before leaving the JS thread. Admission is
    /// synchronous, while the result wait is delegated to libuv.
    #[napi]
    pub fn run_identity(&self, input: Buffer) -> Result<AsyncTask<IdentityWait>> {
        let request = self.submit_identity(input)?;
        Ok(AsyncTask::new(IdentityWait {
            request: Some(request),
        }))
    }

    #[napi]
    pub fn start_identity(&self, input: Buffer) -> Result<NativeRequest> {
        let request = self.submit_identity(input)?;
        Ok(NativeRequest {
            token: request.cancellation_token(),
            request: Some(request),
        })
    }

    fn submit_identity(&self, input: Buffer) -> Result<engine_runtime::Request> {
        let engine = self.engine.as_ref().ok_or_else(closed_error)?;
        if input.len() > self.max_input {
            return Err(engine_error(engine_runtime::Error::InputLimit));
        }
        let mut snapshot = Vec::new();
        snapshot
            .try_reserve_exact(input.len())
            .map_err(|_| Error::new(Status::GenericFailure, "[PipeX] Native allocation failed"))?;
        snapshot.extend_from_slice(input.as_ref());
        engine.submit(snapshot, identity_task).map_err(engine_error)
    }

    #[napi]
    pub fn active_operations(&self) -> Result<f64> {
        Ok(self
            .engine
            .as_ref()
            .ok_or_else(closed_error)?
            .active_operations() as f64)
    }

    /// Transfer ownership to an async shutdown task; reject future calls.
    #[napi]
    pub fn close(&mut self, force: bool, grace_ms: f64) -> Result<AsyncTask<CloseWait>> {
        let grace = Duration::from_millis(timer_limit(grace_ms)?);
        let engine = self.engine.take().ok_or_else(closed_error)?;
        Ok(AsyncTask::new(CloseWait {
            engine: Some(engine),
            force,
            grace,
        }))
    }
}

pub struct IdentityWait {
    request: Option<engine_runtime::Request>,
}

impl Task for IdentityWait {
    type Output = Vec<u8>;
    type JsValue = Buffer;

    fn compute(&mut self) -> Result<Self::Output> {
        self.request
            .take()
            .ok_or_else(closed_error)?
            .wait()
            .map_err(engine_error)
    }

    fn resolve(&mut self, _: Env, output: Self::Output) -> Result<Self::JsValue> {
        Ok(Buffer::from(output))
    }
}

pub struct CloseWait {
    engine: Option<engine_runtime::Engine>,
    force: bool,
    grace: Duration,
}

impl Task for CloseWait {
    type Output = ();
    type JsValue = bool;

    fn compute(&mut self) -> Result<Self::Output> {
        self.engine
            .take()
            .ok_or_else(closed_error)?
            .shutdown(self.force, self.grace)
            .map_err(engine_error)
    }

    fn resolve(&mut self, _: Env, _: Self::Output) -> Result<Self::JsValue> {
        Ok(true)
    }
}

#[napi]
pub struct NativeRequest {
    token: pipex_core::operation_runtime::Token,
    request: Option<engine_runtime::Request>,
}

#[napi]
impl NativeRequest {
    #[napi]
    pub fn cancel(&self) {
        self.token.cancel();
    }

    /// Consume the receiver once while preserving independent cancellation.
    #[napi]
    pub fn wait(&mut self) -> Result<AsyncTask<IdentityWait>> {
        let request = self.request.take().ok_or_else(|| {
            Error::new(
                Status::InvalidArg,
                "[PipeX] Native request already consumed",
            )
        })?;
        Ok(AsyncTask::new(IdentityWait {
            request: Some(request),
        }))
    }
}

/// Internal addon protocol, independent of the npm package version.
#[napi]
pub fn backend_protocol_version() -> u32 {
    1
}
