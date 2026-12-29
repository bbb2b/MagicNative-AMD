# MagicNative-AMD v1.0.0

**AMD Radeon Edition — Windows Native D3D12 Compatibility Layer for GTA VI (`b99f876b` / Xbox Series v1.0.2.1)**

> **Disclaimer:** **This repository contains no game files, code, or assets.** MagicNative-AMD is an independent open-source fork of [TrustNo1/Darner](https://git.gtahub.st/TrustNo1/Darner) (`v2026.12.28.01`, GPL-3.0-or-later). It is not affiliated with, endorsed by, or sponsored by any game publisher or developer. You must supply your own lawfully obtained console dump.

[中文简介](#中文简介) · [AMD Support Matrix](#amd-radeon-support-matrix) · [Verified Benchmarks](#verified-benchmarks) · [Build & Release](#building-from-source) · [License & Credits](#license-and-credits)

---

## Key Features (`MagicNative-AMD v1.0.0`)

- **All-Tier AMD Radeon Support (6 GB – 24 GB VRAM, RDNA 2 / 3 / 4):**
  - Removes stale non-NVIDIA hardware caps in `rig.rs` and adds `Gpu::radeon_arch()` classification (`RDNA 2`, `RDNA 3`, `RDNA 4`) to auto-tune Series S/X profile, FSR 3 / native FSR 4 / XeSS 2.0.2 SR, and texture heap sizes.
  - **4-Tier VRAM Governor & Anti-Thrash RRB** (`limit.rs`, `files_card.rs`): auto `8 / 16 / 32 MiB` texture heap granularity, 4-tier `left_for_aim` cushion, `4s` `TURN_COOLDOWN` + hysteresis return thresholds + `short`-mode `50%` compaction cap.
  - **Long-Session Stale RT Evacuation & 16 GB RAM Protection** (`stale.rs`, `textures.rs`, `host_cache.rs`): caps exponential backoff (`<= 8x` ordinary, `<= 2x` confirmed-dead `least` RTs), allows dead-RT evacuation under critical VRAM pressure, and adds a `3 GiB` auto `host_cache` reserve on `<= 18 GiB` RAM systems.
- **AMD Shader IR & Single-Queue Enhanced Barrier Stack:**
  - Integrates Darner PRs `#1346` (light probes `39f0e9aeb156a61c` 13.5k-block unroll → 77-instruction loop, `2.5–3.2 ms -> <0.1 ms`), `#1350` (RT-off indirect light culling), and `#1354` (compute loop exit rewrite).
  - Stays on AMD `one_queue = true` + `DIRECT_QUEUE_COMMON` (`PR #1340`) and eliminates redundant `GLOBAL_BARRIER` flushes after `TEXTURE_BARRIER(Written -> Home)` (`layouts.rs`, verified ~2× faster in `barriers_cost` microbenchmarks).
- **CPU Recording Hot-Path & Diagnostics:**
  - `Relaxed` fast-path atomic checks, zero-`AddRef`/`Release` `Recorder::list_ref()`, settled `bind_targets()` skip, and raw VB/IB binding cache (`recorder.rs`).
  - Startup `AMD\DxcCache` / `AMD\DxCache` health check (`driver.rs`) and F9/F3 `Limit` bottleneck readout (`Shader compile`, `VRAM pressure`, `RAM low`, `GPU bound`, `CPU / record bound`, `Balanced`).
- **Visual Fidelity & Upscalers:**
  - **3-Stage SDR Window Highlight & Bloom Ceiling** (`7c649c422f6208e4.pixel.hlsl`): stabilizes indoor-to-outdoor window highlights and bloom veil at any room depth while keeping SDR interiors (`L <= 1.0`) and HDR10 output bit-exact.
  - **Highlight-Safe Natural Color Filter** (`screen.hlsl`), **Phone Exposure Easing** (`exposure.rs`), and optional **Intel XeSS 2.0.2 Super Resolution** (`xess_sr.rs`).

---

## AMD Radeon Support Matrix

| Tier | DXGI Local Budget | Example GPUs | Auto Texture Heap | Aim Reserve (`left_for_aim`) | Return Comfort | Recommended Defaults (`rig.rs`) |
|---|---|---|---|---|---|---|
| **T0** | `<= 6,000 MiB` | RX 6500 XT, RX 7600 6G mobile | `8 MiB` | `max(1/8, 640 MiB)` | `64 MiB` | Series S · 1080p FSR3 Balanced · RT Off |
| **T1** | `<= 8,500 MiB` | **RX 6650 XT 8G**, RX 6600 XT, RX 7600 8G | `16 MiB` | `max(1/8, 896 MiB)` | `160 MiB` | Series S · 1080p FSR3/XeSS UQ · RT Off (or HW on 16GB+ RAM) |
| **T2** | `<= 12,500 MiB` | RX 6700 XT / 6750 XT / 7700 XT 12G | `16 MiB` (<=10G) / `32 MiB` (>10G) | `max(1/10, 896 MiB)` | `256 MiB` | Series X · 1440p FSR3/XeSS Quality · RT Hardware |
| **T3–T4** | `> 12,500 MiB` | RX 6800/6950 XT 16G, RX 7800/7900 XT/XTX 16–24G, **RX 9070 / 9070 XT (RDNA 4)** | `32 MiB` | Upstream curve | `512 MiB` | Series X · 1440p/4K · RDNA 4 FSR 4 Native/Quality · RT Hardware |

---

## Verified Benchmarks

Test rig: **AMD Radeon RX 6650 XT 8 GB** (RDNA 2, ReBAR ON) + **Intel Core i5-12400F** (6C/12T) + **16 GB DDR4** + **Windows 11 26300**, `1920x1080`, `FSR 4.1.2 Ultra Quality`, `Ray Tracing = Hardware`, `Frame Generation = Off`.

| Build | Run Scope | Land FPS (Med) | Land GPU Busy (Med) | CPU Recording (P50 / P90 / P99) | File Heaps `beside` | Panics / Dropped |
|---|---|---:|---:|---:|---:|---:|
| **V3.6** (`738fa445` + patches) | Baseline | `30.3 fps` | `31.6 ms` | — | `50` `<half` heaps | `0 / 0` |
| **V3.7** (PRs + 4-Tier VRAM) | Short land | `31.09 fps` | `28.85 ms` | `21.60 / 25.70 / 30.70 ms` | `88 MiB` (`11` `<half`) | `0 / 0` |
| **V3.8.1** | 21 min | `27.90 fps` | `33.95 ms` | `20.30 / 26.05 / 32.35 ms` | `1,088 MiB` | `0 / 0` |
| **V4.0** (Barriers + CPU + Stale RT) | 33 min | `29.73 fps` | `32.40 ms` | `17.80 / 22.00 / 26.20 ms` | **`0 MiB`** | `0 / 0` |
| **V4.0.1** (3-Stage SDR Window) | **85.8 min** (`202,800` frames) | **`31.10 fps`** (**+11.5%**) | **`30.90 ms`** (**-9.0%**) | **`16.20 / 21.00 / 26.50 ms`** (**-25%**) | **`0 MiB`** | **`0 / 0`** |

*(Ocean segments `> 39 fps` excluded from Land metrics. `v1.0.0` adds the 60+ min `stale::go_beside` backoff cap and `16 GB RAM` `host_cache` shedding fix on top of V4.0.1.)*

### Known Engine Notes
- **16 GB RAM Systems:** Configure a **24–32 GB SSD page file**; dense areas can push Windows commit high.
- **RTGI Red Diffuse Bounce:** With hardware RTGI and no Ray Reconstruction, saturated red props (crates, vehicles) can cast a visible red indirect bounce onto adjacent shaded concrete; this is native title RTGI behavior.
- **Storefront Glass Reflection Toggle:** At specific camera/portal angles, exterior storefront glass can switch between interior transmission and sky-probe reflection due to native title RT portal culling.

---

## Quick Start (Release Package)

1. Install [Visual C++ 2015–2022 x64 Redistributable](https://aka.ms/vs/17/release/vc_redist.x64.exe).
2. Extract `MagicNative-AMD-v1.0.0-win64.zip` into a clean folder on an SSD (e.g. `D:\MagicNative-AMD\`).
3. Edit `launch-magic-amd.bat` to point `GAME_DIR` at your lawfully obtained Xbox Series `v1.0.2.1` (`b99f876b`) folder.
4. Run `MagicNative-AMD.exe get-fsr` (or `get-xess`) if AMD FidelityFX / XeSS DLLs are not already present, then run `launch-magic-amd.bat`.

---

## Building from Source

Requirements: Windows 10/11 x64, Rust toolchain (`rust-toolchain.toml`), VS 2022 C++ Build Tools, Windows 10/11 SDK (`dxc.exe`), and `Microsoft.Direct3D.D3D12` Agility SDK (`D3D12Core.dll`).

```powershell
# 1. Build native renderer & runtime
cd native
cargo build --release --locked -p darner-native --target x86_64-pc-windows-msvc
cd ..

# 2. Build & package MagicNative-AMD.exe (clean commit, no -dirty)
.\scripts\package-release.ps1 -Version "MagicNative-AMD-v1.0.0" -D3D12Dir "C:\path\to\D3D12"
```

Optional PGO build (after a clean build): see [scripts/build-pgo-amd.ps1](scripts/build-pgo-amd.ps1).

---

## 中文简介

**MagicNative-AMD v1.0.0** 是基于 `TrustNo1/Darner`（`v2026.12.28.01`，GPL-3.0-or-later）深度定制的 **AMD Radeon Windows Native 专属分支**，面向 **RDNA 2 / RDNA 3 / RDNA 4（6 GB – 24 GB 全显存档位）**：
- **核心优化**：合入上游 `#1346` / `#1350` / `#1354` AMD 着色器与光追裁剪 PR；基于本机硬件实测的 Enhanced Barrier 去冗余全局屏障；CPU 录制热路径减负（录制 P50 降低 25%）；四档显存治理 + 抗抖动 RRB + 长玩 60 分钟防钉子户回收 + 16 GB 内存自适应回收；室内深处三段式 SDR 高光与泛光稳压；PengVIn 自然光滤镜（高光保护版）与手机曝光平滑；XeSS 2.0.2 SR 支持；F9 瓶颈一眼定位。
- **使用说明**：仓库不含任何游戏文件；解压发行包后修改 `launch-magic-amd.bat` 中的 `GAME_DIR` 即可启动。

---

## License and Credits

Licensed under **GNU General Public License v3.0 or later** ([LICENSE](LICENSE)).

This project stands on the shoulders of the upstream community — see [NOTICE.md](NOTICE.md) and [CREDITS.md](CREDITS.md) for full attributions, including **TrustNo1/Darner**, **PengVIn**, **Hustler** (CoinTosser), **LarpCity**, **TrueKeys** (FiveNine), and **worldsmith by worldsmithh** (GPL-3.0 section 7(b) attribution preserved in [NOTICE.md](NOTICE.md)).
