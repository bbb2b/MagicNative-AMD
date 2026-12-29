//! Exposure easing and FSR title-exposure alignment for retail build `b99f876b`.
//!
//! 1. Phone exposure easing (adapted from PengVIn `phone_exposure.rs`, GPL-3.0-or-later):
//!    When the phone comes up or goes away, the title's script sets/clears a timecycle modifier
//!    which resets an exposure adaptation counter (`0x765_9800`) to 3 frames, causing a sudden
//!    brightness jump. Restoring the counter keeps exposure easing smooth.
//! 2. FSR title-exposure alignment:
//!    Clears the `+0x146` `AUTO_EXPOSURE` bit in the title's FidelityFX constructor so FSR uses the
//!    engine's own 1x1 exposure texture (`marks 0x09` instead of `0x29`), avoiding indoor/outdoor
//!    adaptation desync.
use std::sync::atomic::Ordering::{Acquire, Relaxed};
use std::sync::atomic::{AtomicI32, AtomicU32, AtomicUsize};

const SET: usize = 0x3c2_3680;
const SET_HEAD: [u8; 6] = [0x48, 0x83, 0xec, 0x28, 0x89, 0xca];
const CLEAR: usize = 0x3c3_5f40;
const CLEAR_HEAD: [u8; 10] = [0x48, 0xb8, 0xff, 0xff, 0xff, 0xff, 0x00, 0x00, 0x80, 0x3f];
const COUNTER: usize = 0x765_9800;
const SCRIPT_MODIFIER: usize = 0xab4_bb04;
const REQUEST: u32 = 3;
const PHONE: u32 = 0x89fc_4a95;

const FSR_AUTO_EXPOSURE: usize = 0x56d_9cdc;
const FSR_AUTO_EXPOSURE_OLD: [u8; 10] = [0xc7, 0x05, 0x66, 0xf2, 0x4b, 0x02, 0x00, 0x01, 0x01, 0x01];
const FSR_AUTO_EXPOSURE_NEW: [u8; 10] = [0xc7, 0x05, 0x66, 0xf2, 0x4b, 0x02, 0x00, 0x01, 0x00, 0x01];

static ORIG_SET: AtomicUsize = AtomicUsize::new(0);
static ORIG_CLEAR: AtomicUsize = AtomicUsize::new(0);
static BASE: AtomicUsize = AtomicUsize::new(0);
static PHONE_INDEX: AtomicI32 = AtomicI32::new(-1);

fn fnv(bytes: &[u8]) -> u64 {
    bytes.iter().fold(0xcbf2_9ce4_8422_2325, |h, &b| (h ^ u64::from(b)).wrapping_mul(0x100_0000_01b3))
}

fn keep_counter(counter: &AtomicU32, phone: bool, call: impl FnOnce()) {
    let before = counter.load(Relaxed);
    call();
    if phone {
        let _ = counter.compare_exchange(REQUEST, before, Relaxed, Relaxed);
    }
}

fn is_phone(current: i32, phone: i32) -> bool {
    current >= 0 && current == phone
}

fn counter(base: usize) -> &'static AtomicU32 {
    // SAFETY: aligned u32 in mapped title data.
    unsafe { AtomicU32::from_ptr((base + COUNTER) as *mut u32) }
}

fn script_modifier(base: usize) -> i32 {
    // SAFETY: i32 in mapped title data.
    unsafe { ((base + SCRIPT_MODIFIER) as *const i32).read_volatile() }
}

unsafe extern "system" fn set(hash: u32) -> u64 {
    // SAFETY: verified before detour installation.
    let title: unsafe extern "system" fn(u32) -> u64 = unsafe { std::mem::transmute(ORIG_SET.load(Acquire)) };
    let base = BASE.load(Relaxed);
    let mut made = 0;
    keep_counter(counter(base), hash == PHONE, || made = unsafe { title(hash) });
    if hash == PHONE {
        PHONE_INDEX.store(script_modifier(base), Relaxed);
    }
    made
}

unsafe extern "system" fn clear() -> u64 {
    // SAFETY: verified before detour installation.
    let title: unsafe extern "system" fn() -> u64 = unsafe { std::mem::transmute(ORIG_CLEAR.load(Acquire)) };
    let base = BASE.load(Relaxed);
    let phone = is_phone(script_modifier(base), PHONE_INDEX.load(Relaxed));
    let mut made = 0;
    keep_counter(counter(base), phone, || made = unsafe { title() });
    made
}

/// # Safety
/// `base` maps the supported title image (`b99f876b`) and no thread executes its code yet.
pub(crate) unsafe fn install(base: usize) {
    let regions = [
        (SET, 0x30, 0x2ed4_31b6_379c_cea2),
        (CLEAR, 0x2c, 0xac2b_57c5_5cde_c7c1),
        (0x5b7_d8f0, 7, 0x6479_7bed_5051_5227),
        (0x555_30a0, 0x1a5, 0x9e59_3af1_0098_09ac),
    ];
    for (at, len, hash) in regions {
        // SAFETY: caller guarantees `base` maps the title image.
        let slice = unsafe { std::slice::from_raw_parts((base + at) as *const u8, len) };
        if fnv(slice) != hash {
            tracing::info!("phone exposure: another title build, the phone's exposure reset left as it is");
            return;
        }
    }
    BASE.store(base, Relaxed);
    let hooks: [(usize, &[u8], usize, &AtomicUsize); 2] = [
        (SET, &SET_HEAD, set as *const () as usize, &ORIG_SET),
        (CLEAR, &CLEAR_HEAD, clear as *const () as usize, &ORIG_CLEAR),
    ];
    for (at, head, hook, original) in hooks {
        // SAFETY: verified above; code is idle.
        if let Err(error) = unsafe { darner_loader::detour(base + at, head, &[], hook, original) } {
            tracing::warn!(%error, "phone exposure: not hooked; the phone may still step the scene's exposure");
            return;
        }
    }
    tracing::info!("phone exposure: the phone's modifier leaves the exposure easing");
}

/// # Safety
/// `base` maps the supported title image (`b99f876b`) and no thread executes its code yet.
pub(crate) unsafe fn align_fsr_exposure(base: usize) {
    if !std::env::var("DARNER_FSR_TITLE_EXPOSURE").is_ok_and(|v| matches!(v.trim().to_ascii_lowercase().as_str(), "1" | "on" | "true" | "yes")) {
        return;
    }
    // SAFETY: caller guarantees mapped title image; `mend` checks exact bytes and leaves mod changes intact.
    match unsafe { super::mend(base, FSR_AUTO_EXPOSURE, &FSR_AUTO_EXPOSURE_OLD, &FSR_AUTO_EXPOSURE_NEW, "FSR title exposure") } {
        Ok(()) => tracing::info!("FSR: title exposure alignment applied (marks 0x09, title 1x1 exposure texture)"),
        Err(why) => tracing::warn!("FSR: title exposure alignment skipped: {why}"),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn phone_counter_restores_only_for_phone() {
        let c = AtomicU32::new(0);
        keep_counter(&c, false, || c.store(REQUEST, Relaxed));
        assert_eq!(c.load(Relaxed), REQUEST);
        c.store(1, Relaxed);
        keep_counter(&c, true, || c.store(REQUEST, Relaxed));
        assert_eq!(c.load(Relaxed), 1);
    }
}
