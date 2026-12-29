//! How much of the card's memory the game may take, and what goes beside it when that is not enough (`docs/PC_RENDER.md`, "A limit for the card's
//! memory").
//!
//! Windows says what it gives us of the card. The player may want the game to stay under less ([`set_most`]). And with [`set_beside`] the textures of the
//! files go into ordinary memory where the card would come nearer than a tenth to that: the card reads them there over the bus, which is slow, but
//! what it draws into and its structures for rays keep their places. (Without it Windows chooses what goes, and brings it back late.)
use std::sync::OnceLock;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering::Relaxed};

use windows::Win32::Graphics::Direct3D12::{D3D12_CPU_PAGE_PROPERTY_NOT_AVAILABLE, D3D12_HEAP_PROPERTIES, D3D12_HEAP_TYPE_CUSTOM, D3D12_MEMORY_POOL_L0};
use windows_sys::Win32::System::SystemInformation::{GlobalMemoryStatusEx, MEMORYSTATUSEX};

/// Bytes the player lets the game have (0: what Windows gives).
static MOST: AtomicU64 = AtomicU64::new(0);
static BESIDE: AtomicBool = AtomicBool::new(false);
/// So much stays free under the limit at the least.
const FREE: u64 = 512 << 20;
/// Room thresholds (DXGI local budget) for 4-tier VRAM governance:
/// 6 GB-class (~5.0-5.8 GiB), 8 GB-class (~6.5-7.8 GiB), and 10-12 GB-class (~9.0-11.8 GiB).
pub(super) const T0_ROOM: u64 = 6_000 << 20;
pub(super) const T1_ROOM: u64 = 8_500 << 20;
pub(super) const T2_ROOM: u64 = 12_500 << 20;
/// Minimum VRAM cushion reserved on 6 GB-class cards.
const T0_FREE: u64 = 640 << 20;
/// Minimum VRAM cushion reserved on 8 GB-class and 10-12 GB-class cards before streamed resources stop growing / begin shrinking.
const SMALL_CARD_FREE: u64 = 896 << 20;
/// The card's memory is short when less than this is free of what Windows gives us.
pub(super) const SHORT: u64 = 768 << 20;
/// The most `DARNER_CARD_RESERVE_MB` may ask for in place of it, in MiB.
const RESERVE_MOST: u64 = 4096;
/// So much of the PC's memory, and of what Windows can promise of it, is left to others.
const OTHERS: u64 = 2 << 30;
/// Reduced system-RAM floor used only when VRAM is already critical/over budget, so dead RTs evacuate before WDDM evicts active GPU memory.
const CRITICAL_OTHERS: u64 = 768 << 20;

/// The game is to stay under so many MiB of the card's memory; none: under what Windows gives it. Counts at once.
pub(crate) fn set_most(mib: Option<u64>) {
    let bytes = mib.unwrap_or(0) << 20;
    if MOST.swap(bytes, Relaxed) != bytes {
        tracing::info!("PC renderer: the card's memory: {}", mib.map_or("as much as Windows gives".into(), |mib| format!("{mib} MiB at the most")));
    }
}

/// Textures of the files go into ordinary memory when the card's comes near its limit. Counts at once.
pub(crate) fn set_beside(on: bool) {
    if BESIDE.swap(on, Relaxed) != on {
        tracing::info!("PC renderer: textures go beside the card when its memory comes near the limit: {}", if on { "yes" } else { "no" });
    }
}

pub(crate) fn beside() -> bool {
    BESIDE.load(Relaxed)
}

/// Of so many bytes that there are, those the game may have.
pub(crate) fn of(bytes: u64) -> u64 {
    match MOST.load(Relaxed) {
        0 => bytes,
        most => bytes.min(most),
    }
}

/// Of so many bytes that Windows gives, those that whoever keeps some of the card free counts on. With `DARNER_CARD_RESERVE_MB` it is less: the card is
/// short sooner by that ([`SHORT`]), and textures nobody shows leave as much more (`files.rs`). (What Windows gives is no promise. Close to it Windows
/// first puts away memory of ours or of other programs, and whoever makes a heap waits for that, up to 126 ms.)
pub(super) fn room(bytes: u64) -> u64 {
    of(bytes.saturating_sub(more()))
}

/// What `DARNER_CARD_RESERVE_MB` asks for beyond [`SHORT`].
pub(super) fn more() -> u64 {
    static MORE: OnceLock<u64> = OnceLock::new();
    *MORE.get_or_init(|| {
        let Some(said) = std::env::var("DARNER_CARD_RESERVE_MB").ok().filter(|said| !said.trim().is_empty()) else { return 0 };
        beyond(&said).unwrap_or_else(|| {
            tracing::warn!("DARNER_CARD_RESERVE_MB={said}: it has to be a number from {} to {RESERVE_MOST}; it stays at {0}", SHORT >> 20);
            0
        })
    })
}

/// How much more than [`SHORT`] so many MiB are; none: that is no number we take.
fn beyond(said: &str) -> Option<u64> {
    let mib = said.trim().parse::<u64>().ok()?;
    (SHORT >> 20..=RESERVE_MOST).contains(&mib).then(|| (mib << 20) - SHORT)
}

/// What is left until textures go beside the card (below nought: what is over), with `used` bytes of a limit of `room`.
pub(super) fn left([used, room]: [u64; 2]) -> i64 {
    let line = room.saturating_sub((room / 10).max(FREE));
    line as i64 - used as i64
}

/// What is left for `system::aim` before streamed resources stop growing or begin shrinking.
/// Adapts across 6 GB (`<= T0_ROOM`), 8 GB (`<= T1_ROOM`), 10-12 GB (`<= T2_ROOM`), and 16+ GB cards
/// so sudden cutscene or 1440p bursts do not slam into WDDM paging.
pub(super) fn left_for_aim([used, room]: [u64; 2], kept_for_later: u64) -> i64 {
    if room == 0 || room > T2_ROOM {
        left([used.saturating_sub(kept_for_later), room])
    } else if room <= T0_ROOM {
        let reserve = (room / 8).max(T0_FREE);
        let line = room.saturating_sub(reserve);
        let effective = used.saturating_sub(kept_for_later / 2);
        line as i64 - effective as i64
    } else if room <= T1_ROOM {
        let reserve = (room / 8).max(SMALL_CARD_FREE);
        let line = room.saturating_sub(reserve);
        let effective = used.saturating_sub(kept_for_later / 2);
        line as i64 - effective as i64
    } else {
        let reserve = (room / 10).max(SMALL_CARD_FREE);
        let line = room.saturating_sub(reserve);
        let effective = used.saturating_sub(kept_for_later * 3 / 4);
        line as i64 - effective as i64
    }
}

/// Memory of the PC's own that only the card uses.
pub(super) fn ordinary() -> D3D12_HEAP_PROPERTIES {
    D3D12_HEAP_PROPERTIES {
        Type: D3D12_HEAP_TYPE_CUSTOM,
        CPUPageProperty: D3D12_CPU_PAGE_PROPERTY_NOT_AVAILABLE,
        MemoryPoolPreference: D3D12_MEMORY_POOL_L0,
        ..Default::default()
    }
}

fn ordinary_has_with(avail_phys: u64, avail_page: u64, bytes: u64, reserve: u64) -> bool {
    avail_phys.min(avail_page) >= bytes.saturating_add(reserve)
}

fn ordinary_has_reserve(bytes: u64, reserve: u64) -> bool {
    // SAFETY: a plain question with a structure that says how large it is.
    let said = unsafe {
        let mut all: MEMORYSTATUSEX = std::mem::zeroed();
        all.dwLength = size_of::<MEMORYSTATUSEX>() as u32;
        (GlobalMemoryStatusEx(&mut all) != 0).then_some(all)
    };
    said.is_some_and(|all| ordinary_has_with(all.ullAvailPhys, all.ullAvailPageFile, bytes, reserve))
}

/// Whether the PC has so many bytes of its memory for the card, with enough left for everybody else.
pub(super) fn ordinary_has(bytes: u64) -> bool {
    ordinary_has_reserve(bytes, OTHERS)
}

/// Same check with a tighter reserve when VRAM is already critical/over budget.
pub(super) fn ordinary_has_under_pressure(bytes: u64) -> bool {
    ordinary_has_reserve(bytes, CRITICAL_OTHERS)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn more_may_stay_free_and_never_less() {
        assert_eq!(["768", " 1600 ", "4096"].map(beyond), [Some(0), Some(832 << 20), Some(3328 << 20)]);
        assert_eq!(["767", "4097", "0", "-1", "", "1.5", "1600 MB"].map(beyond), [None; 7]);
        // (Tests run without the variable.)
        assert_eq!(room(10 << 30), of(10 << 30));
    }

    #[test]
    fn a_tenth_stays_free_and_half_a_gigabyte_at_the_least() {
        const GIB: u64 = 1 << 30;
        assert_eq!(left([4 * GIB, 10 * GIB]), 5 * GIB as i64);
        assert_eq!(left([4 * GIB, 4 * GIB]), -(FREE as i64));
        assert_eq!(left([GIB, 0]), -(GIB as i64));
    }

    #[test]
    fn four_tier_aim_reserves_vram_cushion() {
        const MIB: u64 = 1 << 20;
        // 6 GB-class (5400 MiB budget): reserve = max(675, 640) = 675 MiB -> line 4725 MiB
        assert!(left_for_aim([4500 * MIB, 5400 * MIB], 200 * MIB) > 0);
        assert!(left_for_aim([4900 * MIB, 5400 * MIB], 200 * MIB) < 0);
        // 8 GB-class (7052 MiB budget): reserve = 896 MiB -> line 6156 MiB
        assert!(left_for_aim([6000 * MIB, 7052 * MIB], 240 * MIB) > 0);
        assert!(left_for_aim([6400 * MIB, 7052 * MIB], 240 * MIB) < 0);
        // 12 GB-class (11200 MiB budget): reserve = max(1120, 896) = 1120 MiB -> line 10080 MiB
        assert!(left_for_aim([9800 * MIB, 11200 * MIB], 400 * MIB) > 0);
        assert!(left_for_aim([10500 * MIB, 11200 * MIB], 400 * MIB) < 0);
        // 16+ GB-class (15200 MiB budget): falls through to standard left([used - kept, room])
        assert_eq!(left_for_aim([10_000 * MIB, 15_200 * MIB], 512 * MIB), left([10_000 * MIB - 512 * MIB, 15_200 * MIB]));
    }

    #[test]
    fn ordinary_has_under_pressure_allows_evacuation_on_16gb_ram_pc() {
        const MIB: u64 = 1 << 20;
        assert!(!ordinary_has_with(1800 * MIB, 10_000 * MIB, 32 * MIB, OTHERS));
        assert!(ordinary_has_with(1800 * MIB, 10_000 * MIB, 32 * MIB, CRITICAL_OTHERS));
        assert!(!ordinary_has_with(700 * MIB, 10_000 * MIB, 32 * MIB, OTHERS));
        assert!(!ordinary_has_with(700 * MIB, 10_000 * MIB, 32 * MIB, CRITICAL_OTHERS));
    }
}
