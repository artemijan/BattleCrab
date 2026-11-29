//! Native window composition: a genuinely see-through window with the desktop
//! blurred behind it, and on Windows 11 the DWM's own rounded corners.
//!
//! This follows the recipe Zed's GPUI uses for its "blurred" window background,
//! with one substitution forced by eframe:
//!
//! 1. Nothing opaque may sit under what we present. The window's GDI redirection
//!    surface does, and the DWM shows it unpainted as solid white — so alpha in our
//!    pixels only lightened them towards white instead of showing the desktop. Zed
//!    creates its window with `WS_EX_NOREDIRECTIONBITMAP` so the surface never
//!    exists; that style only works at creation (Windows refuses it on a live
//!    window, even from a CBT hook), and eframe exposes no way to pass it. So the
//!    surface is kept transparent instead — see `clear_redirection_surface`.
//! 2. Rendering goes to a DirectComposition swapchain with premultiplied alpha
//!    ([`Dx12SwapchainKind::DxgiFromVisual`]). wgpu's default DX12 swapchain is made
//!    straight from the HWND and has no alpha at all.
//! 3. `SetWindowCompositionAttribute` with the acrylic-blur accent and an
//!    effectively zero tint, so the DWM blurs the desktop behind the window and we
//!    decide the tint ourselves by how opaque we paint the backdrop.
//!
//! [`Dx12SwapchainKind::DxgiFromVisual`]: eframe::wgpu::Dx12SwapchainKind::DxgiFromVisual

use eframe::egui_wgpu::{WgpuConfiguration, WgpuSetupCreateNew};
use eframe::wgpu;

/// wgpu setup that can present a transparent window.
///
/// DX12 is preferred because it is the only Windows backend here whose swapchain
/// supports alpha. Vulkan and GL stay enabled as a fallback, so a machine without
/// a usable DX12 driver still gets a working (if opaque) launcher rather than none
/// at all.
pub fn wgpu_options() -> WgpuConfiguration {
    let mut setup = WgpuSetupCreateNew::without_display_handle();
    setup
        .instance_descriptor
        .backend_options
        .dx12
        .presentation_system = wgpu::Dx12SwapchainKind::DxgiFromVisual;
    setup.native_adapter_selector = Some(std::sync::Arc::new(pick_adapter));
    WgpuConfiguration {
        wgpu_setup: setup.into(),
        ..Default::default()
    }
}

/// DX12 first, then real GPUs before software rasterisers; always one the window's
/// surface can actually present to.
fn pick_adapter(
    adapters: &[wgpu::Adapter],
    surface: Option<&wgpu::Surface<'_>>,
) -> Result<wgpu::Adapter, String> {
    let score = |a: &wgpu::Adapter| {
        let info = a.get_info();
        let backend = match info.backend {
            wgpu::Backend::Dx12 => 0,
            wgpu::Backend::Vulkan => 1,
            _ => 2,
        };
        let device = match info.device_type {
            wgpu::DeviceType::DiscreteGpu | wgpu::DeviceType::IntegratedGpu => 0,
            wgpu::DeviceType::VirtualGpu | wgpu::DeviceType::Other => 1,
            wgpu::DeviceType::Cpu => 2,
        };
        (backend, device)
    };
    adapters
        .iter()
        .filter(|a| surface.is_none_or(|s| a.is_surface_supported(s)))
        .min_by_key(|a| score(a))
        .cloned()
        .inspect(|a| tracing::info!("using adapter {:?}", a.get_info()))
        .ok_or_else(|| "no graphics adapter can present to this window".into())
}

/// What the OS ended up doing for the window, which decides how we paint it.
#[derive(Debug, Clone, Copy, Default)]
pub struct Composition {
    /// The DWM rounds and antialiases the window's corners itself, so the backdrop
    /// should be painted square — rounding it ourselves as well would leave a sliver
    /// of see-through between our curve and the DWM's tighter one.
    pub os_rounds_corners: bool,
    /// The DWM is blurring the desktop behind the window, so the backdrop is painted
    /// translucent and reads as frosted glass.
    pub os_blurs_backdrop: bool,
}

#[cfg(windows)]
pub use windows_impl::apply;

#[cfg(not(windows))]
pub fn apply(_cc: &eframe::CreationContext<'_>) -> Composition {
    Composition::default()
}

#[cfg(windows)]
mod windows_impl {
    use std::sync::atomic::{AtomicIsize, Ordering};

    use raw_window_handle::{HasWindowHandle, RawWindowHandle};
    use windows_sys::Win32::Foundation::{HWND, LPARAM, LRESULT, WPARAM};
    use windows_sys::Win32::Graphics::Dwm::{
        DWMWA_USE_IMMERSIVE_DARK_MODE, DWMWA_WINDOW_CORNER_PREFERENCE, DWMWCP_ROUND,
        DwmSetWindowAttribute,
    };
    use windows_sys::Win32::Graphics::Gdi::{BLACK_BRUSH, FillRect, GetStockObject, HDC};
    use windows_sys::Win32::System::LibraryLoader::{GetModuleHandleW, GetProcAddress};
    use windows_sys::Win32::UI::WindowsAndMessaging::{
        CallWindowProcW, GWLP_WNDPROC, GetClientRect, SetWindowLongPtrW, WM_ERASEBKGND, WNDPROC,
    };

    use super::Composition;

    /// winit's own window procedure, which ours forwards everything else to.
    static WINIT_WNDPROC: AtomicIsize = AtomicIsize::new(0);

    /// Keeps the window's GDI redirection surface transparent.
    ///
    /// The DirectComposition visual we render into sits *on top of* that surface,
    /// so whatever it holds shows through every translucent pixel. Nothing ever
    /// paints it — winit registers no background brush — and the DWM shows an
    /// unpainted surface as opaque white. That is what turned the corners white and
    /// what made lowering the backdrop's opacity only wash it out.
    ///
    /// winit enables `DwmEnableBlurBehindWindow` for transparent windows, which makes
    /// the DWM honour the surface's per-pixel alpha, and GDI writes alpha 0. So
    /// filling it with black on every erase makes it fully transparent.
    ///
    /// (Zed avoids the surface entirely with `WS_EX_NOREDIRECTIONBITMAP`, but that
    /// style only takes effect at window creation, which eframe gives no access to.)
    fn clear_redirection_surface(hwnd: HWND) {
        unsafe extern "system" fn proc(hwnd: HWND, msg: u32, wp: WPARAM, lp: LPARAM) -> LRESULT {
            unsafe {
                if msg == WM_ERASEBKGND {
                    let mut rc = std::mem::zeroed();
                    GetClientRect(hwnd, &mut rc);
                    FillRect(wp as HDC, &rc, GetStockObject(BLACK_BRUSH));
                    return 1;
                }
                let prev: WNDPROC = std::mem::transmute(WINIT_WNDPROC.load(Ordering::Relaxed));
                CallWindowProcW(prev, hwnd, msg, wp, lp)
            }
        }

        unsafe {
            // Stored before swapping in, so no message can reach `proc` while the
            // previous procedure is still unknown.
            let prev =
                windows_sys::Win32::UI::WindowsAndMessaging::GetWindowLongPtrW(hwnd, GWLP_WNDPROC);
            WINIT_WNDPROC.store(prev, Ordering::Relaxed);
            SetWindowLongPtrW(hwnd, GWLP_WNDPROC, proc as *const () as isize);
        }
    }

    /// Rounded corners and the blurred backdrop. The rounding is Windows 11 only;
    /// the blur works on Windows 10 too. Anything unsupported fails harmlessly and
    /// is reported as not done.
    pub fn apply(cc: &eframe::CreationContext<'_>) -> Composition {
        let Ok(handle) = cc.window_handle() else {
            return Composition::default();
        };
        let RawWindowHandle::Win32(win) = handle.as_raw() else {
            return Composition::default();
        };
        let hwnd = win.hwnd.get() as HWND;
        clear_redirection_surface(hwnd);

        let set = |attr: i32, value: i32| unsafe {
            DwmSetWindowAttribute(
                hwnd,
                attr as u32,
                (&raw const value).cast(),
                size_of::<i32>() as u32,
            ) >= 0
        };
        // Dark, so the hairline border the DWM draws around a rounded window matches.
        set(DWMWA_USE_IMMERSIVE_DARK_MODE, 1);

        let composition = Composition {
            os_rounds_corners: set(DWMWA_WINDOW_CORNER_PREFERENCE, DWMWCP_ROUND),
            os_blurs_backdrop: enable_blur(hwnd),
        };
        tracing::info!("window composition: {composition:?}");
        composition
    }

    /// `SetWindowCompositionAttribute(WCA_ACCENT_POLICY)` with the acrylic accent —
    /// undocumented, but stable since Windows 10 1803 and what Zed, Windows Terminal
    /// and others use. Looked up at runtime because it is not in the import library.
    fn enable_blur(hwnd: HWND) -> bool {
        const WCA_ACCENT_POLICY: u32 = 19;
        const ACCENT_ENABLE_ACRYLICBLURBEHIND: u32 = 4;

        #[repr(C)]
        struct AccentPolicy {
            state: u32,
            flags: u32,
            /// Tint as 0xAABBGGRR.
            gradient: u32,
            animation: u32,
        }
        #[repr(C)]
        struct Data {
            attribute: u32,
            data: *mut core::ffi::c_void,
            size: usize,
        }
        type SetWindowCompositionAttribute = unsafe extern "system" fn(HWND, *mut Data) -> i32;

        let user32: Vec<u16> = "user32.dll\0".encode_utf16().collect();
        unsafe {
            let module = GetModuleHandleW(user32.as_ptr());
            if module.is_null() {
                return false;
            }
            let Some(f) = GetProcAddress(module, c"SetWindowCompositionAttribute".as_ptr().cast())
            else {
                return false;
            };
            let f: SetWindowCompositionAttribute = std::mem::transmute(f);
            let mut policy = AccentPolicy {
                state: ACCENT_ENABLE_ACRYLICBLURBEHIND,
                flags: 0,
                // Alpha 1, not 0: a fully transparent tint makes acrylic fall back to
                // an opaque fill. One step above zero is invisible but valid.
                gradient: 0x01_00_00_00,
                animation: 0,
            };
            let mut data = Data {
                attribute: WCA_ACCENT_POLICY,
                data: (&raw mut policy).cast(),
                size: size_of::<AccentPolicy>(),
            };
            f(hwnd, &mut data) != 0
        }
    }
}
