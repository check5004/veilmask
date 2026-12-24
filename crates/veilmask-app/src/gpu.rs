//! Which graphics API the windows are drawn with.

use eframe::egui_wgpu::{WgpuConfiguration, WgpuSetupCreateNew};
use eframe::wgpu::{Adapter, Backend, Backends, DeviceDescriptor, DeviceType, Surface};
use std::sync::Arc;

/// Drawing options for all windows of the app.
///
/// On Windows wgpu takes Vulkan when it is there. Vulkan windows flicker with
/// some drivers whenever they are repainted, which egui does on every mouse
/// move. DirectX 12 is what the Windows desktop itself is drawn with, so it
/// goes first; the others remain for computers without it. An API named in
/// the environment variable `WGPU_BACKEND` is used as it is.
pub fn options() -> WgpuConfiguration {
    // eframe adds the display handle.
    let mut setup = WgpuSetupCreateNew::without_display_handle();
    if cfg!(windows) && Backends::from_env().is_none() {
        let device = setup.device_descriptor.clone();
        setup.native_adapter_selector = Some(Arc::new(move |adapters, surface| {
            select(adapters, surface, device.as_ref())
        }));
    }
    WgpuConfiguration {
        wgpu_setup: setup.into(),
        ..Default::default()
    }
}

fn select(
    adapters: &[Adapter],
    surface: Option<&Surface<'_>>,
    device: &dyn Fn(&Adapter) -> DeviceDescriptor<'static>,
) -> Result<Adapter, String> {
    let adapter = adapters
        .iter()
        .filter(|a| surface.is_none_or(|s| a.is_surface_supported(s)))
        // One that cannot give what egui asks for would end the app.
        .filter(|a| device(a).required_limits.check_limits(&a.limits()))
        .min_by_key(|a| {
            let info = a.get_info();
            rank(info.backend, info.device_type)
        })
        .ok_or("no usable graphics adapter")?;
    log::info!("drawing with {:?}", adapter.get_info());
    Ok(adapter.clone())
}

/// Lower is better: a real GPU, then DirectX 12, then the faster GPU (the
/// order wgpu uses itself).
fn rank(backend: Backend, device: DeviceType) -> (bool, bool, u8) {
    let speed = match device {
        DeviceType::DiscreteGpu => 0,
        DeviceType::IntegratedGpu => 1,
        DeviceType::Other => 2,
        DeviceType::VirtualGpu => 3,
        DeviceType::Cpu => 4,
    };
    (device == DeviceType::Cpu, backend != Backend::Dx12, speed)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn best(of: &[(Backend, DeviceType)]) -> (Backend, DeviceType) {
        *of.iter().min_by_key(|(b, d)| rank(*b, *d)).unwrap()
    }

    #[test]
    fn directx_goes_first_but_not_in_software() {
        use Backend::{Dx12, Gl, Vulkan};
        use DeviceType::{Cpu, DiscreteGpu, IntegratedGpu, Other};
        let laptop = [
            (Vulkan, DiscreteGpu),
            (Vulkan, IntegratedGpu),
            (Dx12, IntegratedGpu),
            (Dx12, DiscreteGpu),
            (Dx12, Cpu),
            (Gl, Other),
        ];
        assert_eq!(best(&laptop), (Dx12, DiscreteGpu));
        // A GPU without DirectX 12 still beats drawing on the CPU.
        let old = [(Dx12, Cpu), (Vulkan, IntegratedGpu), (Gl, Other)];
        assert_eq!(best(&old), (Vulkan, IntegratedGpu));
        assert_eq!(best(&[(Gl, Other), (Dx12, Cpu)]), (Gl, Other));
        assert_eq!(best(&[(Vulkan, Cpu), (Dx12, Cpu)]), (Dx12, Cpu));
    }
}
