//! Intel XeSS super resolution in the place of the engine's upscaler: the engine's calls ([`super::dlss`]) passed on to Intel's `libxess.dll`
//! (XeSS SDK, `xess.h`, `xess_d3d12.h`). Runs on any D3D12 card with shader model 6.4 (DP4a path on AMD/NVIDIA).
use std::ffi::{CStr, c_void};
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, Ordering::Relaxed};
use std::sync::{Mutex, OnceLock};

use windows::Win32::Graphics::Direct3D12::*;
use windows::core::Interface;

const LIBRARY: &str = "libxess.dll";

/// `xess_context_handle_t`.
type Handle = *mut c_void;

/// `xess_version_t`.
#[repr(C)]
#[derive(Default, Clone, Copy)]
struct Version {
    major: u16,
    minor: u16,
    patch: u16,
    reserved: u16,
}

/// `xess_d3d12_init_params_t`.
#[repr(C)]
struct InitParams {
    output: [u32; 2],
    quality: i32,
    flags: u32,
    creation_node_mask: u32,
    visible_node_mask: u32,
    temp_buffer_heap: *mut c_void,
    buffer_heap_offset: u64,
    temp_texture_heap: *mut c_void,
    texture_heap_offset: u64,
    pipeline_library: *mut c_void,
}

/// `xess_d3d12_execute_params_t`.
#[repr(C)]
struct ExecuteParams {
    color: *mut c_void,
    velocity: *mut c_void,
    depth: *mut c_void,
    exposure_scale: *mut c_void,
    responsive_mask: *mut c_void,
    output: *mut c_void,
    jitter: [f32; 2],
    exposure: f32,
    reset_history: u32,
    input: [u32; 2],
    color_base: [u32; 2],
    velocity_base: [u32; 2],
    depth_base: [u32; 2],
    responsive_mask_base: [u32; 2],
    reserved0: [u32; 2],
    output_base: [u32; 2],
    descriptor_heap: *mut c_void,
    descriptor_heap_offset: u32,
}

const _: () = {
    assert!(size_of::<InitParams>() == 64);
    assert!(std::mem::offset_of!(InitParams, temp_buffer_heap) == 24);
    assert!(std::mem::offset_of!(ExecuteParams, jitter) == 48);
    assert!(std::mem::offset_of!(ExecuteParams, input) == 64);
    assert!(std::mem::offset_of!(ExecuteParams, descriptor_heap) == 120);
    assert!(size_of::<ExecuteParams>() == 136);
};

const SUCCESS: i32 = 0;

/// `xess_init_flags_t`.
const HIGH_RES_MV: u32 = 1 << 0;
const INVERTED_DEPTH: u32 = 1 << 1;
const EXPOSURE_SCALE_TEXTURE: u32 = 1 << 2;
const LDR_INPUT_COLOR: u32 = 1 << 6;
const JITTERED_MV: u32 = 1 << 7;
const ENABLE_AUTOEXPOSURE: u32 = 1 << 8;

/// `FFX_UPSCALE_ENABLE_*` flags from the engine's create desc.
const FFX_HDR: u32 = 1 << 0;
const FFX_DISPLAY_RESOLUTION_MV: u32 = 1 << 1;
const FFX_MV_JITTERED: u32 = 1 << 2;
const FFX_DEPTH_INVERTED: u32 = 1 << 3;
const FFX_AUTO_EXPOSURE: u32 = 1 << 5;

type GetVersion = unsafe extern "C" fn(*mut Version) -> i32;
type CreateContext = unsafe extern "C" fn(device: *mut c_void, context: *mut Handle) -> i32;
type BuildPipelines = unsafe extern "C" fn(Handle, library: *mut c_void, blocking: bool, flags: u32) -> i32;
type Init = unsafe extern "C" fn(Handle, *const InitParams) -> i32;
type Execute = unsafe extern "C" fn(Handle, list: *mut c_void, *const ExecuteParams) -> i32;
type DestroyContext = unsafe extern "C" fn(Handle) -> i32;
type SetPair = unsafe extern "C" fn(Handle, f32, f32) -> i32;
type SetOne = unsafe extern "C" fn(Handle, f32) -> i32;
type LogCallback = unsafe extern "C" fn(message: *const i8, level: i32);
type SetLogging = unsafe extern "C" fn(Handle, level: i32, Option<LogCallback>) -> i32;

struct Api {
    create: CreateContext,
    build: BuildPipelines,
    init: Init,
    execute: Execute,
    destroy: DestroyContext,
    velocity_scale: SetPair,
    exposure_multiplier: SetOne,
    logging: SetLogging,
}

static API: OnceLock<Api> = OnceLock::new();

pub(super) fn there() -> bool {
    API.get().is_some()
}

fn wide(text: &str) -> Vec<u16> {
    text.encode_utf16().chain([0]).collect()
}

fn env_dir(name: &str) -> Option<PathBuf> {
    std::env::var_os(name).filter(|v| !v.is_empty()).map(PathBuf::from)
}

fn candidate_dirs() -> Vec<PathBuf> {
    let mut dirs = Vec::new();
    if let Some(named) = env_dir("DARNER_XESS_PATH") {
        dirs.push(named);
    }
    if let Ok(exe) = std::env::current_exe()
        && let Some(dir) = exe.parent()
    {
        dirs.push(dir.join("xess"));
        dirs.push(dir.to_path_buf());
        if dir.file_name().is_some_and(|n| n.eq_ignore_ascii_case("native"))
            && let Some(above) = dir.parent()
        {
            dirs.push(above.join("xess"));
            dirs.push(above.to_path_buf());
        }
    }
    let home = env_dir("DARNER_HOME").or_else(|| Some(env_dir("LOCALAPPDATA")?.join("darner")));
    if let Some(home) = home {
        dirs.push(home.join("xess"));
        dirs.push(home.join("intel-xess"));
    }
    dirs
}

fn result_name(result: i32) -> String {
    let name = match result {
        1 => "warning: nonexisting folder",
        2 => "warning: old driver",
        0 => "success",
        -1 => "unsupported device",
        -2 => "unsupported driver",
        -3 => "uninitialized",
        -4 => "invalid argument",
        -5 => "device out of memory",
        -6 => "device error",
        -7 => "not implemented",
        -8 => "invalid context",
        -9 => "operation in progress",
        -10 => "unsupported",
        -11 => "cannot load library",
        -12 => "wrong call order",
        _ => "unknown",
    };
    format!("{result}, {name}")
}

fn prepare(device: &ID3D12Device) -> Result<String, String> {
    use windows_sys::Win32::System::LibraryLoader::{GetProcAddress, LOAD_WITH_ALTERED_SEARCH_PATH, LoadLibraryExW};
    let found = candidate_dirs().into_iter().find_map(|dir| {
        let file = dir.join(LIBRARY);
        file.is_file().then_some(file)
    });
    let Some(file) = found else {
        return Err(format!("{LIBRARY} not found (set DARNER_XESS_PATH or place it in xess\\)"));
    };
    let path_str = file.to_string_lossy().into_owned();
    // SAFETY: terminated UTF-16 path; altered search path resolves side-by-side dependencies.
    let module = unsafe { LoadLibraryExW(wide(&path_str).as_ptr(), std::ptr::null_mut(), LOAD_WITH_ALTERED_SEARCH_PATH) };
    if module.is_null() {
        return Err(format!("could not load {}", file.display()));
    }
    let export = |name: &CStr| {
        // SAFETY: `module` stays loaded for the lifetime of the process; `name` is NUL-terminated.
        unsafe { GetProcAddress(module, name.as_ptr().cast()) }.map(|f| f as usize).ok_or_else(|| format!("{} has no {}", file.display(), name.to_string_lossy()))
    };
    // SAFETY: exported signatures match Intel XeSS SDK `xess.h` / `xess_d3d12.h`.
    let (get_version, api) = unsafe {
        (
            std::mem::transmute::<usize, GetVersion>(export(c"xessGetVersion")?),
            Api {
                create: std::mem::transmute::<usize, CreateContext>(export(c"xessD3D12CreateContext")?),
                build: std::mem::transmute::<usize, BuildPipelines>(export(c"xessD3D12BuildPipelines")?),
                init: std::mem::transmute::<usize, Init>(export(c"xessD3D12Init")?),
                execute: std::mem::transmute::<usize, Execute>(export(c"xessD3D12Execute")?),
                destroy: std::mem::transmute::<usize, DestroyContext>(export(c"xessDestroyContext")?),
                velocity_scale: std::mem::transmute::<usize, SetPair>(export(c"xessSetVelocityScale")?),
                exposure_multiplier: std::mem::transmute::<usize, SetOne>(export(c"xessSetExposureMultiplier")?),
                logging: std::mem::transmute::<usize, SetLogging>(export(c"xessSetLoggingCallback")?),
            },
        )
    };
    let mut version = Version::default();
    // SAFETY: `version` is valid for write.
    let ver_res = unsafe { get_version(&mut version) };
    let version = if ver_res == SUCCESS { format!("{}.{}.{}", version.major, version.minor, version.patch) } else { "?".to_owned() };
    let mut probe: Handle = std::ptr::null_mut();
    // SAFETY: `device` is a live ID3D12Device.
    let result = unsafe { (api.create)(device.as_raw(), &mut probe) };
    if result < SUCCESS || probe.is_null() {
        return Err(format!("XeSS {version} at {} refused context ({})", file.display(), result_name(result)));
    }
    // SAFETY: `probe` was just created.
    unsafe { (api.destroy)(probe) };
    let _ = API.set(api);
    Ok(format!("XeSS {version} at {}", file.display()))
}

pub(super) fn install(device: &ID3D12Device) {
    match prepare(device) {
        Ok(what) => tracing::info!("XeSS: ready ({what})"),
        Err(why) => tracing::info!("XeSS: not to be had: {why}"),
    }
}

unsafe extern "C" fn xess_log(message: *const i8, level: i32) {
    if message.is_null() {
        return;
    }
    // SAFETY: NUL-terminated string from XeSS runtime.
    let text = unsafe { CStr::from_ptr(message) }.to_string_lossy();
    if level >= 3 {
        tracing::error!("XeSS: {text}");
    } else {
        tracing::warn!("XeSS: {text}");
    }
}

fn preset(ratio: f32) -> (i32, &'static str) {
    match ratio {
        r if r <= 1.01 => (106, "native anti-aliasing"),
        r if r <= 1.35 => (105, "ultra quality plus"),
        r if r <= 1.51 => (104, "ultra quality"),
        r if r <= 1.71 => (103, "quality"),
        r if r <= 2.01 => (102, "balanced"),
        r if r <= 2.31 => (101, "performance"),
        _ => (100, "ultra performance"),
    }
}

fn init_flags(ffx_flags: u32, exposure_texture: bool) -> u32 {
    let mut flags = 0;
    if ffx_flags & FFX_HDR == 0 {
        flags |= LDR_INPUT_COLOR;
    }
    if ffx_flags & FFX_DISPLAY_RESOLUTION_MV != 0 {
        flags |= HIGH_RES_MV;
    }
    if ffx_flags & FFX_MV_JITTERED != 0 {
        flags |= JITTERED_MV;
    }
    if ffx_flags & FFX_DEPTH_INVERTED != 0 {
        flags |= INVERTED_DEPTH;
    }
    if exposure_texture && ffx_flags & FFX_AUTO_EXPOSURE == 0 {
        flags |= EXPOSURE_SCALE_TEXTURE;
    } else {
        flags |= ENABLE_AUTOEXPOSURE;
    }
    flags
}

fn negate_jitter() -> bool {
    static NEGATE: OnceLock<bool> = OnceLock::new();
    *NEGATE.get_or_init(|| std::env::var("DARNER_XESS_JITTER").as_deref() == Ok("negate"))
}

#[derive(Default)]
struct State {
    initialised: Option<u32>,
    velocity_scale: [f32; 2],
    exposure_multiplier: f32,
    evaluated: bool,
}

pub(super) struct Context {
    api: &'static Api,
    handle: Handle,
    flags: u32,
    most: [u32; 2],
    output: [u32; 2],
    quality: i32,
    state: Mutex<State>,
}

// SAFETY: `handle` is only used under `state`'s lock, one thread at a time.
unsafe impl Send for Context {}

impl Drop for Context {
    fn drop(&mut self) {
        // SAFETY: `handle` was created by `api.create`; `LEFT_XESS` ensures the GPU is done with it.
        unsafe { (self.api.destroy)(self.handle) };
    }
}

impl Context {
    /// # Safety
    /// `desc` is the engine's FFX create description.
    pub(super) unsafe fn new(device: &ID3D12Device, desc: *const u8) -> Result<Context, String> {
        let api = API.get().ok_or("it is not there")?;
        // SAFETY: `desc` fields follow `ffxCreateContextDescUpscale`.
        let (flags, most, output) = unsafe {
            let read = |at: usize| desc.add(at).cast::<u32>().read_unaligned();
            (read(0x10), [read(0x14), read(0x18)], [read(0x1C), read(0x20)])
        };
        let ratio = (output[0] as f32 / most[0].max(1) as f32).max(output[1] as f32 / most[1].max(1) as f32);
        let (quality, quality_name) = preset(ratio);
        let mut handle: Handle = std::ptr::null_mut();
        // SAFETY: `device` is a live ID3D12Device.
        let result = unsafe { (api.create)(device.as_raw(), &mut handle) };
        if result < SUCCESS || handle.is_null() {
            return Err(format!("{most:?} to {output:?} is refused ({})", result_name(result)));
        }
        // SAFETY: `handle` is valid; `xess_log` has static lifetime.
        unsafe { (api.logging)(handle, 2, Some(xess_log)) };
        let predicted = init_flags(flags, flags & FFX_AUTO_EXPOSURE == 0);
        // SAFETY: blocking pipeline build on the newly created context.
        let built = unsafe { (api.build)(handle, std::ptr::null_mut(), true, predicted) };
        tracing::info!("XeSS: made for at most {most:?} to {output:?}, marks {flags:#x}, preset {quality_name} ({})", result_name(built));
        Ok(Context { api, handle, flags, most, output, quality, state: Mutex::new(State::default()) })
    }

    /// # Safety
    /// `desc` is the engine's FFX dispatch description; `list` is open and `textures` are in the states XeSS expects
    /// (`[color, depth, vectors, exposure, reactive_mask, _transparency, out]`).
    pub(super) unsafe fn record(&mut self, list: &ID3D12GraphicsCommandList7, desc: *const u8, textures: [Option<&ID3D12Resource>; 7]) -> Result<(), String> {
        let [Some(color), Some(depth), Some(vectors), exposure, reactive, _, Some(out)] = textures else {
            return Err("missing required XeSS texture".to_owned());
        };
        // SAFETY: `desc` fields follow `ffxDispatchDescUpscale`.
        let (jitter, vectors_scale, render, output, pre_exposure, reset) = unsafe {
            let pair_f = |at: usize| [desc.add(at).cast::<f32>().read_unaligned(), desc.add(at + 4).cast::<f32>().read_unaligned()];
            let pair_u = |at: usize| [desc.add(at).cast::<u32>().read_unaligned(), desc.add(at + 4).cast::<u32>().read_unaligned()];
            let f = |at: usize| desc.add(at).cast::<f32>().read_unaligned();
            let b = |at: usize| desc.add(at).read() != 0;
            (pair_f(0x168), pair_f(0x170), pair_u(0x178), pair_u(0x180), f(0x194), b(0x198))
        };
        if output != self.output || render[0] > self.most[0] || render[1] > self.most[1] {
            return Err(format!("XeSS size mismatch: {render:?}->{output:?} vs {:?}->{:?}", self.most, self.output));
        }
        let mut s = self.state.lock().unwrap_or_else(|e| e.into_inner());
        let wanted_flags = init_flags(self.flags, exposure.is_some());
        if s.initialised != Some(wanted_flags) {
            let params = InitParams {
                output: self.output,
                quality: self.quality,
                flags: wanted_flags,
                creation_node_mask: 1,
                visible_node_mask: 1,
                temp_buffer_heap: std::ptr::null_mut(),
                buffer_heap_offset: 0,
                temp_texture_heap: std::ptr::null_mut(),
                texture_heap_offset: 0,
                pipeline_library: std::ptr::null_mut(),
            };
            // SAFETY: `self.handle` is valid and `params` lives across the call.
            let result = unsafe { (self.api.init)(self.handle, &params) };
            if result < SUCCESS {
                return Err(format!("XeSS init refused ({})", result_name(result)));
            }
            tracing::info!("XeSS: initialised (flags={wanted_flags:#x}, exposure_tex={})", wanted_flags & EXPOSURE_SCALE_TEXTURE != 0);
            s.initialised = Some(wanted_flags);
            s.evaluated = false;
        }
        let scale = [if vectors_scale[0] == 0.0 { 1.0 } else { vectors_scale[0] }, if vectors_scale[1] == 0.0 { 1.0 } else { vectors_scale[1] }];
        if s.velocity_scale != scale {
            // SAFETY: initialised context.
            unsafe { (self.api.velocity_scale)(self.handle, scale[0], scale[1]) };
            s.velocity_scale = scale;
        }
        let multiplier = if pre_exposure.is_finite() && pre_exposure > 0.0 { 1.0 / pre_exposure } else { 1.0 };
        if s.exposure_multiplier != multiplier {
            // SAFETY: initialised context.
            unsafe { (self.api.exposure_multiplier)(self.handle, multiplier) };
            s.exposure_multiplier = multiplier;
        }
        let jitter = if negate_jitter() { [-jitter[0], -jitter[1]] } else { jitter };
        let exposure_scale = if wanted_flags & EXPOSURE_SCALE_TEXTURE != 0 {
            exposure.map_or(std::ptr::null_mut(), Interface::as_raw)
        } else {
            std::ptr::null_mut()
        };
        let params = ExecuteParams {
            color: color.as_raw(),
            velocity: vectors.as_raw(),
            depth: depth.as_raw(),
            exposure_scale,
            responsive_mask: reactive.map_or(std::ptr::null_mut(), Interface::as_raw),
            output: out.as_raw(),
            jitter,
            exposure: 1.0,
            reset_history: u32::from(reset || !s.evaluated),
            input: render,
            color_base: [0, 0],
            velocity_base: [0, 0],
            depth_base: [0, 0],
            responsive_mask_base: [0, 0],
            reserved0: [0, 0],
            output_base: [0, 0],
            descriptor_heap: std::ptr::null_mut(),
            descriptor_heap_offset: 0,
        };
        // SAFETY: initialised context, open command list, live resources in required D3D12 states.
        let result = unsafe { (self.api.execute)(self.handle, list.as_raw(), &params) };
        if result < SUCCESS {
            static SAID: AtomicBool = AtomicBool::new(false);
            if !SAID.swap(true, Relaxed) {
                tracing::warn!("XeSS: execute failed ({})", result_name(result));
            }
            return Err(format!("XeSS execute refused ({})", result_name(result)));
        }
        s.evaluated = true;
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn presets_hold_the_title_ratios() {
        assert_eq!(preset(1.0).0, 106);
        assert_eq!(preset(1.0 / 0.77).0, 105);
        assert_eq!(preset(1.5).0, 104);
        assert_eq!(preset(1.0 / 0.58).0, 102);
        assert_eq!(preset(2.0).0, 102);
        assert_eq!(preset(3.0).0, 100);
    }

    #[test]
    fn flags_follow_the_title() {
        assert_eq!(init_flags(0x29, false), INVERTED_DEPTH | ENABLE_AUTOEXPOSURE);
        assert_eq!(init_flags(0x29, true), INVERTED_DEPTH | ENABLE_AUTOEXPOSURE);
        assert_eq!(init_flags(FFX_DEPTH_INVERTED, true), LDR_INPUT_COLOR | INVERTED_DEPTH | EXPOSURE_SCALE_TEXTURE);
    }
}
