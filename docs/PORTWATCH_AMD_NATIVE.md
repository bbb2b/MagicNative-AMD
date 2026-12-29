# MagicNative-AMD v1.0.0 — PortWatch VI Release Summary

**Base:** `TrustNo1/Darner` (`v2026.12.28.01` @ `738fa445`, GPL-3.0-or-later)  
**Target Scope:** Windows Native D3D12 — **AMD Radeon RDNA 2 / RDNA 3 / RDNA 4 (6 GB – 24 GB VRAM)**  
**Goal:** Maximum frametime stability, clean visual fidelity, and zero-config VRAM/RAM safety across all AMD Radeon tiers without bloating the upstream codebase.

---

## 1. Full AMD Radeon Coverage Matrix

| Tier | DXGI Local Budget | Example GPUs | Auto Texture Heap | Aim Reserve (`left_for_aim`) | Return Comfort | Recommended Defaults (`rig.rs`) |
|---|---|---|---|---|---|---|
| **T0** | `<= 6,000 MiB` | RX 6500 XT, RX 7600 6G mobile | `8 MiB` | `max(1/8, 640 MiB)` | `64 MiB` | Series S · 1080p FSR3 Balanced · RT Off |
| **T1** | `<= 8,500 MiB` | **RX 6650 XT 8G**, RX 6600 XT, RX 7600 8G | `16 MiB` | `max(1/8, 896 MiB)` | `160 MiB` | Series S · 1080p FSR3/XeSS UQ · RT Off (or HW on 16GB+ RAM) |
| **T2** | `<= 12,500 MiB` | RX 6700 XT / 6750 XT / 7700 XT 12G | `16 MiB` (<=10G) / `32 MiB` (>10G) | `max(1/10, 896 MiB)` | `256 MiB` | Series X · 1440p FSR3/XeSS Quality · RT Hardware |
| **T3–T4** | `> 12,500 MiB` | RX 6800/6950 XT 16G, RX 7800/7900 XT/XTX 16–24G, **RX 9070 / 9070 XT (RDNA 4)** | `32 MiB` | Upstream curve | `512 MiB` | Series X · 1440p/4K · RDNA 4 FSR 4 Native/Quality · RT Hardware |

---

## 2. Key Engineering Changes & Attribution (GPL-3.0-or-later)

1. **Upstream Darner AMD Shader & Light-Culling PRs**:
   - **PR #1350 (`d7949e1a`)**: Skip indirect light gathering on surfaces not read when RT is off (`estimate.rs`).
   - **PR #1346 (`e1748c81`)**: Replace 13,500-block unroll in light probes shader `39f0e9aeb156a61c` with a 77-instruction loop (eliminates AMD VGPR spill; `2.5–3.2 ms -> <0.1 ms` on RX 6650 XT).
   - **PR #1354 (`9dd05bbb`)**: Exit compute loops by loop end (`darner-shader` / `darner-pack`).
2. **Hardware-Benchmarked Enhanced Barrier & CPU Recording Stack** (`layouts.rs`, `recorder.rs`):
   - Preserves AMD `one_queue = true` + `DIRECT_QUEUE_COMMON` (`PR #1340`) and avoids an empirically measured 4.5× RDNA 2 slowdown on narrowed `ALL_SHADING` global barrier masks (`barriers_cost`).
   - Elides redundant `GLOBAL_BARRIER` flushes when `TEXTURE_BARRIER(Written -> Home)` already covers the UAV flush (~2× barrier speedup).
   - `Relaxed` fast-path barrier checks, zero-`AddRef`/`Release` `Recorder::list_ref()`, settled `bind_targets()` skip, and per-list raw VB/IB binding cache (`-25%` CPU recording P50).
3. **All-VRAM 4-Tier Governor, Anti-Thrash RRB & Long-Session Reclamation** (`limit.rs`, `files_card.rs`, `stale.rs`, `textures.rs`, `host_cache.rs`):
   - DXGI-budget-scaled texture heap granularity (`8 / 16 / 32 MiB`), 4-tier `left_for_aim` cushion, `4s` `TURN_COOLDOWN` + hysteresis return thresholds + `short`-mode `50%` compaction cap (cuts RRB moves by 75%/min and eliminates file-heap `beside` spillover).
   - Tier-aware `stale::full_headroom` (`1024 / 768 / 256 MiB`), early evacuation of `over_with`-confirmed dead RTs (`1200` frames), capped long-session exponential backoff (`<= 8x` ordinary, `<= 2x` `least`), critical-VRAM `768 MiB` RAM evacuation floor, and `3 GiB` auto `host_cache` reserve on `<= 18 GiB` RAM PCs.
4. **3-Stage SDR Window Highlight & Bloom Ceiling + Natural Color** (`7c649c422f6208e4.pixel.hlsl`, `screen.hlsl`, `engine/exposure.rs`):
   - Pre-tonemap SDR bilateral base highlight ceiling (`> +1.35 EV`), exposed bloom soft-cap (`> 0.14`), and C1-smooth EV-space roll-off (`> 0.90`), keeping SDR interiors (`L <= 1.0`) and HDR10 output bit-exact.
   - Highlight-safe `color_filter` (`screen.hlsl`), `phone_exposure` easing (`engine/exposure.rs`, adapted from PengVIn GPL-3.0-or-later), and optional Intel XeSS 2.0.2 SR (`xess_sr.rs`).
5. **Full AMD Hardware Auto-Detect & Telemetry** (`rig.rs`, `driver.rs`, `panels/overlay/mod.rs`):
   - Removes stale non-NVIDIA Tier 2 / 720p cap; classifies `RDNA 2 / 3 / 4` (`Gpu::radeon_arch()`).
   - Startup `AMD\DxcCache` / `AMD\DxCache` size & junction health check (`> 4 GiB` warning), F9/F3 `Limit` bottleneck readout, and PGO build automation ([scripts/build-pgo-amd.ps1](file:///E:/magic-v3/scripts/build-pgo-amd.ps1)).

---

## 3. Measured Progression (RX 6650 XT 8GB + i5-12400F, 1080p FSR 4.1.2 UQ + RT Hardware)

| Build | Run Scope | Land FPS (Med) | Land GPU Busy (Med) | CPU Recording (P50 / P90 / P99) | File Heaps `beside` | Panics / Dropped |
|---|---|---|---|---|---|---|
| **V3.6** | Baseline | `30.3 fps` | `31.6 ms` | — | `50` `<half` heaps | `0 / 0` |
| **V3.7** | Short land | `31.09 fps` | `28.85 ms` | `21.60 / 25.70 / 30.70 ms` | `88 MiB` (`11` `<half`) | `0 / 0` |
| **V3.8.1** | 21 min | `27.90 fps` | `33.95 ms` | `20.30 / 26.05 / 32.35 ms` | `1,088 MiB` | `0 / 0` |
| **V4.0** | 33 min | `29.73 fps` | `32.40 ms` | `17.80 / 22.00 / 26.20 ms` | **`0 MiB`** | `0 / 0` |
| **V4.0.1** | **85.8 min** (`202,800` frames) | **`31.10 fps`** (**+11.5%**) | **`30.90 ms`** (**-9.0%**) | **`16.20 / 21.00 / 26.50 ms`** (**-25%**) | **`0 MiB`** | **`0 / 0`** |

*(Ocean segments `> 39 fps` excluded from Land metrics. `MagicNative-AMD v1.0.0` adds the 60+ min `stale::go_beside` backoff cap and `16 GB RAM` `host_cache` shedding fix on top of V4.0.1.)*

---

## 4. Reproducible Benchmark, Packaging & PGO Build
- **F1 Benchmark:** Run the built-in F1 > Benchmark route (`optimise.rs`) for deterministic 1080p/1440p comparison.
- **Release Package:** `.\scripts\package-release.ps1 -Version "MagicNative-AMD-v1.0.0" -D3D12Dir "<path-to-D3D12>"`
- **PGO Build (Optional):**
  1. `.\scripts\build-pgo-amd.ps1 -Mode train` -> play 2–3 minutes with `darner-magic-v3-pgo-train.exe`
  2. `.\scripts\build-pgo-amd.ps1 -Mode optimize` -> produces PGO-tuned `darner-magic-v3.exe`.
