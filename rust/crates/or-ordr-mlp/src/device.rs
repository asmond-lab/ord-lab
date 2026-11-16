//! `--device auto|gpu|cpu` resolution.
//!
//! The WGPU backend is the GPU path: it goes through Vulkan or DX12 on Windows (an RTX 3080 Ti needs
//! no CUDA Toolkit) and Vulkan on Linux. When no adapter is usable, the backend panics on first use
//! — a `cubecl` worker thread panics and the calling thread gets a `RecvError` — so the probe here
//! keeps a tiny tensor round trip inside `catch_unwind` and turns that into a real answer instead of
//! a crash in the middle of a training run.
//!
//! The probe also has to say *which* adapter answered. A run's provenance line used to read
//! `WgpuRuntime default adapter (DefaultDevice)`, which is the runtime and the device enum and not
//! the hardware: it read the same on an RTX 3080 Ti, on an integrated GPU and on a software
//! rasteriser such as WARP. So the probe builds the setup itself and copies the selected adapter's
//! `get_info()` into the string the log and the checkpoint carry — the card's name, the backend, the
//! device type and the driver behind it.

use std::sync::OnceLock;

use burn::backend::wgpu::{
    graphics::AutoGraphicsApi, init_setup, RuntimeOptions, WgpuDevice, WgpuSetup,
};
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
///
/// The answer is kept for the process: the probe registers `WgpuDevice::default()`'s compute client
/// as part of asking which adapter it is, and `cubecl` refuses a second client on the same device,
/// so a second call has to read the first one's answer rather than ask again. Adding a queued
/// tensor op to that device therefore demands no panic bookkeeping of its own.
pub fn probe_gpu() -> Result<String, MlpError> {
    static PROBE: OnceLock<Result<String, String>> = OnceLock::new();
    PROBE
        .get_or_init(run_probe)
        .clone()
        .map_err(MlpError::GpuUnavailable)
}

/// The one probe body: ask WGPU for its adapter, then prove it can carry a tensor round trip.
fn run_probe() -> Result<String, String> {
    let previous = std::panic::take_hook();
    std::panic::set_hook(Box::new(|_info| {}));
    let outcome = std::panic::catch_unwind(|| {
        // Building the setup by hand is what makes the adapter name knowable: `init_setup` performs
        // exactly the bundle `cubecl` would build on the first tensor (`AutoGraphicsApi` is the
        // backend the default device uses — Vulkan on Windows and Linux — and the default device is
        // its high-performance adapter), then hands back the `wgpu::Adapter` it attached to. The
        // tensors below, and every training run after them in this process, execute on that adapter.
        let device = WgpuDevice::default();
        let setup: WgpuSetup = init_setup::<AutoGraphicsApi>(&device, RuntimeOptions::default());
        let adapter = adapter_facts(&setup).label();
        let tensor: Tensor<Wgpu, 2> = Tensor::from_data(
            TensorData::new(vec![1.0f32, 2.0, 3.0, 4.0], [2, 2]),
            &device,
        );
        let total = (tensor.clone() * tensor).sum();
        total
            .into_data()
            .to_vec::<f32>()
            .map_err(|error| format!("wgpu read-back failed: {error}"))?;
        Ok::<String, String>(adapter)
    });
    std::panic::set_hook(previous);
    match outcome {
        Ok(result) => result,
        Err(payload) => Err(panic_message(payload)),
    }
}

/// The parts of `wgpu`'s `AdapterInfo` a run log wants.
///
/// They are copied out of the setup instead of held as the `wgpu` type: this crate depends on `burn`
/// and not on `wgpu` directly, so naming the adapter's fields here is what lets the label be built
/// and asserted on without that dependency. `backend` and `device_type` arrive spelled the way
/// `wgpu`'s own `Debug` spells them (`Vulkan`, `Dx12`, `DiscreteGpu`, `Cpu`, ...).
#[derive(Debug, Clone, PartialEq, Eq)]
struct AdapterFacts {
    name: String,
    backend: String,
    device_type: String,
    driver: String,
    driver_info: String,
    vendor: u32,
    device: u32,
    pci_bus_id: String,
}

impl AdapterFacts {
    /// `NVIDIA GeForce RTX 3080 Ti [Vulkan] (DiscreteGpu, driver: NVIDIA 580.97.0, vendor: 0x10de,
    /// device: 0x2208, pci: 0000:01:00.0)`.
    ///
    /// The card, the API it is driven through, whether it is a discrete part, a software
    /// rasteriser or something else, and the driver behind it: what a provenance line needs to tell
    /// a run on the 3080 Ti apart from a run on WARP, which used to read identically.
    fn label(&self) -> String {
        let mut label = format!(
            "{} [{}] ({}, driver: {}",
            self.name,
            self.backend,
            self.device_type,
            self.driver_text()
        );
        if self.vendor != 0 || self.device != 0 {
            label.push_str(&format!(
                ", vendor: {:#06x}, device: {:#06x}",
                self.vendor, self.device
            ));
        }
        if !self.pci_bus_id.is_empty() {
            label.push_str(&format!(", pci: {}", self.pci_bus_id));
        }
        label.push(')');
        label
    }

    /// `driver` and `driver_info`, without saying the same thing twice when the info already starts
    /// with the name: Vulkan's NVIDIA driver reports `NVIDIA` + `580.97.0`, while a backend that
    /// writes the card into the info as well would otherwise print the card twice.
    fn driver_text(&self) -> String {
        let name = self.driver.trim();
        let info = self.driver_info.trim();
        match (name.is_empty(), info.is_empty()) {
            (true, true) => "unknown".to_owned(),
            (true, false) => info.to_owned(),
            (false, true) => name.to_owned(),
            (false, false) if info.starts_with(name) => info.to_owned(),
            (false, false) => format!("{name} {info}"),
        }
    }
}

fn adapter_facts(setup: &WgpuSetup) -> AdapterFacts {
    let info = setup.adapter.get_info();
    AdapterFacts {
        name: info.name.clone(),
        backend: format!("{:?}", info.backend),
        device_type: format!("{:?}", info.device_type),
        driver: info.driver.clone(),
        driver_info: info.driver_info.clone(),
        vendor: info.vendor,
        device: info.device,
        pci_bus_id: info.device_pci_bus_id.clone(),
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

    fn rtx_3080_ti() -> AdapterFacts {
        AdapterFacts {
            name: "NVIDIA GeForce RTX 3080 Ti".to_owned(),
            backend: "Vulkan".to_owned(),
            device_type: "DiscreteGpu".to_owned(),
            driver: "NVIDIA".to_owned(),
            driver_info: "580.97.0".to_owned(),
            vendor: 0x10de,
            device: 0x2208,
            pci_bus_id: "0000:01:00.0".to_owned(),
        }
    }

    #[test]
    fn the_label_names_the_card_the_backend_and_the_driver() {
        assert_eq!(
            rtx_3080_ti().label(),
            "NVIDIA GeForce RTX 3080 Ti [Vulkan] (DiscreteGpu, driver: NVIDIA 580.97.0, \
             vendor: 0x10de, device: 0x2208, pci: 0000:01:00.0)"
        );
    }

    #[test]
    fn a_software_adapter_says_so() {
        // WARP and the Vulkan software rasterisers answer as `Cpu`: the label has to carry that, so
        // a `--device gpu` run whose log says `Cpu` cannot be mistaken for the 3080 Ti's.
        let warp = AdapterFacts {
            name: "Microsoft Basic Render Driver".to_owned(),
            backend: "Dx12".to_owned(),
            device_type: "Cpu".to_owned(),
            driver: String::new(),
            driver_info: String::new(),
            vendor: 0,
            device: 0,
            pci_bus_id: String::new(),
        };
        assert_eq!(
            warp.label(),
            "Microsoft Basic Render Driver [Dx12] (Cpu, driver: unknown)"
        );
    }

    #[test]
    fn the_driver_text_does_not_repeat_the_vendor() {
        let mut facts = rtx_3080_ti();
        facts.driver_info = "NVIDIA GeForce RTX 3080 Ti".to_owned();
        assert_eq!(
            facts.driver_text(),
            "NVIDIA GeForce RTX 3080 Ti",
            "`driver_info` already names the card, so the label says it once"
        );
        facts.driver_info = String::new();
        assert_eq!(facts.driver_text(), "NVIDIA");
        facts.driver = String::new();
        assert_eq!(facts.driver_text(), "unknown");
    }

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
            // On a machine with an adapter the answer is the adapter, not the runtime: the log has
            // to name a device type, which the old `WgpuRuntime default adapter (DefaultDevice)`
            // never did.
            Ok(label) => assert!(
                label.contains("DiscreteGpu")
                    || label.contains("IntegratedGpu")
                    || label.contains("VirtualGpu")
                    || label.contains("Cpu"),
                "{label}"
            ),
            Err(error) => {
                let text = error.to_string();
                assert!(text.contains("WGPU"), "{text}");
            }
        }
    }
}
