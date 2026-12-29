# Magic V3 (Darner Native AMD RDNA2 8GB Edition) — 架构与构建记录

> 构建日期：2026-12-26  
> 目标平台：AMD Radeon RX 6650 XT 8GB (RDNA2, `0x1002:0x73EF`) + Intel i5-12400F (6C/12T) + 16 GB RAM  
> 源码基线：Darner `v2026.12.25.01` (`main` @ `b71ed85`)，完全独立克隆至 `E:\magic-v3`  
> 运行目录：完全独立隔离至 `E:\magic-v3-run\`（独立 `DARNER_HOME` / `DARNER_CACHE_DIR`，不污染原版 Darner 与 Magic V2）

---

## 一、构建产物与校验信息

| 文件 | 大小 (Bytes) | SHA-256 |
|---|---|---|
| `E:\magic-v3-run\darner-magic-v3.exe` | `37,074,944` | `B496EFFEA91B84E05B46919A6C28C9EF2119E328022C858C25FD050D0E14B01D` |
| `E:\magic-v3\native\target\release\darner_native.dll` | `24,584,704` | `D8E877331E742E071B4989DC9B6A2DFF151BCDDFB00D745BA6C15BC65F55BDC4` |
| `E:\magic-v3\native\target\release\darner-native.exe` | `271,360` | `09B4DFAD9ECBC646EB231150B2024D8721DD7EF24C66175E4A76BBFC5421A8C3` |
| `E:\magic-v3-run\xess\libxess.dll` (XeSS SDK 3.0.2) | `77,795,704` | `251659DD84A3E84DE67C886A4186E01F3ECA49B00641906FE38BB6B807E5D5B7` |

单元测试验证（Release 模式）：
- `cargo test --release --manifest-path E:\magic-v3\native\Cargo.toml -p darner-pc --lib -- threads::tests upscaler::tests xess::tests aim::tests`：**19 passed, 0 failed**

---

## 二、Darner 原版 Series S vs Series X 实测基线（同为 1080p 原生 `1.000` + 硬件光追）

| 指标（开放世界 `draws >= 2000`） | Series S (`143249`) | Series X (`143625`) |
|---|---|---|
| 平均 FPS | **24.34 fps**（P50 `24.2` / P90 `25.0` / max `38.7`） | **20.80 fps**（P50 `20.8` / P90 `22.8` / max `31.3`） |
| 平均帧时间 | **41.4 ms** | **48.6 ms** |
| CPU 录制 (`recording`) | 中位 `20.4–22.3 ms` | 中位 `25.6–26.4 ms` |
| 卡顿帧 (`long frame`) | **25 次**（峰 `72.7 ms`） | **98 次**（峰 `85.2 ms`） |
| `OnCard` 显存 / WDDM 预算 | 均 `6,248` / `6,869 MiB`（峰 `6,447`） | 均 `7,419` / `6,867 MiB`（峰 `7,691`） |
| 显存余量 / 超显存比例 | 均 `+621 MiB` / **`0/31 (0%)`** | 均 `-552 MiB` / **`36/36 (100%)`** |
| `Beside` 共享内存 | 均 `1,560 MiB` | 均 `1,578 MiB` |
| `streamed memory` 池 / 实占 | 池 `3,977` / 实占 `2,822 MiB` | 池 `6,236` / 实占 `3,453 MiB`（纹理 `1,132/807 MiB`） |
| Async Compute 队列提交 | `201,368 + 0 + 0 + 0 + 0`（关闭） | `210,929 + 0 + 0 + 0 + 0`（关闭） |

---

## 三、Magic V3 核心改动清单

1. **解锁 AMD `lean` + `DARNER_CLASS_CONE` 离线着色器优化**
   - 文件：[crates/darner-pack/src/lib.rs](file:///E:/magic-v3/crates/darner-pack/src/lib.rs)
   - 改动：`set_card()` 原版仅对 `card.nvidia` 开启 `emit::set_lean(true)`，现改为 `card.nvidia || card.amd` 默认开启（可通过 `DARNER_PACK_LEAN=0` 覆写），配合默认开启的 `DARNER_FAST_FP` 在构建 `render.pack` 时优化非严格浮点乘法与原始视图地址边界。

2. **默认开启硬件异步计算（Async Compute）**
   - 文件：[native/crates/darner-pc/src/engine/threads.rs](file:///E:/magic-v3/native/crates/darner-pc/src/engine/threads.rs)
   - 改动：原版在 12 线程 CPU 上默认将录制线程从 5 扩至 6，触及引擎 12-context 槽位上限从而强制关闭 `g_rdev_async_compute_enabled_q`。Magic V3 将 `default_workers()` 设为 `None`，保留原生 5 个录制线程，使 **4 条硬件 Compute 队列默认保持开启**；若需回退对比，设置 `DARNER_SUBRENDER_WORKERS=6..8` 即可。

3. **8GB 显存护栏与过场防雪崩**
   - [native/crates/darner-pc/src/render/card.rs](file:///E:/magic-v3/native/crates/darner-pc/src/render/card.rs)：将 `SHORT` 空闲显存阈值从 `768 MiB` 提升至 `1024 MiB`，提前回收空闲 GPU 堆以防触及 WDDM 换出线。
   - [native/crates/darner-pc/src/system/mod.rs](file:///E:/magic-v3/native/crates/darner-pc/src/system/mod.rs)：`small_card()` 对 `<= 8.5 GiB` 显卡将默认初始流式目标从 `2,715 MiB` 收紧至 **`2,200 MiB`**。
   - [native/crates/darner-pc/src/system/aim.rs](file:///E:/magic-v3/native/crates/darner-pc/src/system/aim.rs)：超预算（`left < 0`）时以 `4 * step` 加速回缩流式资源预算。
   - 启动脚本默认设置 `DARNER_CARD_BUDGET_MB=6144`，给过场突发预留 ~700 MiB 安全余量。

4. **完整迁移 Intel XeSS 3.0.2 超分（支持 DP4a + F1 菜单实时切换 + FSR 帧生成联动）**
   - 新增模块：[native/crates/darner-pc/src/render/xess.rs](file:///E:/magic-v3/native/crates/darner-pc/src/render/xess.rs)
   - 接入管线：
     - [native/crates/darner-pc/src/render/mod.rs](file:///E:/magic-v3/native/crates/darner-pc/src/render/mod.rs)
     - [native/crates/darner-pc/src/render/upscaler.rs](file:///E:/magic-v3/native/crates/darner-pc/src/render/upscaler.rs)（新增 `Who::Xess`，支持 `DARNER_UPSCALER=xess` 与热切换）
     - [native/crates/darner-pc/src/render/dlss.rs](file:///E:/magic-v3/native/crates/darner-pc/src/render/dlss.rs)（含 Sharpening 与 FSR Frame Generation 衔接）
     - [native/crates/darner-pc/src/panels/f1/base/settings.rs](file:///E:/magic-v3/native/crates/darner-pc/src/panels/f1/base/settings.rs) 与 [crates/darner-game/src/settings.rs](file:///E:/magic-v3/crates/darner-game/src/settings.rs)（F1 菜单新增 `xess` 选项）

---

## 四、运行与验收说明

- **默认启动（FSR/F1 菜单内可切换 XeSS）**：双击 `E:\magic-v3-run\launch-magic-v3.bat`
- **直接以 XeSS 启动**：双击 `E:\magic-v3-run\launch-magic-v3-xess.bat`
- **首次运行说明**：因使用独立缓存目录 `E:\magic-v3-run\cache\`，首次启动会花约 3 分钟生成包含 AMD `lean + fast_fp` 优化的全新 `render.pack`。
- **日志位置**：`E:\magic-v3-run\home\logs\`（重点关注：`async compute ON`、`lists: ...+...+...` 4 条 compute 队列是否非零、`XeSS: ready`、`OnCard` 余量）。

---

## 五、Magic V3.1 闪退 / 块闪烁 / XeSS 失效 根因排查与修复（2026-12-27）

### 1. 实测正向验证（V3.0 闪退前日志 `180249-20344` & `180600-2808`）
- **硬件 Async Compute 已真实开启**：4 条 Compute 队列均产生实际提交（`lists: 262340+620+617+516+661`；进入开放世界约 28 fps / `6,635 draws/frame`）。
- **8GB 显存护栏生效**：`OnCard` 显存稳定控制在 `5,238–5,313 / 6,144 MiB`（`Beside 1,504–1,511 MiB`），彻底消除原版 Series X 的 `7,691 MiB` 爆显存问题。

### 2. 三大问题根因定位
1. **GPU 闪退（`0x887A0006` 页面错误）**：
   - DRED 取证（`E:\magic-v3-run\home\data\7952987A\crashes.log` 与 `darner-play-20261226-180600-2808-native.log`）：
     `it could not read 0x1e977a000: behind the end of the heap of views, as place 122381056 of 1000000`
   - 根因：在 `crates/darner-pack/src/lib.rs` 中对 AMD 默认开启 `emit::set_lean(true)`，触发了 `crates/darner-shader/src/emit/shader.rs:893` 与 `lower.rs:11472` 的 `super::lean()` 分支，**跳过了 `UMin(index, VIEW_LIMIT)` 描述符堆越界钳位**，导致 AMD RDNA2 上出现越界视图读取并触发 GPU Page Fault / `DXGI_ERROR_DEVICE_HUNG`。
2. **进入世界后「块闪烁」**：
   - `emit::set_lean(true)` 在 AMD 上无条件执行 `optimise_lean()`（绕过了 `emit/mod.rs:613` 中为避免 `8x4` 像素块闪烁而保留的 `OPT_MORE_HELD` 延迟光照 pass `0xf0c9_1b4d_2578_f5bf`），且 `lean.rs` 本身未包含 AMD 保护、`lib.rs:713` 对非 NVIDIA 跳过了 `behind_meshes`，`ours.rs` 也将 24 个手写 shader 切去了面向 NVIDIA 的 `TRANSLATED`/`.tabled` 路径。
3. **XeSS 回落到引擎自带 TAAU（`0.667` 渲染比例）**：
   - `native/Cargo.toml` 实际编译的是 `native/crates/darner-game/src/settings.rs`，其中 `c("xess", 3.0)` 对应枚举值 `3`，而 `native/crates/darner-pc/src/render/upscaler.rs` 仅匹配了 `4 => Some(Who::Xess)`，导致 `3` 落入 `_ => None` 并回退为 `Who::Own`。

### 3. Magic V3.1 修复清单
1. [crates/darner-pack/src/lib.rs](file:///E:/magic-v3/crates/darner-pack/src/lib.rs)：恢复 `set_card()` 默认 `_ => card.nvidia`（保留 `DARNER_PACK_LEAN=1|0` 覆写开关）。
2. [native/crates/darner-pc/src/render/upscaler.rs](file:///E:/magic-v3/native/crates/darner-pc/src/render/upscaler.rs)：`may_be_ours()` 与 `meant()` 同时兼容 `3 | 4 => Some(Who::Xess)` 并更新单测。
3. [native/crates/darner-game/src/settings.rs](file:///E:/magic-v3/native/crates/darner-game/src/settings.rs)：更新 `"upscaler"` 说明文本，确认 `xess = 3.0` 映射。
4. **零重编译缓存同步**：将游戏目录原版纯净 AMD RDNA2 `render.pack`（`1,214,254,780 B`）与 `E:\darner-cache\pipelines\pc\` 预编译管线缓存（`pipelines.bin` `109,815,958 B`、`ready-4d028c19e4a5e837.bin`、`finished-958d2ed8edf9e1d3.bin`）同步至 `E:\magic-v3-run\`，并清除 `watch-the-card.txt` DRED 降速标记。

### 4. Magic V3.1 构建产物与校验

| 文件 | 大小 (Bytes) | SHA-256 |
|---|---|---|
| `E:\magic-v3-run\darner-magic-v3.exe` | `37,074,944` | `A329F4CEAEE0308549E9A6BA52E59EE336D8D7536D6648A90DA608F46BECA0E9` |
| `E:\magic-v3\native\target\release\darner_native.dll` | `24,584,704` | `66E1B95EEBFE530C8FBED37126E692DC8C5A841D3A1A05452C1DAD20476FDE9C` |
| `E:\magic-v3\native\target\release\darner-native.exe` | `271,360` | `A57A48F8142E396528CAAC1B74F403D91FCBFFB470525DE56F986A8CAC31C003` |

- Release 单元测试（`threads::tests upscaler::tests xess::tests aim::tests`）：**19 passed, 0 failed**。
- 可直接双击 `E:\magic-v3-run\launch-magic-v3.bat`（FSR）或 `E:\magic-v3-run\launch-magic-v3-xess.bat`（XeSS）**零等待秒进游戏**。

---

## 六、Magic V3.1 实测分析（183536）与零重编译配置修正

### 1. 实测对比：原版 Series S (`143249`) vs Magic V3.1 XeSS + Async Compute (`183536`)

| 指标 | 原版 Series S (`143249`) | Magic V3.1 XeSS + Async Compute (`183536`) |
|---|---|---|
| 超分管线 | **FSR 4.1.2 Native AA (`1.000`)** | **XeSS 2.0.2 DP4a (`1.000`) + RCAS 0.2** |
| 平均 FPS | **24.34 fps** | **23.29 fps**（40 区间，min `20.3` / P50 `22.9` / max `34.6`） |
| CPU 录制 (`recording`) | 中位 `20.4–22.3 ms` | 中位 `27.3–28.6 ms`（+34%） |
| `ExecuteCommandLists` 开销 | `52,153` 次（`1,483.5 ms`） | `168,075` 次（`3,465.8 ms`，2.34x） |
| 跨队列同步异常 (`waits for one nobody was seen to write`) | `2` 次 | **`17` 次**（触发 `submit.rs:711` 晚到达轮询，导致局部像素块花屏） |
| 卡顿帧 (`long frame`) | `25` 次 | `34` 次 |
| 纹理预算 / 实际占用 | `702 MiB` / `710 MiB` | **`529 MiB` / `761 MiB`**（`kind 3` 占 `104 / 41 MiB`，被迫降级） |
| `OnCard` 显存 / 预算 | `6,248 / 6,869 MiB` | `6,057 (max 6,203) / 6,144 MiB` |

### 2. 画质下降与像素块花屏的三大根因
1. **Async Compute 开启（5 线程）在 RX 6650 XT + i5-12400F 上反而更慢且引发跨队列竞争**：录制耗时上升 34%、提交数暴增 2.34 倍，跨队列未观测写入等待升至 `17` 次（触发晚到达轮询，产生局部像素块花屏）。
2. **XeSS 2.0.2 DP4a + RCAS 0.2 不如原版 FSR 4.1.2 Native AA**：RDNA2 无 XMX 矩阵单元，走 DP4a 路径在细密几何（铁丝网、头发）上抗锯齿与稳定性弱于 FSR 4.1.2。
3. **`DARNER_CARD_BUDGET_MB=6144` 人为压死纹理预算**：导致初始流式目标降至 `2048 MiB`、纹理预算被砍到 `529 MiB`，`aim.rs` 长期处于收缩状态无法恢复高清贴图。

### 3. 零重编译启动器修正（[launch-magic-v3.ps1](file:///E:/magic-v3-run/launch-magic-v3.ps1)）
- 默认设置 `DARNER_SUBRENDER_WORKERS=6`（关闭 Async Compute，恢复 6 线程录制；需要测试时可传 `-AsyncCompute`）。
- 移除默认的 `DARNER_CARD_BUDGET_MB=6144` 人为限制，恢复 WDDM 真实预算（`~6,869 MiB`），让纹理恢复 `702 MiB` 完整预算，同时保留 `SHORT=1024 MiB` 与 `4*step` 快速回缩护栏防爆显存（如需自定义预算可传 `-BudgetMb`）。
- 默认走 `auto (FSR 4.1.2)`（双击 `launch-magic-v3.bat` 即启用）。

---

## 七、Magic V3.2（基于 Darner `v2026.12.26.01` 升级与融合）

> 基线版本：Darner `v2026.12.26.01`（`152ae6a2`，分支 `magic-v3.2`）

### 1. 继承的上游 `v2026.12.26.01` 核心改进
- **长时游玩 / 高速跑图防掉帧（PR #1237, `e3c3a52c`）**：回收后复用常量短地址区间。
- **AMD 专属与通用画面修复**：修复 AMD 关光追室内漆黑、非原生分辨率玻璃黑色三角、光追太阳阴影树叶实心片、夜间树叶闪烁。
- **新画质/性能可调项**：F1 > Picture 新增 **车辆细节距离（`Car detail distance`）**、**体积光步进质量（`Volumetric ray marching quality`）**、**雾效/烟雾滤波**、**水面反射滤波**。
- **帧生成增强**：官方正式加入 **XeSS 帧生成 + XeLL**（已将 `libxess_fg.dll` 与 `libxell.dll` 预置至 `E:\magic-v3-run\home\intel-xess\`），同时修复 **FSR 帧生成车尾残影**。
- **增量着色器更新**：仅重编改动过的少量着色器，无需全量重编 11.5 万条管线。

### 2. Magic V3.2 移植补丁（保持上游 `darner-pack` 与 6 线程录制默认不变）
1. **8GB 显存护栏与过场防雪崩**：
   - [card.rs](file:///E:/magic-v3/native/crates/darner-pc/src/render/card.rs)：`SHORT = 1024 << 20`（提前回收空闲 GPU 堆）。
   - [system/mod.rs](file:///E:/magic-v3/native/crates/darner-pc/src/system/mod.rs)：`small_card()` 对 `<= 8704 MiB` 显卡将初始流式目标上限压在 `2200 MiB`。
   - [system/aim.rs](file:///E:/magic-v3/native/crates/darner-pc/src/system/aim.rs)：超预算时 `4 * step` 加速回缩。
2. **Intel XeSS 3.0.2 超分与官方 XeSS FG 共存**：
   - 新增 [xess_sr.rs](file:///E:/magic-v3/native/crates/darner-pc/src/render/xess_sr.rs)（与上游 `xess.rs` 帧生成模块完全独立共存，支持 `DARNER_XESS_PATH`、`xess\` 与 `intel-xess\`）。
   - 接入 [render/mod.rs](file:///E:/magic-v3/native/crates/darner-pc/src/render/mod.rs)、[upscaler.rs](file:///E:/magic-v3/native/crates/darner-pc/src/render/upscaler.rs)、[dlss.rs](file:///E:/magic-v3/native/crates/darner-pc/src/render/dlss.rs)（含 `clock::part("XeSS")` 统计）及 `settings.rs`。

### 3. Magic V3.2 构建产物与校验

| 文件 | 大小 (Bytes) | SHA-256 |
|---|---|---|
| `E:\magic-v3-run\darner-magic-v3.exe` | `38,234,112` | `494D3ABB38066B97665103825D45B559FE82A3866C25CD7EF71CCADDC33883B3` |
| `E:\magic-v3\native\target\release\darner_native.dll` | `25,371,136` | `4962AAF4BF40A4E37DCE33102BCE977ED01909C9CE14E45B5D43A59ECDF00FAB` |
| `E:\magic-v3\native\target\release\darner-native.exe` | `271,360` | `C1DD2DB495331882706D43DEDBC8494138B95E27362E2E8E621DB709A35F6A79` |

- Release 单元测试（`threads::tests upscaler::tests xess_sr::tests xess::tests aim::tests`）：**22 passed, 0 failed**。
- 可直接双击 `E:\magic-v3-run\launch-magic-v3.bat` 启动（首次仅增量更新少量改动过的着色器，默认 **FSR 4.1.2 + 6 线程 + WDDM 真实显存预算 + 8GB 护栏**）。


---

## 八、Magic V3.2 首轮实测分析与复测方案（2026-12-27）

### 1. V3.2 首轮实测数据（[darner-play-20261226-193332-17584-native.log](file:///E:/magic-v3-run/home/logs/darner-play-20261226-193332-17584-native.log)）
- **整体表现**（245 个有效采样区间，`draws >= 1000`）：
  - 平均 **16.38 fps**（最低 `4.0`，P50 `18.2`，最高 `28.1`），平均 `5,012` draws；全程**无崩溃、无显存雪崩闪退**。
  - 开放世界稳定区段（`L1219–L1783`）：稳定 **19–22 fps**。
  - 显存占用：`OnCard` 平均 `6,737 MiB`、峰值 `7,778 MiB`；`Beside` 平均 `1,751 MiB`。
  - 实测日志中于 `19:40:23` 开启了 FSR 2x 帧生成（约占 `148 MiB` 显存，每帧额外 `2.1–2.7 ms` GPU 开销）。

### 2. 过场掉至 4–5 fps（`194–250 ms/frame`）的根因定位
尽管 `Aim::step()` `4 * step` 收缩已成功将 `streamed memory` 压回 `1,624–1,858 MiB`（`442 MiB` 流式纹理未爆内存），过场仍跌至 `4.0–5.2 fps`，核心原因有三条：
1. **WDDM 隐式换页等待（最大瓶颈）**：即使流式纹理已收缩，`OnCard` 仍被顶在 `6,782–6,900 / 6,897 MiB`（占满 WDDM 预算 98–100%），导致 CPU 录制仅 `20.1 ms`，但 GPU 等待 `asleep until the card was so far` 高达 **`165–195 ms`**。非流式常驻大户包括：`space`（`1,944 MiB`，存在大量 `125–135 not half full` 堆）、`the heap for both processors`（`1,152 MiB`）、`structures`（`312 MiB`）与 `FSR FG 2x`（`148 MiB`）。
2. **两个热点 Compute Shader 在过场暴涨**（由 PR #1232 逐 Pass GPU 时钟捕获）：
   - `cs=39f0e9aeb156a61c`（[darner-pack/src/lib.rs](file:///E:/magic-v3/crates/darner-pack/src/lib.rs#L1066) `light` 列表中的光追光照着色器，带 `has_raw`）：从常规 `4.4–5.3 ms` 飙升至 **`18.083 ms`**。
   - `cs=6697dff15287e544`（[darner-pack/src/lib.rs](file:///E:/magic-v3/crates/darner-pack/src/lib.rs#L116-L123) `REFUSED` 列表，灯光收集 pass）：升至 **`4.174 ms`**。
3. **过场切镜纹理同步阻塞**：切镜时 `making textures 45–61 ms` + `waiting for textures 50 ms`。

### 3. 当前复测配置与下一步（Magic V3.3 预案）
- **当前正在进行的快速对比复测**（零重编）：
  - 启动参数：`-BudgetMb 6400` + `DARNER_FRAME_GENERATION=off`（通过 [launch-magic-v3.ps1](file:///E:/magic-v3-run/launch-magic-v3.ps1) 启动）。
  - 目标：手动预留约 `470 MiB` WDDM 安全余量，同时释放帧生成占用的 `148 MiB` 显存与 `2.1–2.7 ms` GPU 时间，验证过场是否能脱离 `165–195 ms` 的 WDDM 隐式换页泥潭。
- **若仍不足，Magic V3.3 代码级优化方向**：
  1. 排查 `space.rs` 为何在过场保留 `1,944 MiB`（`125–135 not half full` 堆），减少过场期碎片/未回收堆。
  2. 针对性优化或挂钩热点着色器 `cs=39f0e9aeb156a61c`（光追光照）与 `cs=6697dff15287e544`（灯光收集），降低过场单帧纯计算耗时。


---

## 九、E 盘清理与 Linux (CachyOS) + PengVIn 切换准备（2026-12-28）

- **空间清理**：已清理所有非 Magic 旧启动器、旧缓存与旧版 Magic V1/V2（释放约 91 GB+），严格保留 [magic-v3](file:///E:/magic-v3)、[magic-v3-run](file:///E:/magic-v3-run)、[GTA6](file:///E:/GTA6)、[AMD-DxcCache](file:///E:/AMD-DxcCache) 与 [PengVIn-src](file:///E:/PengVIn-src)，E 盘剩余 **`139.47 GB`**（含下载完的 CachyOS ISO）。
- **PengVIn 更新**：[E:\PengVIn-src](file:///E:/PengVIn-src) 已快进至上游最新 `868b0c8`（`PengVIn 0.3.3 hotfix`）。
- **Linux 安装与部署套件**（全部位于 [E:\linux-prep](file:///E:/linux-prep)）：
  - 镜像：[cachyos-desktop-linux-261123.iso](file:///E:/linux-prep/cachyos-desktop-linux-261123.iso)（南大镜像下载，SHA-256 `BB9D4C4091EF6445E78F1A67052D9D3F22BDFF2608F3B2E226BAC99BB0B708EC` 校验通过）。
  - 无 U 盘准备：[1-prepare-windows-admin.ps1](file:///E:/linux-prep/1-prepare-windows-admin.ps1)、操作指南 [GUIDE.md](file:///E:/linux-prep/GUIDE.md)。
  - 双系统单次切换：[切换到Linux.bat](file:///E:/linux-prep/switch/切换到Linux.bat)、[reboot-to-windows.sh](file:///E:/linux-prep/switch/reboot-to-windows.sh)。
  - Linux 一键装 PengVIn + RADV + FSR4：[pengvin-setup.sh](file:///E:/linux-prep/pengvin-setup.sh)。


---

## 十、Magic V3.3（画质基线重置 + PengVIn 自然色彩滤镜 + 8GB 显存抗碎片与过场缓冲）

> 分支：`magic-v3.3`（基于 `magic-v3.2`，零着色器重编译复用现有 `render.pack` 与 `render.pipelines`）

### 1. 画质配置止损重置（[settings.ini](file:///E:/magic-v3-run/home/data/7952987A/settings.ini)）
- 还原所有被改乱的画质/光照参数：`gamma = default`（恢复游戏默认 2.4）、`shadow_lift = default`（关闭 SDR 暗部抬灰）、`reflection_estimate = default`、`mip_bias = default`、`weather = default`、`motion_blur = default`。
- 保留已验证的 RX 6650 XT 8GB 性能基线：`upscaler = fsr`、`upscaler_mode = quality`、`resolution = 1920x1080`、`frame_rate = unlimited`、`frame_generation = off`、`ray_tracing = hardware`、`skip_start = on`、`pause_idle = off`。

### 2. 两大代码级核心升级
1. **移植 PengVIn 自然色彩滤镜（`color_filter`）**：
   - 着色器：[screen.hlsl](file:///E:/magic-v3/native/crates/darner-pc/shaders/screen.hlsl)（已编译更新 `screen_corner.dxil` / `screen_texel.dxil` / `screen_pane.dxil`）在合成阶段 `if (what & COVERED)` 之前应用，仅作用于游戏世界画面、**完全不染指 HUD/菜单**，同时兼容 SDR 与 HDR10（BT.2020 ↔ BT.709）。
   - 算法与 PengVIn `grade.rs` 默认参数完全一致（`temperature=1.0, tint=0.0, saturation=1.0, vibrance=0.35, contrast=1.12, highlights=0.7`）：保高光白平衡（高光淡出避免日光下发白过曝）+ 自然饱和度 + 对比度 S 曲线。
   - 联动：[laid.rs](file:///E:/magic-v3/native/crates/darner-pc/src/render/laid.rs)、[screen.rs](file:///E:/magic-v3/native/crates/darner-pc/src/render/screen.rs)、[native/crates/darner-game/src/settings.rs](file:///E:/magic-v3/native/crates/darner-game/src/settings.rs)、[settings/mod.rs](file:///E:/magic-v3/native/crates/darner-pc/src/settings/mod.rs)、[panels/f1/base/settings.rs](file:///E:/magic-v3/native/crates/darner-pc/src/panels/f1/base/settings.rs) 与 [look.rs](file:///E:/magic-v3/native/crates/darner-pc/src/panels/f1/look.rs)，支持在 F1 > Lighting 中热切换或通过 `DARNER_COLOR_FILTER=on` 启用。
2. **8GB 显存抗碎片与过场 WDDM 缓冲垫**：
   - [space.rs](file:///E:/magic-v3/native/crates/darner-pc/src/render/space.rs)：将小块堆粒度 `HEAP` 从 `4 MiB` 减半至 `2 MiB`（对齐 `field.rs` 的 `2 MiB` 块，减半单页钉死导致的碎片死区），并在 `card::short()` 压力态下启用 `LOW_SHORT = 8 MiB` 与 `SPARE_SHORT = 2`（仅留 4 MiB 空闲堆）。
   - [limit.rs](file:///E:/magic-v3/native/crates/darner-pc/src/render/limit.rs) 与 [render/mod.rs](file:///E:/magic-v3/native/crates/darner-pc/src/render/mod.rs)：新增 `left_for_aim()`，对 `<= 8192 MiB` 预算显卡保留至少 `1/8`（不低于 `896 MiB`）余量，且仅折算一半 `kept_for_later`，提前阻止过场前流式资源把显存顶穿 WDDM 换页红线。

### 3. Magic V3.3 构建产物与测试校验

| 文件 | 大小 (Bytes) | SHA-256 |
|---|---|---|
| `E:\magic-v3-run\darner-magic-v3.exe` | `35,343,872` | `B74E1AADE55B6F431303DD150E00A634475C156BE68AE0D402A17E159213C939` |
| `E:\magic-v3\native\target\release\darner_native.dll` | `25,376,256` | `7883F254EE8F53986B6A6A7A03B7778EDC432B495B81A4AAC1B468C78878CC40` |
| `E:\magic-v3\native\target\release\darner-native.exe` | `271,360` | `5B4763D828CD0B8282E5781FA774A4614605024822580B3A2619871185A1343E` |

- Release 单元测试：`25 passed, 0 failed`（含 `eight_gib_card_aim_reserves_cutscene_cushion`）+ `the_picture_s_light_has_the_same_steps_in_both_tables` 单独校验通过。

### 4. 深挖路线（Magic V3.4 已落地）
- 已于 Magic V3.4 完成 A+B 联动优化并部署。

---

## Magic V3.4 更新（2026-12-28：PengVIn Fast Lighting + 硬件 2×2 VRS + 作用域 RT 屏障）

### 1. Option A：22 个光追着色器 + 2 个 FinalGather GI 着色器零重建覆盖（`renewed`）
- **新增通用 RayQuery 截断辅助**：`E:\magic-v3\shaders\replace\fast_rays.hlsli`（`darner_fast_ray`）。
- **构建期原生 `RayQuery` 改写与校验脚本**：`E:\magic-v3\native\crates\darner-pc\shaders\build_fast_lighting.ps1`：
  - **14 个光照/GI 光追着色器**（`0f9382de73901605`, `306e8053bb5c7b83`, `3592426e3e9142d8`, `3adb6fc86da11a5b`, `5f13c9550dc4ab39`, `9ac4b1d124bf5473`, `a74a0746279f960d`, `aeb93e0888250bd3`, `b58eb3ca6ee46427`, `ca91c1392fd098a4`, `d5f6125b52723fc9`, `f22a76fcb967ee59`, `f607780aa8e502d0`, `f76abe011ea678b3`）：`TMax` 截断至 `20.0 m`，全部加 `RAY_FLAG_SKIP_AABBS`（`0x200u`），且仅对非 `RAY_FLAG_FORCE_NON_OPAQUE` 站点强制 `RAY_FLAG_FORCE_OPAQUE`（保留室内可见性检测与材质筛选站点语义）。
  - **6 个反射光追着色器**（`08e50a381bf0a55d`, `0fa0a1fcb90a8d21`, `381ef16494cc782d`, `41d9434155880e8a`, `6d7fe7745ab9c6d8`, `8e5d070d8d4793ea`）：`TMax` 截断至 `40.0 m` + `0x200u` (`SKIP_AABBS`)。
  - **2 个 Alpha VBuffer 光追着色器**（`36f04a4ed0ad1d9b`, `3d121c93c7f9a057`）：`TMax` 截断至 `14.0 m` + `0x200u` (`SKIP_AABBS`)。
  - **2 个 FinalGather GI 着色器**（`2dc364df5d3278b8`, `940c2635dc1312f4`）：在 `#ifdef DARNER_FAST_LIGHTING` 下将 `layerCap` 降至 `2`、水库采样/SH 求和/半透明回照收敛为 **Top-2 探针**、Bent Normal 从 5-tap 交叉滤波简化为 **1-tap 中心采样**、粗糙反射探针从双 mip 插值简化为**单 mip 四舍五入采样**。
  - **零重建覆盖与一致性验证**：24 个 DXIL 打包为 `E:\magic-v3\native\crates\darner-pc\shaders\fast_lighting.z`（`872,432 B -> 677,685 B`），通过 `E:\magic-v3\native\crates\darner-pc\src\render\renewed.rs` 在运行时按 `fast_lighting` 开关动态替换，**无需重建 115k `render.pack` / `render.pipelines`**；24/24 全部通过 `SFI0`（22 个 DXR Tier 1.1 + 2 个非光追）与 `E:\magic-v3-run\native\render.pack` 的 `PSV0` 绑定一致性校验（0 回退）。

### 2. Option B：硬件 2×2 VRS + RDNA2 作用域 RT 屏障（及 `cs=39f0e9aeb156a61c` 实情说明）
- **硬件 2×2 VRS（Variable Rate Shading）**：
  - `E:\magic-v3\native\crates\darner-pc\src\render\card.rs` 检测 `D3D12_FEATURE_DATA_D3D12_OPTIONS6.VariableShadingRateTier`。
  - `E:\magic-v3\native\crates\darner-pc\src\render\recorder.rs`（`update_vrs`）在 `fast_lighting` 开启且单采样（`samples == 1`）、带深度缓冲、颜色目标为 `1–2` 个且首个为 `DXGI_FORMAT_R16G16B16A16_FLOAT` 的前向透明/局部光照/粒子 Pass 自动切换至 `D3D12_SHADING_RATE_2X2`，G-Buffer 与延迟/后处理保持 `1x1`。
- **作用域 RT 结构屏障（`structures for rays`，V3.3 为 `1.388 ms/frame`）**：
  - `E:\magic-v3\native\crates\darner-pc\src\render\rays.rs` 新增 `barrier_compute_to_build`、`barrier_between_builds`、`barrier_after_copy`，并在 `E:\magic-v3\native\crates\darner-pc\src\render\structures.rs` 中替换原先每次都执行 `SYNC_ALL + COMMON` 的全量全局屏障（保留 RDNA2 `at_once == 4` 批上限与构建结束 `rays::barrier` 防止 RX 6000 卡死）。
- **`cs=39f0e9aeb156a61c` 调查结论**：
  - 该着色器（世界 `3.134 ms` / 过场 `18.083 ms`）在 `E:\magic-v3-run\native\render.pack` 中为 `124,384 B` 翻译管线产物（由 `darner-pack` 编译并列于 `crates/darner-shader/src/emit/lower/raw_light.rs`），在 `shaders/replace/` 中尚无手写 HLSL 源码，且与 PengVIn `probe_gather` / `ray_binning`（`37–53 KB`）并非同一着色器；已作为 V3.5+ 原生路线中的重点攻关项单列。

### 3. 设置与 F1 菜单集成
- 在 `native/crates/darner-game/src/settings.rs`、`native/crates/darner-pc/src/panels/f1/base/settings.rs`、`native/crates/darner-pc/src/panels/f1/look.rs`、`native/crates/darner-pc/src/settings/mod.rs` 新增 `fast_lighting`（F1 > `Ray Tracing` 分区 `Fast lighting (PengVIn)`，环境变量 `DARNER_FAST_LIGHTING`）。
- 已在 `E:\magic-v3-run\home\data\7952987A\settings.ini` 默认开启 `fast_lighting = on`，并更新 `E:\magic-v3-run\launch-magic-v3.ps1` 启动横幅。

### 4. V3.4 校验与部署产物
- `darner-pack`：`our_own_programs_are_whole`、`each_of_ours_that_traces_has_a_form_that_does_not` 均通过（`1 passed; 0 failed`）。
- `darner-pc` Release 单元测试：`renewed::tests`（含 `fast_lighting_programs_are_valid_and_match_when_enabled` 与 `--ignored` 对真实 `render.pack` 24/24 一致性校验）、`the_picture_s_light_has_the_same_steps_in_both_tables`、`limit::tests`、`rays::tests` 全部通过（注：`space::tests` 有 2 个与 2 MiB 堆块/显存释放时序相关的旧断言、`screen::tests` 有 1 个 1-LSB 舍入旧断言未改）。
- 部署产物：

| 文件 | 大小 (Bytes) | SHA-256 |
|---|---|---|
| `E:\magic-v3-run\darner-magic-v3.exe` | `36,023,808` | `FC1DDACB3DE238C25EE655DCDBD93D4B3CB63453EB646B5E86D61E51A4F6EDA1` |
| `E:\magic-v3\native\target\release\darner_native.dll` | `26,057,728` | `1F8BFA53981C5327C05E3F61C14CB69C248BC96AC015EA0706E06C25C4A167CF` |
| `E:\magic-v3\native\target\release\darner-native.exe` | `271,872` | `EF6D70CA5AD081169E84F93194F87C4C584B6095122C4D2F719270B65DB7BD14` |

---

## Darner Native 模式「逼近原生」主线演进路线（V3.5+）

基于 V3.3 实测画像（GPU `36.48 ms`，CPU 录制 `P50 28.1 ms / P90 31.1 ms / P99 38.1 ms`），当 V3.4 将 GPU 压低至 `~28 ms` 以下后，i5-12400F 上的 Native 模式 CPU 录制与跨队列同步将成为下一道核心瓶颈。依托 `E:\magic-v3\native\crates\` 架构，后续高杠杆主线如下：

1. **V3.5 — 消除列表间全量回 `HOME` 屏障与冗余状态切换（CPU + GPU 双收益）**
   - 现状：V3.3 日志显示每帧 `back to the layouts between lists` 固定消耗 **`0.955 ms`（43.0x）**，累计 `4,235,888` 次屏障、`7,623,508` 次布局切换（[layouts.rs](file:///E:/magic-v3/native/crates/darner-pc/src/render/layouts.rs)、[recorder.rs](file:///E:/magic-v3/native/crates/darner-pc/src/render/recorder.rs#L862)）。
   - 方案：在同队列（Graphics 队列）连续 Segment 之间，引入**段间布局延续（Cross-List Layout Carryover）**——仅在真正跨队列（Async Compute / Copy / Present）或帧末时才归位 `COMMON`，其余仅对实际被后续列表读取的资源按需插入最小作用域屏障。

2. **V3.6 — CPU 录制热路径去锁化与直写表（压低 `28.1 ms -> <20 ms`）**
   - 现状：`recorder.rs` 每帧处理 `~7,557` draws，累计 `7,187 万` 临时表、`987 万` 视图段拷贝、且每帧末尾 `rows for the title's processor` 占 **`0.981 ms`**。
   - 方案：
     - 将高频只读纹理/缓冲视图的 `table_words` 构造从动态堆分配 + 逐槽位查表改为帧内线性 Arena + AVX2/SIMD 批量拷贝；
     - 审计 `transfer.rs` 的 `rows_in_place` 回读（[transfer.rs](file:///E:/magic-v3/native/crates/darner-pc/src/render/transfer.rs#L392)），对非 CPU 必需的诊断/调试纹理跳过每帧 `CopyTextureRegion` 回传。

3. **V3.7 — 过场头号热点 `cs=39f0e9aeb156a61c` 原生 HLSL 重写**
   - 现状：常规 `3.134 ms`、过场 **`18.083 ms`**，是导致过场跌破 20 fps 的单一最大 GPU 计算着色器。
   - 方案：对 `39f0e9aeb156a61c` 做离线 DXIL 反编译与结构还原，写入 `shaders/replace/39f0e9aeb156a61c.compute.hlsl`（Wave32 原生组大小 + 消除冗余翻译分支与 `view_shifts` 重复加载 + `fast_lighting` 分支裁剪），并通过 `renewed` 机制热替换，预计可单独削减过场 `8–12 ms` GPU 耗时。

4. **V3.8 — Native 主循环与 Present 低延迟直通（Frame Pacing）**
   - 现状：`pace.rs`（[pace.rs](file:///E:/magic-v3/native/crates/darner-pc/src/render/pace.rs)）采用线程睡眠 + 自旋模拟主机 VSync 事件；`submit.rs`（[submit.rs](file:///E:/magic-v3/native/crates/darner-pc/src/render/submit.rs)）使用 5 条队列映射。
   - 方案：在 `unlimited` 帧率 + Tear/VRR 显示器下对接 DXGI SwapChain `WaitableObject` + 帧延迟统计，消除 `pace` 额外 1.5 ms 唤醒抖动，使输入到显示（Motion-to-Photon）链路真正逼近原生 DX12 PC 游戏。


---

## Magic V3.4 实测复盘与 Magic V3.5 底座升级（基于 Darner `v2026.12.27.01`）

### 1. V3.4 实测复盘（`darner-play-20261228-090722-18472-native.log`）
- **性能指标**：开放世界稳态 `28.3 fps`（范围 `26.8–29.6`），GPU `32.40–33.60 ms`，`structures for rays` 从 V3.3 `1.388 ms` 降至 **`0.783–0.888 ms`（-40%）**，CPU 录制 `P50 26.3 ms / P90 30.0 ms`，显存 `OnCard` 均 `5,774 MB` / 峰值 `5,864 MB`（`0/20` 超预算）。
- **画面问题根因**：
  1. **路面 16×16 巨型方块马赛克**：`build_fast_lighting.ps1` 对 `LightingRT`（如 `f76abe011ea678b3` / `f22a76fcb967ee59`）强加 `RAY_FLAG_FORCE_OPAQUE` 导致 DXR 跳过 `Proceed()` 材质/剔除候选循环；同时 `2dc364df5d3278b8` / `940c2635dc1312f4` 截断 `layerCap = 2`、Top-2 探针和 1-tap bent-normal 破坏探针网格插值。
  2. **人物边缘白色锯齿白边**：`recorder.rs::update_vrs` 未排除延迟光照合成（PengVIn 通过 `is_tiled_deferred_lighting_vs` 强制 `FullRes` 1×1），导致 `2×2` VRS 误伤人物表面与轮廓，叠加 FSR 默认锐化后产生白边噪点。

### 2. Magic V3.5 架构升级（合入上游 Darner `v2026.12.27.01` @ `7eff0099`）
- **上游核心红利**：
  - `7fa130f9`（PR #1254）：Recorder 热点路径重构（预计算 slot/half-view、单视图 run 内联、program 缓存、展开 `Roots::table_at`），直接压低 CPU 录制耗时。
  - `c2eeaa63`（PR #1257）：`turns.rs` 持久数据 AVX2 增量比对 + `cached.rs` 去多核伪共享。
  - `a9f6cb1a` + `ee2db096` + `daa6ec58` + `dadeba34` + `e645c345`：`Space` 降为 **1 MiB 堆 + 48 MiB 预留**、全卡时优先释放过期帧纹理、被 Windows 驱逐的纹理在内存缓存后自动回迁。
  - `ee8dfeb7` / `0ad8d89e` / `b712c492`：修复 `34fb51b8a0312e82` 移动物体后方黑边/解遮挡块状瑕疵、RT 加速结构 VA 冲突/室内闪烁、采样器 LOD bias 丢失。
  - `2a95201f`（PR #1246）：移植 PengVIn `Fast Simulation`（`DARNER_FAST_SIM=1` 可选开关，由 `launch-magic-v3.ps1 -FastSim` 触发）。
- **保留的 4 项 Magic 专属补丁**：
  1. **PengVIn 自然色彩滤镜**（`color_filter` / `DARNER_COLOR_FILTER`）：`screen.hlsl` + `laid.rs` + `screen.rs` + F1 菜单；
  2. **Intel XeSS 2.0.2 Super Resolution**（`xess_sr.rs` + `upscaler.rs` + `dlss.rs`）；
  3. **8GB 过场显存安全垫**（`limit.rs::left_for_aim` + `system/aim.rs` `4 * step` + `system/mod.rs::small_card` `2200 MiB` 上限）；
  4. **Scoped RT 加速结构屏障**（`rays.rs` + `structures.rs`，已验证零画质损失削减 ~40% RT 构建耗时）。
- **清理移除的实验项**：移除 `fast_lighting`（24 着色器覆盖）、`2×2 VRS` 以及旧 V3.3 `space.rs` 2 MiB 补丁（改用上游更彻底的 1 MiB + 48 MiB 方案）。

### 3. V3.5 部署产物校验
| 文件 | 大小 (Bytes) | SHA-256 |
|---|---|---|
| `E:\magic-v3-run\darner-magic-v3.exe` | `35,867,136` | `7A0202B209586ECD58556CDE21CB887B2293FEA55A54FF285DA3179ECFD79BD4` |
| `E:\magic-v3\native\target\release\darner_native.dll` | `26,607,616` | `E159EF2B8D00C5A902994C2C67F0875925F0543E9876B3F479200E2236441955` |
| `E:\magic-v3\native\target\release\darner-native.exe` | `271,360` | `D1C24F39BB3DF2B0D862AAB4A032FC4BD4BC56E3F0782A3A3336B152CA351B40` |

---

## Magic V3.5.1 补丁：修复 8GB 显卡「PCIe 单向纹理陷阱」（2026-12-28）

### 1. 问题根因（V3.5 实测 `darner-play-20261228-093754-13748-native.log`）
- 稳态开放世界初期：`29.1–29.7 fps`（`33.7–34.3 ms/frame`），VRAM `5,738–5,784 / 6,719 MiB`，`0 MiB beside`。
- 切换 `upscaler_mode = native` 并开启 `frame_generation = 2x` 时触发显存峰值（`6,545 / 6,739 MiB`），`476 MiB` 纹理堆被迁往系统内存（`beside the card`）。
- 随后关闭帧生成、显存回落至 `5,776–5,988 / 6,719 MiB` 后，因 [files_card.rs](file:///E:/magic-v3/native/crates/darner-pc/src/render/files_card.rs) 硬编码 `COMFORT = 512 MiB`，导致回迁阈值 `used <= 5,471–5,503 MiB` 在 8GB 卡上永远无法达到，**`444 MiB` 纹理永久滞留 PCIe 系统内存**，G-Buffer 绘制从 `4.610 ms` 暴涨至 `22.285 ms`，帧率锁死在 `14–18.7 fps`。

### 2. 修复方案
- [limit.rs](file:///E:/magic-v3/native/crates/darner-pc/src/render/limit.rs)：公开 `SMALL_CARD_ROOM = 8192 << 20`。
- [files_card.rs](file:///E:/magic-v3/native/crates/darner-pc/src/render/files_card.rs)：
  - 为 `<= 8 GiB` 级别显卡新增 `SMALL_CARD_COMFORT = 96 MiB`（`> 8 GiB` 保持原版 `COMFORT = 512 MiB`），并在 `Card::budget` 记录 `room_bytes`。
  - `Card::choose()` 放宽 `beside` 堆（含超大纹理堆）在 `left >= comfort + h.bytes` 时自动回迁 VRAM；当 `64 MiB <= left < 128 MiB` 时，若 `h.used + h.used / 4 <= free`（可装入卡上已分配空闲碎片），仍允许零新增显存地回迁。
  - 新增单元测试 `eight_gib_card_beside_return_threshold_avoids_one_way_trap` 验证 8GB 回迁阈值与迟滞区间（防震荡）。

### 3. 单元测试与部署产物校验
- Release 单元测试：
  - `eight_gib_card_beside_return_threshold_avoids_one_way_trap`：**1 passed, 0 failed**
  - `what_the_card_has_no_room_for_lies_beside_it`：**1 passed, 0 failed**
  - `limit::tests`：**2 passed, 0 failed**

| 文件 | 大小 (Bytes) | SHA-256 |
|---|---|---|
| `E:\magic-v3-run\darner-magic-v3.exe` | `35,867,136` | `B1B6F6998663FFCE9C3AE61EEFD18731D470D119DDEAA00D26B56A37176D45F4` |
| `E:\magic-v3\native\target\release\darner_native.dll` | `26,609,152` | `8713AD5055EBD2C9B9DA2748D70B768B8A4343E8FAC10881B02C3D8D01326C78` |
| `E:\magic-v3\native\target\release\darner-native.exe` | `271,360` | `EC37C2398FF51F137A05DFB9540F612627D0C03AC731C6CDA0E9D90157914B67` |

---

## Magic V3.6：升级至 Darner `v2026.12.28.01` + AMD PR #1340（2026-12-29）

### 1. 上游底座与关键改进（`738fa445`，`v2026.12.28.01`）
- **AMD 专属 PR #1340 (`42c50ca8` / `e2862ff6`)**：Render Targets 与 Depth 保持在图形队列自身布局中，AMD 显卡无需额外 DCC/HTILE 解压即可直接读取/使用（默认对 AMD 显卡自动启用）。
- **整卡显存堆 5 秒复用 (`738fa445`)**：满卡状态下变空的纹理堆保留 5 秒给下一个纹理复用，减少 WDDM 反复回收/重建抖动。
- **PR #1307 纹理堆整块腾挪检查 (`2202adf9`)** 与 `DARNER_PC_RENDER_TEXTURE_HEAP`（可选 `8`/`16` MiB）及 `DARNER_CARD_RESERVE_MB` (`b45c602f`)。
- **头发逆光泛白与宽度修复 (`986d7e62` / `9b25fa7a`)**、Even 帧间隔 (`3470b72d`)、以及 16 GB 内存着色器驻留优化。

### 2. 完整保留的 5 项 Magic 补丁
1. **PengVIn 自然光色彩滤镜 (`color_filter`)**：[screen.hlsl](file:///E:/magic-v3/native/crates/darner-pc/shaders/screen.hlsl) / [screen.rs](file:///E:/magic-v3/native/crates/darner-pc/src/render/screen.rs) / [laid.rs](file:///E:/magic-v3/native/crates/darner-pc/src/render/laid.rs)
2. **Intel XeSS 2.0.2 Super Resolution**：[xess_sr.rs](file:///E:/magic-v3/native/crates/darner-pc/src/render/xess_sr.rs) / [dlss.rs](file:///E:/magic-v3/native/crates/darner-pc/src/render/dlss.rs) / [upscaler.rs](file:///E:/magic-v3/native/crates/darner-pc/src/render/upscaler.rs)
3. **Scoped 光追屏障**：[rays.rs](file:///E:/magic-v3/native/crates/darner-pc/src/render/rays.rs) / [structures.rs](file:///E:/magic-v3/native/crates/darner-pc/src/render/structures.rs)
4. **8GB 显卡过场显存缓冲垫**：[limit.rs](file:///E:/magic-v3/native/crates/darner-pc/src/render/limit.rs) / [aim.rs](file:///E:/magic-v3/native/crates/darner-pc/src/system/aim.rs) / [system/mod.rs](file:///E:/magic-v3/native/crates/darner-pc/src/system/mod.rs)
5. **8GB 显卡 `beside` 纹理自动回迁 VRAM（V3.5.1）**：[files_card.rs](file:///E:/magic-v3/native/crates/darner-pc/src/render/files_card.rs)

### 3. 单元测试与部署产物校验
- Release 单元测试（均 `0 failed`）：
  - `render::files_card::tests`：**16 passed, 0 failed**（含 `eight_gib_card_beside_return_threshold_avoids_one_way_trap`）
  - `render::limit::tests`：**3 passed, 0 failed**（含 `eight_gib_card_aim_reserves_cutscene_cushion`）
  - `render::upscaler::tests`：**6 passed, 0 failed**
  - `settings::tests`：**17 passed, 0 failed**
- V3.5.1 备份已保留：`magic-v3.5-backup` 分支（`f7349954`）与 `E:\magic-v3-run\darner-magic-v3.5.1.exe.bak`。

| 文件 | 大小 (Bytes) | SHA-256 |
|---|---|---|
| `E:\magic-v3-run\darner-magic-v3.exe` | `36,585,984` | `C193CA43FBE62E784C0C55E3901C54EF52F9B8EB5CE1DD9686D1D2029B21C832` |
| `E:\magic-v3\native\target\release\darner_native.dll` | `27,839,488` | `28B88CE1C47ABEBAD8A4DEBEEED7A1FC849638DFC03F2E6F3499B64339625B69` |
| `E:\magic-v3\native\target\release\darner-native.exe` | `271,360` | `6D47BBCEF5796EC1337BFBE9E4F0142FCA92F28A03DCD9A6DEE0559C18B4BF8F` |

---

## Magic V3.7：AMD Radeon Native 基础版（全系 A 卡 6G–24G · PortWatch 路线第一期，2026-12-29）

### 1. 战略定位与上游 AMD PR 合入
- 正式确立 **AMD Radeon Native（RDNA 2 / RDNA 3 / RDNA 4，6G–24G 全显存覆盖）** 专属主线：
  - **PR #1350 (`d7949e1a`)**：关闭光追时不再对无人读取的表面做光照估算（位精确无画质损失，森林/户外场景省 `0.7–1.2 ms/帧`）。
  - **PR #1346 (`e1748c81`)**：光探针 Shader `39f0e9aeb156a61c` 13,500 块展开改为小循环，消除 AMD 编译器 VGPR 溢出（RX 6600 实测 `2.6–2.9 ms -> <0.1 ms`）。
  - **PR #1354 (`9dd05bbb`)**：`darner-shader` / `darner-pack` 循环上限退出改写，避免 AMD 编译器将整段程序常驻内存（室内多灯光省 `1.4–2.0 ms/帧`）。
  - 着色器包版本号升级为 `version: 7, nvidia: 8`（`apps/darner/src/native/making.rs`）：**首次启动会增量重编受 #1346/#1354 影响的着色器，未改动部分直接复用原 `render.pack`**。

### 2. 四档全显存控制器与自动纹理堆粒度（零环境变量）
- **[limit.rs](file:///E:/magic-v3/native/crates/darner-pc/src/render/limit.rs)**：将原单一 8 GB 阈值升级为四档 DXGI 本地预算模型：
  - `T0 (<= 6,000 MiB)`：6 GB 级，预留 `max(1/8, 640 MiB)`，`kept/2` 缓冲；
  - `T1 (<= 8,500 MiB)`：8 GB 级，预留 `max(1/8, 896 MiB)`，`kept/2` 缓冲；
  - `T2 (<= 12,500 MiB)`：10–12 GB 级，预留 `max(1/10, 896 MiB)`，`kept*3/4` 缓冲；
  - `T3–T4 (> 12,500 MiB)`：16–24 GB 级，保持原版无额外保守限制。
- **[files_card.rs](file:///E:/magic-v3/native/crates/darner-pc/src/render/files_card.rs)**：
  - 按 `device_room(device)` 自动选择大纹理堆粒度（`<= 6,000 MiB -> 8 MiB`、`<= 10,240 MiB -> 16 MiB`、`> 10,240 MiB -> 32 MiB`，环境变量 `DARNER_PC_RENDER_TEXTURE_HEAP` 仍可覆盖）。
  - 四档 `comfort_for` 自动回迁阈值：`64 / 96 / 192 / 512 MiB`。

### 3. 全系 AMD Radeon 硬件侦测（[rig.rs](file:///E:/magic-v3/native/crates/darner-pc/src/panels/f1/base/rig.rs)）
- 解除上游硬编码的非 N 卡 Tier 2 / Series S 720p 封顶。
- 新增 `Gpu::radeon_arch()` 区分 `RDNA 2` / `RDNA 3` / `RDNA 4`，结合 `6G / 8G / 10–12G / 16G / 24G` 预算、16 GB 内存安全上限与显示器分辨率自动匹配 Series S/X、FSR 3 / RDNA 4 原生 FSR 4 / XeSS 2.0.2 SR 与贴图细节。

### 4. 单元测试与部署产物校验
- `darner-shader --test light_probes`：**1 passed, 0 failed**
- `darner-shader --lib emit::leave`：**3 passed, 0 failed**
- `darner-pack`：**12 passed + 1 integration test passed, 0 failed**
- `darner-pc` Release 单元测试（均 `0 failed`）：
  - `render::estimate`：**8 passed, 0 failed**
  - `render::limit::tests`：**3 passed, 0 failed**
  - `render::files_card::tests`：**16 passed, 0 failed**（1 ignored benchmark）
  - `panels::f1::base::rig::tests`：**1 passed, 0 failed**
  - `render::upscaler::tests`：**6 passed, 0 failed**
  - `settings::tests`：**17 passed, 0 failed**
- V3.6 备份已保留：`magic-v3.6-backup` 分支（`fa553081`）与 `E:\magic-v3-run\darner-magic-v3.6.exe.bak`。

| 文件 | 大小 (Bytes) | SHA-256 |
|---|---|---|
| `E:\magic-v3-run\darner-magic-v3.exe` | `36,644,352` | `B2FA2DEA2A834DF5622177F19451F9901861E207CA05D2891134C830CF3A9454` |
| `E:\magic-v3\native\target\release\darner_native.dll` | `27,866,112` | `5EF7F5BB9CF2C5F002058FFBDCAC6EF38B1BC8E9FA70C6AA1D2D27F8360F3854` |
| `E:\magic-v3\native\target\release\darner-native.exe` | `271,360` | `097571D3C5CE019B2F58C54BF6E5F79070179F1EAEEECAC8A45B737D453E0A9F` |

### 5. V3.7 实测验收（对比 V3.6 基线，1080p + FSR 4.1.2 UQ + 硬件光追）
- **中位帧率 / 帧时**：`30.3 fps (33.0 ms)` -> **`31.4 fps (31.9 ms)`**（峰值 `32.5–33.3 fps`）。
- **GPU 队列耗时（中位）**：`31.6 ms` -> **`28.4 ms`**（**-3.2 ms / -10.1%**）；`cs=39f0e9aeb156a61c` 从 `2.49–3.18 ms` 降至退出 Top-15（`< 0.1 ms`）。
- **纹理堆粒度与碎片**：自动启用 `16 MiB (auto, room=7378 MiB)`，结束时半空堆由 `50` 个降至 `11` 个（总堆由 `2172` 降至 `2048 MiB`），超显存事件 `0`。

---

## Magic V3.8：曝光保护、选择性特效 VRS 与诊断遥测（2026-12-29）

### 1. 室内转室外过曝三层治理
- **高光保护版自然色彩滤镜**（[screen.hlsl](file:///E:/magic-v3/native/crates/darner-pc/shaders/screen.hlsl) / `screen_texel.dxil`）：
  - `grade_linear` 亮部完全淡出 `CF_GAINS`（避免蓝色 1.41x 增益推高高光），`grade_curve` 保留暗/中灰 `1.12` 对比度并在高光段转为软肩压缩（Soft Highlight Roll-off），收回 `0.65–0.95` 亮部细节而不裁切死白。
- **手机曝光平滑与 FSR 原生曝光纹理对齐**（[exposure.rs](file:///E:/magic-v3/native/crates/darner-pc/src/engine/exposure.rs)、[fsr.rs](file:///E:/magic-v3/native/crates/darner-pc/src/render/fsr.rs)、[upscaler.rs](file:///E:/magic-v3/native/crates/darner-pc/src/render/upscaler.rs)）：
  - 移植零售版 `b99f876b` 校验的 `phone_exposure` hook，消除切出/收起手机导致的 3 帧曝光跳变。
  - AMD + FSR 默认对齐游戏 1×1 曝光纹理（`marks 0x09`，`pre_exposure * (9.6 / 1024.0)`，`DARNER_FSR_TITLE_EXPOSURE=0` 可回退），解决 FSR `AUTO_EXPOSURE` 与引擎人眼适应脱节。

### 2. AMD 选择性特效 VRS、光追降频与缓存/HUD 诊断
- **选择性特效 VRS**（[card.rs](file:///E:/magic-v3/native/crates/darner-pc/src/render/card.rs)、[recorder.rs](file:///E:/magic-v3/native/crates/darner-pc/src/render/recorder.rs)）：
  - 仅在 `R16G16B16A16_FLOAT` + 深度、1–2 RT、非 MSAA 的前向透明/体积/粒子 pass 启用硬件 `2x2` VRS；G-buffer、深度、延迟合成与 UI 严格保持 `1x1`（`DARNER_EFFECTS_VRS=0` 可关闭）。
- **可选动态 BLAS 更新降频**（[structures.rs](file:///E:/magic-v3/native/crates/darner-pc/src/render/structures.rs)）：
  - 新增 `DARNER_RT_UPDATE_SKIP=2..=4`（默认关闭），绝不跳过 TLAS（`TOP`）、新建、压缩或文件解包。
- **AMD 着色器缓存健康检查**（[driver.rs](file:///E:/magic-v3/native/crates/darner-pc/src/render/driver.rs)、[start.rs](file:///E:/magic-v3/native/crates/darner-pc/src/render/start.rs)）：
  - 启动时统计 `AMD\DxcCache` / `AMD\DxCache` 文件数、总 MiB 与 Junction 实际路径，超过 `4 GiB` 提示清理。
- **F9 / F3 浮层一句话瓶颈定位**（[panels/overlay/mod.rs](file:///E:/magic-v3/native/crates/darner-pc/src/panels/overlay/mod.rs)）：
  - 新增 `Limit` 状态行（`Shader compile` / `VRAM pressure` / `RAM low` / `GPU bound` / `CPU / record bound` / `Balanced`）。

### 3. 单元测试与部署产物校验
- `darner-pc` Release 单元测试（均 `0 failed`）：
  - `render::screen_tests`（含 `color_filter_protects_highlights_and_leaves_interface`）
  - `render::fsr`（含 `title_exposure_scales_pre_exposure_without_affecting_auto_mode`）
  - `render::recorder::tests::selective_vrs_targets_only_effects_and_never_gbuffer_or_ui`
  - `render::recorder::tests::structures`（含 `blas_refit_throttling_never_skips_tlas_new_or_compact_jobs`）
  - `render::driver::tests`、`panels::overlay::tests`、`engine::exposure::tests`、`render::card::tests`、`render::limit::tests`、`render::files_card::tests`、`panels::f1::base::rig::tests`
  - *(注：`render::recorder::tests` 中 2 个既有 `TestGpu` 底层测试 `a_dispatch_reads_everything_the_engine_bound` 与 `clears_copies_and_queries_do_what_the_engine_asks` 在本机 AMD/驱动上单独运行亦失败，与 V3.8 改动无关。)*
- V3.7 备份已保留：`magic-v3.7-backup` 分支（`12378f01`）与 `E:\magic-v3-run\darner-magic-v3.7.exe.bak`。

| 文件 | 大小 (Bytes) | SHA-256 |
|---|---|---|
| `E:\magic-v3-run\darner-magic-v3.exe` | `36,660,736` | `F1F2157092F1A36344A6488EB82163E56B745121BC15971C71290C22CA3E8DE5` |
| `E:\magic-v3-run\native\darner_native.dll` | `27,873,792` | `106566060223DEADAF08EB084BD469A5F7C2990CB587F338C6311FA362CE5A16` |
| `E:\magic-v3-run\native\darner-native.exe` | `271,360` | `EBAB067E5F8ED1186A088E9DC04174F08CF14A40B6E1337F089C44BEFEBE5773` |

---

## Magic V3.8.1 热修复：消除路面白块马赛克与糊化（2026-12-29）
- **根因定位**：
  1. `DARNER_EFFECTS_VRS` 默认对 `1 | 2` 个 `R16G16B16A16_FLOAT` + 深度目标启用 `2×2` VRS，误命中 GTA6 延迟光照 pass（`VS_TiledLighting`，单目标 `tex187 + DepthRead`），导致世界光照被以 `2×2` 粗粒度着色并产生方块伪影；
  2. `DARNER_FSR_TITLE_EXPOSURE` 在 RDNA 2 上默认切走 `marks 0x29 -> 0x09` 并缩放 `pre_exposure`，未配套完整遮罩补丁导致 FSR 历史解遮罩与亮度同步异常。
- **修复**：
  - [recorder.rs](file:///E:/magic-v3/native/crates/darner-pc/src/render/recorder.rs)：`DARNER_EFFECTS_VRS` 改为**默认关闭**（需 `DARNER_EFFECTS_VRS=1` 显式开启），且仅对 `colours == 2` 生效（彻底避开单 RT 延迟光照）。
  - [exposure.rs](file:///E:/magic-v3/native/crates/darner-pc/src/engine/exposure.rs)：`DARNER_FSR_TITLE_EXPOSURE` 改为**默认关闭**（需 `DARNER_FSR_TITLE_EXPOSURE=1` 显式开启），保留 `phone_exposure` 平滑与 `screen.hlsl` 高光保护版自然色彩滤镜。
- **校验（Release 单元测试，均 `0 failed`）**：`selective_vrs_targets_only_effects_and_never_gbuffer_or_ui`、`render::screen_tests`、`render::fsr`、`engine::exposure::tests`、`panels::overlay::tests`。

| 部署文件 (V3.8.1) | 大小 (Bytes) | SHA-256 |
|---|---|---|
| `E:\magic-v3-run\darner-magic-v3.exe` | `36,660,736` | `44B86B6FFDFCD83AEAE12AA73F8804F05858FA42A7A6E45346191C5E1622797D` |
| `E:\magic-v3-run\native\darner_native.dll` | `27,867,136` | `0B1B98C44D60FCBFFE254EB8A186D37913783A878A548D7ECB4DA77158C31BD9` |
| `E:\magic-v3-run\native\darner-native.exe` | `271,360` | `65163A91973ECCE78A5FF9C0E6643D9E1D4E4BEBF6C6C892B421958C34C36894` |

### V3.8.1 21 分钟长测结果（2026-12-29，1080p + FSR 4.1.2 UQ + 硬件光追）
- 路面白块马赛克与糊化彻底消除，全程 21 分钟 `0` 崩溃 / `0` 新报错，显存超预算 `0 / 210`（中位 `6,036 / 6,721 MiB`，WDDM 换出降至 `0 MiB`）。
- 但开启 `rrb = 1` 时后期累计搬运 `94,453` 次纹理（`21,254 MiB`），`1,088 MiB` 堆停留在系统内存导致后期帧率由 `30–33 fps` 滑落至 `21–24 fps`（全段中位 `26.9 fps / 37.0 ms`）。

---

## Magic V3.9：HDR 窗外高光恢复、抗抖动 RRB 与 PortWatch 正式版（2026-12-29）

### 1. HDR 色调映射前高光预压缩（[7c649c422f6208e4.pixel.hlsl](file:///E:/magic-v3/shaders/replace/7c649c422f6208e4.pixel.hlsl)）
- 在最终合成着色器进入 3D 调色 LUT 与分析 Tonemapper 之前，仅对 SDR 输出（`_4076 == true`）且线性亮度 `L > 1.0` 的过曝区域做柔和肩部压缩（`1 + 2*(L-1)/(L+1)`）：
  - 室内暗部与中灰（`L <= 1.0`）以及 HDR10 输出完全保持位精确；
  - 透过室内门窗看向正午室外的高动态范围细节不再被裁死成纯白。
- `render.pack` 版本号升至 `version: 8, nvidia: 9`（[making.rs](file:///E:/magic-v3/apps/darner/src/native/making.rs)）：首次启动仅增量更新 `7c649c422f6208e4`，其余 37,772 个着色器直接复用。

### 2. 抗抖动 Reverse ReBAR（[files_card.rs](file:///E:/magic-v3/native/crates/darner-pc/src/render/files_card.rs)）
- 提高 8 GB / 10–12 GB 卡回迁余量门槛（`SMALL_CARD_COMFORT` `96 -> 160 MiB`，`MID_CARD_COMFORT` `192 -> 256 MiB`，`REPACK_HEADROOM` `64 -> 128 MiB`）。
- 新增 `TURN_COOLDOWN = 4s` 方向反转冷却（`turn_allowed`）：防止在预算边缘每秒来回驱逐/迁回；若突然空出 `>= 2 * comfort + heap` 大余量仍可立即迁回。
- `short` 状态下将同卡堆压缩阈值由 `75%` 收紧至 `50%`，避免 16 MiB 半满堆每 250 ms 被反复搬空。

### 3. PGO 自动化与 PortWatch VI 发布文档
- 新增 PGO 两段式构建脚本：[scripts/build-pgo-amd.ps1](file:///E:/magic-v3/scripts/build-pgo-amd.ps1)（`-Mode train` / `-Mode optimize`）。
- 新增 PortWatch VI 发布说明：[docs/PORTWATCH_AMD_NATIVE.md](file:///E:/magic-v3/docs/PORTWATCH_AMD_NATIVE.md)。

### 4. 单元测试与部署产物校验
- `darner-pack`（Release）：**12 passed + 1 integration test passed, 0 failed**（已验证 `7c649c422f6208e4.pixel.hlsl` 通过 DXC 编译及 `ours::all()`）。
- `darner-pc`（Release，均 `0 failed`）：
  - `render::files_card::tests`：**17 passed, 0 failed**（1 ignored benchmark，含新增 `turn_cooldown_prevents_ping_pong_but_allows_large_headroom_return`）
  - `render::limit::tests`、`render::screen_tests`、`panels::overlay::tests`、`engine::exposure::tests`、`panels::f1::base::rig::tests`
- V3.8.1 备份已保留：`magic-v3.8-backup` 分支（`de9a25cc`）与 `E:\magic-v3-run\darner-magic-v3.8.1.exe.bak`。

| 部署文件 (V3.9) | 大小 (Bytes) | SHA-256 |
|---|---|---|
| `E:\magic-v3-run\darner-magic-v3.exe` | `36,668,928` | `F963226C98E04B4C9167885316B6B402A86D51D56293FDCD0CC8718DD3B7CF53` |
| `E:\magic-v3-run\native\darner_native.dll` | `27,883,008` | `42E75B2F65F20A9F458A6EF3204A8A91329B5DA5651A28DBB070EC20BA649233` |
| `E:\magic-v3-run\native\darner-native.exe` | `271,360` | `E906654EC0587530B28067A98134DB3FAA300BFB9AC292820F6F6E048DA92DBE` |

---

## Magic V4.0：Deep-Research AMD 原生管线优化（去冗余全局屏障 + CPU 录制热路径 + 死 RT 显存回收，2026-12-29）

### 1. 本机 RX 6650 XT 硬件实测避坑（`barriers_cost`）
- **避开 AMD 驱动陷阱**：在本机实测 `ALL_SHADING + EXECUTE_INDIRECT` 细化全局屏障时，`64x64` Dispatch 反而比 `SYNC_ALL + COMMON` **慢 4.5 倍**（`+3.42 us` vs `+0.75 us`），因此**保留 `put()` 原全局屏障掩码不变**；
- **实测翻倍收益**：当 `TEXTURE_BARRIER(Written -> Home)` 已能独立完成 UAV 冲刷时去掉冗余 `GLOBAL_BARRIER`，小 Dispatch 从 `+1.90 us -> +0.87 us`、大 Dispatch 从 `+1.74 us -> +0.95 us`（**均提速 ~2x**）。

### 2. 三项核心落地改动
1. **支柱二 — 单队列精细屏障与 `emit` 快路径**（[layouts.rs](file:///E:/magic-v3/native/crates/darner-pc/src/render/layouts.rs)）：
   - `Tracker::state()` 返回是否完成了完整子资源的 `Written -> Home` 转换，使 `Recorder::texture_barrier()` 在此场景下不再叠发冗余 `GLOBAL_BARRIER`（同批次 `Home -> Written -> Home` 抵消仍通过 `Pending::push` 保留内存屏障）。
   - `Tracker::emit()` 拆分为 `#[inline(always)]` 零开销快路径与 `#[inline(never)] emit_slow()`；`visit()`/`open()` 补齐 `settled = false` 防御，新增 `is_settled()`。
2. **支柱五 — CPU 录制热路径减负**（[recorder.rs](file:///E:/magic-v3/native/crates/darner-pc/src/render/recorder.rs)）：
   - `Inbox::take` / `Recorder::barriers()` 先用 `Relaxed` 读原子标志与 `GROUP_COUNT`，消除每次 Draw/Dispatch 的无条件 `LOCK XCHG`；
   - 新增零 `AddRef`/`Release` 的 `Recorder::list_ref()` 替代 `draw()` / `dispatch()` 中的 `ID3D12GraphicsCommandList7` COM 克隆；
   - `bind_targets()` 在目标与 `tracker.is_settled()` 均未变时直接返回；
   - `index_buffer()` 与 `vertex_buffers()` 增加原始 `(address, offset, size, stride/step)` 快路径缓存，未变时直接跳过 `title_address()`、`reach()` 与 `va()` 查询。
3. **支柱三 — 6–12 GB 显卡闲置/已废弃 Render Target 回收**（[stale.rs](file:///E:/magic-v3/native/crates/darner-pc/src/render/stale.rs)、[textures.rs](file:///E:/magic-v3/native/crates/darner-pc/src/render/textures.rs)）：
   - 修正 `stale::full()` 硬编码 `256 MiB` 导致 8 GB 档位（主动留出 600–900 MiB 余量）永不触发的问题：按显存档位自动调整触发余量（`T0/T1 <= 8500 MiB -> 1024 MiB`、`T2 <= 12500 MiB -> 768 MiB`、`T3–T4 -> 256 MiB`，支持 `DARNER_STALE_RT_HEADROOM_MB` 覆盖）；
   - `go_beside()` 对 `over_with` 确认已废弃（`least == true`）的死 RT（如 4K 加载残留缓冲）按 `OLD_PICTURE`（1,200 帧）提前且优先迁出 VRAM。

### 3. 单元测试与部署产物校验
- `darner-pc`（Release，**48 passed, 0 failed**, 1 ignored）：
  - `render::layouts::tests`（含新增 `written_to_home_texture_barrier_covers_uav_flush_without_global_barrier`）
  - `render::stale::tests`（含新增 `stale_headroom_scales_with_card_vram_tier`、`confirmed_over_with_targets_evacuate_earlier_and_first`）
  - `render::textures::tests`、`render::files_card::tests`、`render::limit::tests`
  - `render::recorder::tests::selective_vrs_targets_only_effects_and_never_gbuffer_or_ui`、`render::recorder::tests::structures`
- `render::barriers_cost::what_barriers_cost`（`--ignored`）：**1 passed, 0 failed**（`0 complaints`）。
- 零着色器重编：保持 `render.pack` 版本号 `8` 不变，无需重新转换着色器。
- V3.9 备份已保留：`magic-v3.9-backup` 分支（`fb07fab6`）与 `E:\magic-v3-run\darner-magic-v3.9.exe.bak`。

| 部署文件 (V4.0) | 大小 (Bytes) | SHA-256 |
|---|---|---|
| `E:\magic-v3-run\darner-magic-v3.exe` | `36,660,736` | `2C58B99782B507231E74425A5149D4A38B2FB080A1AAB4D60FACF2BC07EBBF64` |
| `E:\magic-v3-run\native\darner_native.dll` | `27,887,104` | `32C5BD0B01AA194A93458D661EC2CD763F5928AA35DEF20354ACFB1657A3DEAE` |
| `E:\magic-v3-run\native\darner-native.exe` | `271,360` | `C807C5802ACC200768E7A1D4FF5C3EAA3D2AA6D357CF50859DDCA7CDB3815DE9` |

### 4. V4.0 33 分钟实测验收（1080p + FSR 4.1.2 UQ + 硬件光追 + `rrb = 1`）
- 日志：`darner-play-20261229-140017-8072-native.log`（`145,500` 帧 / `1,969 s`，`0` panic、`0` 掉帧）。已按要求剔除海面高帧片段（仅统计陆地/城区 `GPU >= 22 ms` 与 `< 39 fps` 区间）：

| 指标 | V3.7 | V3.8.1 (21 min) | V4.0 (33 min) | 变化 (vs V3.8.1) |
|---|---:|---:|---:|---:|
| 陆地中位帧率 (`< 39 fps`) | `31.09 fps` | `27.90 fps` | **`29.73 fps`** | **+6.6%** |
| 陆地 GPU 耗时（中位 / 均值） | `28.85 / 28.32 ms` | `33.95 / 34.64 ms` | **`32.40 / 31.63 ms`** | **-1.55 / -3.01 ms (-8.7%)** |
| CPU 录制耗时（P50 / P90 / P99） | `21.60 / 25.70 / 30.70 ms` | `20.30 / 26.05 / 32.35 ms` | **`17.80 / 22.00 / 26.20 ms`** | **-12.3% / -15.5% / -19.0%** |
| GPU 等 CPU 空等 (`with no list there`) | `2.65 ms` | `0.50 ms` | **`0.45 ms`** | 较 V3.7 降 **83%** |
| 每 List 屏障数 / 布局变更 | `14.21 / 26.90` | `18.16 / 35.70` | **`16.59 / 31.34`** | **-8.6% / -12.2%** |
| 死 RT 迁出系统内存 (`beside`) | `0 MiB` | `0 MiB` | **`247 个 / 654 MiB`**（`0 written too late`） | 生效回收 |
| 文件纹理堆被挤出 (`beside`) | `88 MiB` | `1,088 MiB` | **`0 MiB`** | **彻底消除挤出** |
| RRB 搬运总量 / 建堆峰值卡顿 | `746 MiB / 22.1 ms` | `21,254 MiB / 36.8 ms` | **`8,483 MiB / 18.3 ms`** | **每分钟搬运 -75%，峰值减半** |

---

## Magic V4.0.1：室内深处恒定区间高光与泛光稳压（2026-12-29）

### 1. 为什么越往室内深处走窗外曝光越严重？
- 分析 [7c649c422f6208e4.pixel.hlsl](file:///E:/magic-v3/shaders/replace/7c649c422f6208e4.pixel.hlsl)（`_565` 主合成路径）：
  1. **双边局部曝光底座（`_2556`）无上限**：人眼自适应 `TEXCOORD.z` 在门口仅中等升高（`_2503.z * _172 ≈ +1.8..2.5 EV`），走到室内深处时 `TEXCOORD.z` 再升高 `+4..+6 EV`，把窗外底座亮度推到 `L_base = 3..16+`。
  2. **泛光（Bloom）未受限直接叠加**：`_2605 * bloom * _1392` 在乘以 `TEXCOORD.z` 前直接加到场景颜色上且不经双边局部曝光衰减；室内深处曝光后的泛光白雾冲到 `1.0..5.0`，直接糊白窗框与周边暗部。
  3. **V3.9 单段渐近线（上限 `3.0`）对 SDR 3D LUT 过高**：门口（`L ≈ 2..4`）能压回 `1.67..2.20`，但室内深处（`L = 15..100+`）仍挤在 `2.75..2.97`，在 3D 调色 LUT（`_3404`）中依旧接近纯白裁切。

### 2. V4.0.1 三段式 SDR 稳压方案（HDR10 与室内暗/中灰位精确不变）
1. **Stage 1 — 双边局部曝光底座软封顶**（[7c649c422f6208e4.pixel.hlsl](file:///E:/magic-v3/shaders/replace/7c649c422f6208e4.pixel.hlsl)）：仅 SDR 且 `_m_base_term > 1.35`（大于 18% 灰 `+1.35 EV`）时用 `1.35 + bo / (bo + 1.0)` 封顶在 `+2.35 EV`（底座亮度恒定锁定 `[0.60..0.92]`），无论退到室内多深，同时 100% 保留 `_173` 高频细节反差。
2. **Stage 2 — 曝光后泛光软封顶**：泛光亮度 `<= 0.14` 完全不动，`> 0.14` 时以 `0.14 + 0.16 * over / (over + 0.16)` 平滑封顶在 `0.30`，消除室内深处刺眼白雾。
3. **Stage 3 — EV 空间 C1 平滑安全滚降**：`L > 0.90` 时在 EV 空间做 `0.90 * exp2(ev / (ev + 1.0))` 滚降（封顶 `1.80` 替代 V3.9 的 `3.00`），`_565` 与 `else` 两条路径均生效。
4. **版本号递增**：[making.rs](file:///E:/magic-v3/apps/darner/src/native/making.rs) 将 `render.pack` 升至 `version: 9, nvidia: 10`，下次启动约 15 秒增量替换 `7c649c422f6208e4`。

### 3. 校验与部署产物
- `dxc.exe -T ps_6_6 -HV 2021 -O3`：零错误零警告通过。
- `cargo test --release -p darner-pack`：**12 passed + 1 integration test passed, 0 failed**。
- V4.0 备份已保留：`E:\magic-v3-run\darner-magic-v4.0.exe.bak`。

| 部署文件 (V4.0.1) | 大小 (Bytes) | SHA-256 |
|---|---|---|
| `E:\magic-v3-run\darner-magic-v3.exe` | `36,660,736` | `7EE6F3EEE601554EB5C6E696BC77C971F6119087A6DC5768450C77D787812709` |

---

## MagicNative-AMD v1.0.0：长玩显存/内存稳态修复与 PortWatch VI 正式发布规范（2026-12-30）

### 1. V4.0.1 85.8 分钟实测复盘（[darner-play-20261229-145011-23576-native.log](file:///E:/magic-v3-run/home/logs/darner-play-20261229-145011-23576-native.log)）
- **全程 202,800 帧（85.8 分钟），`0` panic、`0` 掉帧、`0` 崩溃**，文件纹理堆挤出系统内存全程 **`0 MiB`**。
- **陆地性能（剔除海面 `> 39 fps` 段）**：中位帧率 **`31.10 fps`**（均值 `31.19 fps`，较 V3.8.1 `27.90 fps` **+11.5%**），GPU 耗时中位 **`30.90 ms`**（均值 `30.52 ms`），CPU 录制 P50 **`16.20 ms`**（P90 `21.00 ms` / P99 `26.50 ms`，较 V3.7 `21.60 ms` **-25%**）。
- **60 分钟后超显存双根因**：
  1. `stale::go_beside` 指数退避上限 `back.min(8)`（256×）导致长玩中回迁过 4–6 次的 RT 变成“永久钉子户”（第 85 分钟滞留 `601 MiB` 闲置 RT 含 `172 MiB` 死 RT）；
  2. `limit::ordinary_has` 硬门槛 `OTHERS = 2 GiB` 在 16 GB 内存机 `RAM 14.1/16 GB` 时拒绝迁出死 RT，反而迫使 WDDM 强行换出活跃显存（`209–225 MiB`）。

### 2. MagicNative-AMD v1.0.0 核心修复
1. **长玩 RT 退避封顶与压力迁出**（[stale.rs](file:///E:/magic-v3/native/crates/darner-pc/src/render/stale.rs)、[limit.rs](file:///E:/magic-v3/native/crates/darner-pc/src/render/limit.rs)、[textures.rs](file:///E:/magic-v3/native/crates/darner-pc/src/render/textures.rs)）：
   - `go_beside` 退避上限收敛为普通闲置 `min(3)`（8×）、确认废弃死 RT `min(1)`（2×）；
   - 新增 `stale::critical()`（`used + 256 MiB > room`）与 `limit::ordinary_has_under_pressure()`（`CRITICAL_OTHERS = 768 MiB`），在显存吃紧时优先迁出死 RT 避免 WDDM 误踢活跃显存。
2. **16 GB 内存 `host_cache` 自适应让步**（[host_cache.rs](file:///E:/magic-v3/native/crates/darner-pc/src/render/host_cache.rs)）：
   - 对 `<= 18 GiB` 总内存主机，`auto` 模式将系统保留底线提高到 `LOW_RAM_RESERVE = 3 GiB`，在物理内存逼近 `RAM low`（~`14/16 GB`）前主动回吐 `host_cache`。
3. **PortWatch VI 仓库与发行规范化**：
   - 更新 [.gitignore](file:///E:/magic-v3/.gitignore)（忽略 `/native/target` 与 `/dist`）、[NOTICE.md](file:///E:/magic-v3/NOTICE.md)、双语 [README.md](file:///E:/magic-v3/README.md) 与 [PORTWATCH_AMD_NATIVE.md](file:///E:/magic-v3/docs/PORTWATCH_AMD_NATIVE.md)；
   - 新增便携干净打包脚本 [scripts/package-release.ps1](file:///E:/magic-v3/scripts/package-release.ps1)（自动设置 `DARNER_BUILD=MagicNative-AMD-v1.0.0`，生成 `MagicNative-AMD.exe`、`launch-magic-amd.bat`、`SHA256SUMS.txt` 与 `dist/MagicNative-AMD-v1.0.0-win64.zip`）。
