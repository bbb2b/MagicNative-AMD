# MagicNative-AMD 启动器

Windows 原生 D3D12 游戏启动器，面向 AMD Radeon 8GB 显卡：8GB 显存稳住 1080p 原生档，不降画质。
技术栈：Tauri 2 + Rust 后端 + 原生 HTML/CSS/JS 前端（无框架、零构建依赖）。

## 功能

七页界面：开始游戏 / 配置 / 设置 / 存档 / 模组 / 日志 / 关于。

- 游戏进程拉起/停止、运行时长、点火进场动画（可跳过）
- 配置 profiles/*.json：新建、复制、删除（可撤销）、导入导出、切换使用中
- 设置 settings.ini：显存档位、FSR 4 INT8、超分质量、RCAS、硬件光追、异步计算警告，即时生效
- 存档备份/恢复/删除，恢复前自动留底
- 模组扫描、启停、冲突文字标注（如与内置 RCAS 重复注入）
- 日志实时 tail、严重度筛选、导出诊断报告 zip
- 检查更新（stable/beta 通道设计，更新源发布后启用）

## 本地预览（浏览器）

前端在普通浏览器自动降级为 mock 数据，同一套 UI 可直接预览：

```bash
npm run dev
# 打开 http://localhost:5173
```

或 `python3 -m http.server 5173 --directory src`。

## 桌面版开发

前置：Rust stable、Node 20、Windows 上需 WebView2 Runtime（Win11 自带）与 MSVC 构建工具。

```bash
npm install
npx tauri dev
```

## 打包部署

```bash
npx tauri build --target x86_64-pc-windows-msvc
# 产物：src-tauri/target/x86_64-pc-windows-msvc/release/bundle/nsis/*-setup.exe
```

- NSIS 安装包，当前用户安装（`%LOCALAPPDATA%\Programs\MagicNative-AMD`），免管理员权限
- WebView2 用 downloadBootstrapper，Win11 自带运行时自动跳过
- 用户数据在 `%APPDATA%\MagicNative-AMD`（profiles/settings.ini/saves-backup/logs/mods），升级不覆盖
- 绿色版：在 exe 同目录放 `portable.txt`，数据改写同目录 `data/`
- CI：推送 tag `launcher-v*` 触发 GitHub Actions windows 构建，生成 Release 草稿与 SHA256SUMS.txt，人工确认后发布
- 更新签名：`tauri.conf.json` 中 updater pubkey 为占位，发布前替换为 Tauri 签名公钥，私钥只放 CI Secret
- 代码签名：暂无证书，SmartScreen 会提示未知发布者；用 Release 的 SHA256 校验和核对文件

## 目录

```
src/                 前端（index.html / styles.css / app.js / assets/logo-data.js）
src-tauri/           Rust 后端（src/lib.rs 全部命令、tauri.conf.json、capabilities）
.github/workflows/   release.yml
```

不包含任何游戏文件。使用本启动器需要你自己合法拥有的游戏副本。

MIT License

## Logo 资产说明
logo 原图以 base64 文本资产 `src/assets/logo-data.js`（data URI）形式入库，前端直接引用；
`src-tauri/icons/icon.png` 不入库，CI 构建前由同一 base64 解码生成，本地构建前需同样生成一次。

## 前端（2026-12-31 演示版接管）
正式前端采用演示版 Space UI（七页、点火进场、透明原图 logo），替换毛玻璃版。
Tauri 环境经 `src/bridge.js` 调用 Rust 命令：launch_game、backup_save、check_update、
export_diagnostics、app_paths+open_path（存档/模组/日志目录）、reset_settings、
save_settings（设置变更自动保存）、tail_log（日志页真实尾部）、启动时预取
get_hardware_info/list_profiles/list_saves/scan_mods。
仍为演示 mock：配置/存档/模组列表渲染与增删改、导入导出、清理缓存、目录选择。
浏览器环境全部走演示交互。
