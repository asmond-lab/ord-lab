//! `--device auto|gpu|cpu` resolution.
//!
//! The WGPU backend is the GPU path: it goes through Vulkan or DX12 on Windows (an RTX 3080 Ti needs
//! no CUDA Toolkit) and Vulkan on Linux. When no adapter is usable, the backend panics on first use
//! — a `cubecl` worker thread panics and the calling thread gets a `RecvError` — so the probe here
//! keeps a tiny tensor round trip inside `catch_unwind` and turns that into a real answer instead of
//! a crash in the middle of a training run.

use burn::backend::wgpu::{WgpuDevice, WgpuRuntime};
use burn::backend::Wgpu;
use burn::prelude::*;

use crate::MlpError;

/// What the caller asked for with `--device`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum DeviceRequest {
    /// GPU when one answers, CPU otherwise.
    Auto,
    /// GPU, or refuse: a caller that asked for the 3080 Ti should not silently get the CPU.
    Gpu,
    /// CPU only.
    Cpu,
}

impl DeviceRequest {
    pub fn parse(text: &str) -> Result<Self, MlpError> {
        match text {
            "auto" => Ok(Self::Auto),
            "gpu" => Ok(Self::Gpu),
            "cpu" => Ok(Self::Cpu),
            other => Err(MlpError::Config(format!(
                "unknown --device {other:?}; expected auto, gpu or cpu"
            ))),
        }
    }

    pub fn as_str(self) -> &'static str {
        match self {
            Self::Auto => "auto",
            Self::Gpu => "gpu",
            Self::Cpu => "cpu",
        }
    }
}

/// What the probe settled on.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ResolvedDevice {
    /// WGPU answered; the string is the adapter description for the run log.
    Gpu {
        adapter: String,
    },
    Cpu,
}

impl ResolvedDevice {
    pub fn is_gpu(&self) -> bool {
        matches!(self, Self::Gpu { .. })
    }

    pub fn as_str(&self) -> &str {
        match self {
            Self::Gpu { .. } => "gpu",
            Self::Cpu => "cpu",
        }
    }
}

/// Resolve the request against this machine.
///
/// `auto` probes and falls back to CPU; `gpu` probes and fails with the probe's own message; `cpu`
/// never probes.
pub fn resolve_device(request: DeviceRequest) -> Result<ResolvedDevice, MlpError> {
    match request {
        DeviceRequest::Cpu => Ok(ResolvedDevice::Cpu),
        DeviceRequest::Auto => Ok(match probe_gpu() {
            Ok(adapter) => ResolvedDevice::Gpu { adapter },
            Err(_) => ResolvedDevice::Cpu,
        }),
        DeviceRequest::Gpu => probe_gpu().map(|adapter| ResolvedDevice::Gpu { adapter }),
    }
}

/// Run one tiny tensor round trip on the WGPU backend.
///
/// Returns the adapter description on success and the panic/back-end message on failure. The panic
/// hook is silenced for the duration so a CPU-only CI run is not spammed with a stack trace it
/// already knows about, and it is restored even when the probe fails.
pub fn probe_gpu() -> Result<String, MlpError> {
    let previous = std::panic::take_hook();
    std::panic::set_hook(Box::new(|_info| {}));
    let outcome = std::panic::catch_unwind(|| {
        let device = WgpuDevice::default();
        let tensor: Tensor<Wgpu, 2> = Tensor::from_data(
            TensorData::new(vec![1.0f32, 2.0, 3.0, 4.0], [2, 2]),
            &device,
        );
        let total = (tensor.clone() * tensor).sum();
        total
            .into_data()
            .to_vec::<f32>()
            .map_err(|error| MlpError::GpuUnavailable(format!("wgpu read-back failed: {error}")))?;
        Ok::<String, MlpError>(format!("{WgpuRuntime:?} default adapter ({device:?})"))
    });
    std::panic::set_hook(previous);
    match outcome {
        Ok(result) => result,
        Err(payload) => Err(MlpError::GpuUnavailable(panic_message(payload))),
    }
}

fn panic_message(payload: Box<dyn std::any::Any + Send>) -> String {
    if let Some(text) = payload.downcast_ref::<&str>() {
        (*text).to_owned()
    } else if let Some(text) = payload.downcast_ref::<String>() {
        text.clone()
    } else {
        "the wgpu backend panicked while building its first tensor".to_owned()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_flag_parses_exactly_three_words() {
        assert_eq!(DeviceRequest::parse("auto"), Ok(DeviceRequest::Auto));
        assert_eq!(DeviceRequest::parse("gpu"), Ok(DeviceRequest::Gpu));
        assert_eq!(DeviceRequest::parse("cpu"), Ok(DeviceRequest::Cpu));
        assert!(DeviceRequest::parse("cuda").is_err());
        assert!(DeviceRequest::parse("GPU").is_err());
    }

    #[test]
    fn cpu_never_probes_and_auto_always_resolves() {
        assert_eq!(resolve_device(DeviceRequest::Cpu), Ok(ResolvedDevice::Cpu));
        // The CI runner has no adapter; `auto` must still answer, with the CPU.
        let resolved = resolve_device(DeviceRequest::Auto).expect("auto always resolves");
        if !resolved.is_gpu() {
            assert_eq!(resolved, ResolvedDevice::Cpu);
        }
    }

    #[test]
    fn an_explicit_gpu_request_reports_its_own_ground() {
        match probe_gpu() {
            Ok(_) => {}
            Err(error) => {
                let text = error.to_string();
                assert!(text.contains("WGPU"), "{text}");
            }
        }
    }
}
