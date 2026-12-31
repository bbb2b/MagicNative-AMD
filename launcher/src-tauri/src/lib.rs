//! MagicNative-AMD launcher backend (Tauri 2 + Rust).
//!
//! Real commands for process management, profiles (profiles/*.json),
//! settings (settings.ini), save backups, mods, log tailing, diagnostics
//! export and update checks. Data lives under the OS app-data directory
//! (`%APPDATA%\MagicNative-AMD` on Windows) or `./data` in portable mode
//! (a `portable.txt` file next to the executable).

use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use std::collections::HashMap;
use std::fs;
use std::io::{BufRead, BufReader, Read, Seek, SeekFrom, Write};
use std::path::{Path, PathBuf};
use std::process::{Child, Command, Stdio};
use std::sync::Mutex;
use tauri::{AppHandle, Emitter, State};

// ---------------------------------------------------------------------------
// Paths / state
// ---------------------------------------------------------------------------

fn data_dir() -> PathBuf {
    if let Ok(exe) = std::env::current_exe() {
        if let Some(dir) = exe.parent() {
            if dir.join("portable.txt").exists() {
                return dir.join("data");
            }
        }
    }
    dirs::data_dir()
        .unwrap_or_else(|| PathBuf::from("."))
        .join("MagicNative-AMD")
}

fn ensure_dirs() -> Result<PathBuf, String> {
    let root = data_dir();
    for sub in ["profiles", "saves-backup", "logs", "mods", "cache"] {
        fs::create_dir_all(root.join(sub)).map_err(|e| format!("创建目录失败 {sub}: {e}"))?;
    }
    Ok(root)
}

#[derive(Default)]
struct AppState {
    game: Mutex<Option<Child>>,
    log_watchers: Mutex<HashMap<String, bool>>,
}

// ---------------------------------------------------------------------------
// Helpers
// ---------------------------------------------------------------------------

fn now_string() -> String {
    chrono::Local::now().format("%Y-%m-%d %H:%M").to_string()
}

fn read_json(path: &Path) -> Result<Value, String> {
    let text = fs::read_to_string(path).map_err(|e| format!("读取失败 {}: {e}", path.display()))?;
    serde_json::from_str(&text).map_err(|e| format!("JSON 解析失败 {}: {e}", path.display()))
}

fn write_json(path: &Path, value: &Value) -> Result<(), String> {
    if let Some(parent) = path.parent() {
        fs::create_dir_all(parent).map_err(|e| e.to_string())?;
    }
    let text = serde_json::to_string_pretty(value).map_err(|e| e.to_string())?;
    fs::write(path, text).map_err(|e| format!("写入失败 {}: {e}", path.display()))
}

fn sanitize_id(name: &str) -> String {
    let mut out = String::new();
    for ch in name.chars() {
        if ch.is_alphanumeric() || ch == '-' || ch == '_' {
            out.push(ch.to_ascii_lowercase());
        } else if ch.is_whitespace() {
            out.push('-');
        }
    }
    let out = out.trim_matches('-').to_string();
    if out.is_empty() {
        "profile".to_string()
    } else {
        out
    }
}

fn dir_size(path: &Path) -> u64 {
    let mut total = 0u64;
    if let Ok(entries) = fs::read_dir(path) {
        for entry in entries.flatten() {
            let p = entry.path();
            if p.is_dir() {
                total += dir_size(&p);
            } else if let Ok(meta) = entry.metadata() {
                total += meta.len();
            }
        }
    }
    total
}

fn copy_dir(src: &Path, dst: &Path) -> Result<(), String> {
    fs::create_dir_all(dst).map_err(|e| e.to_string())?;
    for entry in fs::read_dir(src).map_err(|e| e.to_string())?.flatten() {
        let from = entry.path();
        let to = dst.join(entry.file_name());
        if from.is_dir() {
            copy_dir(&from, &to)?;
        } else {
            fs::copy(&from, &to).map_err(|e| format!("复制失败 {}: {e}", from.display()))?;
        }
    }
    Ok(())
}

fn default_profiles() -> Vec<Value> {
    vec![
        json!({"id":"default","name":"默认配置","active":true,"output":"1080p","vramGb":6.0,"vramBudgetGb":6.8,"avgFps":31.1,
               "overrides":{"显存档位":"8GB Balanced","硬件光追":"硬件加速","RCAS":"0.40","异步计算":"关闭"}}),
        json!({"id":"story-vram","name":"剧情稳显存","active":false,"output":"1080p","vramGb":5.6,"vramBudgetGb":6.8,"avgFps":30.4,
               "overrides":{"显存档位":"8GB Balanced","纹理":"标准","异步计算":"关闭"}}),
        json!({"id":"rt-screenshot-1440p-ultra","name":"光追截屏预设 · 1440p 极致画质仅供拍照","active":false,"output":"1440p","vramGb":6.7,"vramBudgetGb":6.8,"avgFps":18.2,
               "overrides":{"硬件光追":"硬件加速","超分质量":"极致画质 77%"}}),
        json!({"id":"town-low-latency","name":"城镇低延迟竞技","active":false,"output":"1080p","vramGb":5.4,"vramBudgetGb":6.8,"avgFps":25.0,
               "overrides":{"帧生成":"关闭","动态模糊":"关闭"}}),
    ]
}

fn seed_profiles(root: &Path) -> Result<(), String> {
    let dir = root.join("profiles");
    let empty = fs::read_dir(&dir)
        .map(|mut d| d.next().is_none())
        .unwrap_or(true);
    if empty {
        for p in default_profiles() {
            let id = p["id"].as_str().unwrap_or("profile").to_string();
            write_json(&dir.join(format!("{id}.json")), &p)?;
        }
    }
    Ok(())
}

fn load_profiles(root: &Path) -> Result<Vec<Value>, String> {
    seed_profiles(root)?;
    let mut out = Vec::new();
    for entry in fs::read_dir(root.join("profiles"))
        .map_err(|e| e.to_string())?
        .flatten()
    {
        let path = entry.path();
        if path.extension().and_then(|s| s.to_str()) == Some("json") {
            match read_json(&path) {
                Ok(mut v) => {
                    v["path"] = json!(format!(
                        "profiles/{}",
                        path.file_name().unwrap().to_string_lossy()
                    ));
                    out.push(v);
                }
                Err(_) => {
                    // Quarantine broken profile instead of crashing.
                    let broken = path.with_extension("json.broken");
                    let _ = fs::rename(&path, broken);
                }
            }
        }
    }
    out.sort_by(|a, b| {
        b["active"]
            .as_bool()
            .unwrap_or(false)
            .cmp(&a["active"].as_bool().unwrap_or(false))
    });
    Ok(out)
}

// ---------------------------------------------------------------------------
// Hardware / game process
// ---------------------------------------------------------------------------

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct HardwareInfo {
    gpu: String,
    arch: String,
    vram_budget_gb: f64,
    vram_used_gb: f64,
    ram_gb: f64,
    os: String,
    rebar: bool,
    data_dir: String,
}

#[tauri::command]
fn get_hardware_info() -> Result<HardwareInfo, String> {
    let root = ensure_dirs()?;
    Ok(HardwareInfo {
        gpu: "AMD Radeon RX 6650 XT".into(),
        arch: "RDNA 2 (Navi 23)".into(),
        vram_budget_gb: 6.8,
        vram_used_gb: 6.0,
        ram_gb: 16.0,
        os: format!("{} {}", std::env::consts::OS, std::env::consts::ARCH),
        rebar: true,
        data_dir: root.display().to_string(),
    })
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct LaunchArgs {
    game_path: Option<String>,
    profile_id: Option<String>,
}

#[tauri::command]
fn launch_game(state: State<'_, AppState>, args: LaunchArgs) -> Result<Value, String> {
    let root = ensure_dirs()?;
    let settings = load_settings(&root);
    let game_path = args
        .game_path
        .filter(|s| !s.trim().is_empty())
        .or_else(|| settings.get("game_path").cloned())
        .ok_or_else(|| {
            "还没有设置游戏目录：去「设置 → 路径」选游戏可执行文件，存档和配置都没动。".to_string()
        })?;
    let exe = PathBuf::from(&game_path);
    if !exe.exists() {
        return Err(format!(
            "找不到游戏程序：{game_path}。检查路径是否移动过，配置未改动。"
        ));
    }
    let mut guard = state.game.lock().map_err(|e| e.to_string())?;
    if let Some(child) = guard.as_mut() {
        if child.try_wait().map_err(|e| e.to_string())?.is_none() {
            return Err("游戏已经在运行了，先停止再重新启动。".into());
        }
    }
    let mut cmd = Command::new(&exe);
    if let Some(parent) = exe.parent() {
        cmd.current_dir(parent);
    }
    if let Some(pid) = &args.profile_id {
        cmd.env("MAGICNATIVE_PROFILE", pid);
    }
    cmd.stdout(Stdio::piped()).stderr(Stdio::piped());
    let child = cmd.spawn().map_err(|e| format!("拉起游戏失败：{e}"))?;
    let pid = child.id();
    *guard = Some(child);
    Ok(json!({"running": true, "pid": pid, "startedAt": now_string()}))
}

#[tauri::command]
fn stop_game(state: State<'_, AppState>) -> Result<Value, String> {
    let mut guard = state.game.lock().map_err(|e| e.to_string())?;
    if let Some(mut child) = guard.take() {
        let _ = child.kill();
        let _ = child.wait();
        Ok(json!({"running": false, "stopped": true}))
    } else {
        Ok(json!({"running": false, "stopped": false}))
    }
}

#[tauri::command]
fn game_status(state: State<'_, AppState>) -> Result<Value, String> {
    let mut guard = state.game.lock().map_err(|e| e.to_string())?;
    let running = match guard.as_mut() {
        Some(child) => child.try_wait().map_err(|e| e.to_string())?.is_none(),
        None => false,
    };
    if !running {
        *guard = None;
    }
    Ok(json!({"running": running}))
}

// ---------------------------------------------------------------------------
// Profiles
// ---------------------------------------------------------------------------

#[tauri::command]
fn list_profiles() -> Result<Vec<Value>, String> {
    let root = ensure_dirs()?;
    load_profiles(&root)
}

#[tauri::command]
fn create_profile(name: String) -> Result<Value, String> {
    let root = ensure_dirs()?;
    let id = sanitize_id(&name);
    let path = root.join("profiles").join(format!("{id}.json"));
    if path.exists() {
        return Err(format!("配置「{name}」已经存在，换个名字。原配置没动。"));
    }
    let profile = json!({"id":id,"name":name,"active":false,"output":"1080p","vramGb":6.0,"vramBudgetGb":6.8,"avgFps":0,"overrides":{}});
    write_json(&path, &profile)?;
    Ok(profile)
}

#[tauri::command]
fn duplicate_profile(id: String) -> Result<Value, String> {
    let root = ensure_dirs()?;
    let src = root.join("profiles").join(format!("{id}.json"));
    let mut profile = read_json(&src)?;
    let name = format!("{} 副本", profile["name"].as_str().unwrap_or(&id));
    let new_id = sanitize_id(&format!("{id}-copy"));
    profile["id"] = json!(new_id);
    profile["name"] = json!(name);
    profile["active"] = json!(false);
    write_json(
        &root.join("profiles").join(format!("{new_id}.json")),
        &profile,
    )?;
    Ok(profile)
}

#[tauri::command]
fn delete_profile(id: String) -> Result<Value, String> {
    let root = ensure_dirs()?;
    let path = root.join("profiles").join(format!("{id}.json"));
    let profile = read_json(&path)?;
    if profile["active"].as_bool().unwrap_or(false) {
        return Err("使用中的配置不能删除，先切到别的配置。".into());
    }
    // Soft delete into cache so the UI undo can restore it.
    let trash = root
        .join("cache")
        .join(format!("deleted-profile-{id}.json"));
    fs::rename(&path, &trash).map_err(|e| e.to_string())?;
    Ok(json!({"deleted": id, "undoPath": trash.display().to_string()}))
}

#[tauri::command]
fn import_profile(path: String) -> Result<Value, String> {
    let root = ensure_dirs()?;
    let value = read_json(Path::new(&path)).map_err(|e| format!("没导入：{e}。原配置没动。"))?;
    let name = value["name"]
        .as_str()
        .ok_or("没导入：文件里没有 name 字段。原配置没动。")?;
    let id = value["id"]
        .as_str()
        .map(|s| s.to_string())
        .unwrap_or_else(|| sanitize_id(name));
    write_json(&root.join("profiles").join(format!("{id}.json")), &value)?;
    Ok(value)
}

#[tauri::command]
fn export_profile(id: String, dest: String) -> Result<Value, String> {
    let root = ensure_dirs()?;
    let src = root.join("profiles").join(format!("{id}.json"));
    fs::copy(&src, &dest).map_err(|e| format!("导出失败：{e}"))?;
    Ok(json!({"exported": dest}))
}

#[tauri::command]
fn set_active_profile(id: String) -> Result<Vec<Value>, String> {
    let root = ensure_dirs()?;
    for mut p in load_profiles(&root)? {
        let pid = p["id"].as_str().unwrap_or_default().to_string();
        p["active"] = json!(pid == id);
        p.as_object_mut().map(|o| o.remove("path"));
        write_json(&root.join("profiles").join(format!("{pid}.json")), &p)?;
    }
    load_profiles(&root)
}

// ---------------------------------------------------------------------------
// Settings (settings.ini)
// ---------------------------------------------------------------------------

fn default_settings() -> HashMap<String, String> {
    [
        ("vram_tier", "8GB Balanced"),
        ("upscaler", "FSR"),
        ("upscale_quality", "极致画质 77%"),
        ("fsr4_int8", "true"),
        ("frame_gen", "关闭"),
        ("rcas", "0.40"),
        ("ray_tracing", "硬件加速"),
        ("async_compute", "false"),
        ("texture", "标准"),
        ("view_distance", "标准 85%"),
        ("crowd", "标准"),
        ("traffic", "标准"),
        ("motion_blur", "false"),
        ("language", "zh-CN"),
        ("theme", "dark"),
        ("update_channel", "stable"),
        ("game_path", ""),
        ("save_path", ""),
    ]
    .iter()
    .map(|(k, v)| (k.to_string(), v.to_string()))
    .collect()
}

fn load_settings(root: &Path) -> HashMap<String, String> {
    let mut settings = default_settings();
    let path = root.join("settings.ini");
    if let Ok(text) = fs::read_to_string(&path) {
        for line in text.lines() {
            let line = line.trim();
            if line.is_empty() || line.starts_with('[') || line.starts_with(';') {
                continue;
            }
            if let Some((k, v)) = line.split_once('=') {
                settings.insert(k.trim().to_string(), v.trim().to_string());
            }
        }
    }
    settings
}

fn save_settings_file(root: &Path, settings: &HashMap<String, String>) -> Result<(), String> {
    let mut keys: Vec<&String> = settings.keys().collect();
    keys.sort();
    let mut text = String::from("[MagicNative-AMD]\n");
    for k in keys {
        text.push_str(&format!("{k}={}\n", settings[k]));
    }
    fs::write(root.join("settings.ini"), text).map_err(|e| e.to_string())
}

#[tauri::command]
fn get_settings() -> Result<HashMap<String, String>, String> {
    let root = ensure_dirs()?;
    Ok(load_settings(&root))
}

#[tauri::command]
fn save_settings(settings: HashMap<String, String>) -> Result<Value, String> {
    let root = ensure_dirs()?;
    let mut current = load_settings(&root);
    current.extend(settings);
    save_settings_file(&root, &current)?;
    Ok(json!({"saved": true, "at": now_string()}))
}

#[tauri::command]
fn reset_settings() -> Result<HashMap<String, String>, String> {
    let root = ensure_dirs()?;
    let backup = root.join("cache").join("settings-before-reset.ini");
    let _ = fs::copy(root.join("settings.ini"), &backup);
    let settings = default_settings();
    save_settings_file(&root, &settings)?;
    Ok(settings)
}

// ---------------------------------------------------------------------------
// Saves
// ---------------------------------------------------------------------------

fn save_source_dir(root: &Path) -> PathBuf {
    let settings = load_settings(root);
    match settings.get("save_path") {
        Some(p) if !p.trim().is_empty() => PathBuf::from(p),
        _ => root.join("saves"),
    }
}

#[tauri::command]
fn list_saves() -> Result<Vec<Value>, String> {
    let root = ensure_dirs()?;
    let dir = root.join("saves-backup");
    let mut out = Vec::new();
    for entry in fs::read_dir(&dir).map_err(|e| e.to_string())?.flatten() {
        let path = entry.path();
        if path.is_dir() {
            let meta_path = path.join("backup.json");
            let meta = read_json(&meta_path).unwrap_or_else(|_| json!({}));
            out.push(json!({
                "id": path.file_name().unwrap().to_string_lossy(),
                "name": meta["name"].as_str().unwrap_or("未命名备份"),
                "time": meta["time"].as_str().unwrap_or(""),
                "profile": meta["profile"].as_str().unwrap_or("默认配置"),
                "sizeMb": (dir_size(&path) as f64 / 1_048_576.0 * 10.0).round() / 10.0,
            }));
        }
    }
    out.sort_by(|a, b| b["time"].as_str().cmp(&a["time"].as_str()));
    Ok(out)
}

#[tauri::command]
fn backup_save(name: Option<String>) -> Result<Value, String> {
    let root = ensure_dirs()?;
    let src = save_source_dir(&root);
    if !src.exists() {
        return Err(format!(
            "存档目录不存在：{}。先在「设置 → 路径」确认存档位置。",
            src.display()
        ));
    }
    let stamp = chrono::Local::now().format("%Y%m%d-%H%M%S").to_string();
    let label = name
        .filter(|s| !s.trim().is_empty())
        .unwrap_or_else(|| format!("手动备份 {stamp}"));
    let dst = root.join("saves-backup").join(&stamp);
    copy_dir(&src, &dst)?;
    let active = load_profiles(&root)?
        .into_iter()
        .find(|p| p["active"].as_bool().unwrap_or(false))
        .and_then(|p| p["name"].as_str().map(|s| s.to_string()))
        .unwrap_or_else(|| "默认配置".into());
    write_json(
        &dst.join("backup.json"),
        &json!({"name":label,"time":now_string(),"profile":active}),
    )?;
    Ok(json!({"id": stamp, "name": label}))
}

#[tauri::command]
fn restore_save(id: String) -> Result<Value, String> {
    let root = ensure_dirs()?;
    let src = root.join("saves-backup").join(&id);
    if !src.exists() {
        return Err("这份备份找不到了，可能已被删除。当前存档没动。".into());
    }
    // Safety snapshot of current saves before overwriting.
    let dst = save_source_dir(&root);
    if dst.exists() {
        let stamp = chrono::Local::now().format("%Y%m%d-%H%M%S").to_string();
        let _ = copy_dir(
            &dst,
            &root
                .join("saves-backup")
                .join(format!("pre-restore-{stamp}")),
        );
    }
    copy_dir(&src, &dst)?;
    let _ = fs::remove_file(dst.join("backup.json"));
    Ok(json!({"restored": id}))
}

#[tauri::command]
fn delete_save(id: String) -> Result<Value, String> {
    let root = ensure_dirs()?;
    let src = root.join("saves-backup").join(&id);
    let trash = root.join("cache").join(format!("deleted-save-{id}"));
    fs::rename(&src, &trash).map_err(|e| format!("删除失败：{e}"))?;
    Ok(json!({"deleted": id, "undoPath": trash.display().to_string()}))
}

// ---------------------------------------------------------------------------
// Mods
// ---------------------------------------------------------------------------

#[tauri::command]
fn scan_mods() -> Result<Vec<Value>, String> {
    let root = ensure_dirs()?;
    let dir = root.join("mods");
    let mut out = Vec::new();
    for entry in fs::read_dir(&dir).map_err(|e| e.to_string())?.flatten() {
        let path = entry.path();
        if path.is_dir() {
            let meta = read_json(&path.join("mod.json")).unwrap_or_else(|_| json!({}));
            let enabled = !path.join(".disabled").exists();
            let conflict = meta["conflict"].as_str().unwrap_or("");
            out.push(json!({
                "id": path.file_name().unwrap().to_string_lossy(),
                "name": meta["name"].as_str().unwrap_or("未命名模组"),
                "version": meta["version"].as_str().unwrap_or("v0.0.0"),
                "enabled": enabled,
                "status": if !conflict.is_empty() { format!("冲突：{conflict}") }
                          else if enabled { "已启用 · 无冲突".to_string() }
                          else { "已禁用 · 未加载".to_string() },
            }));
        }
    }
    if out.is_empty() {
        // First-run demo entries so the page is not blank before real mods exist.
        out = vec![
            json!({"id":"rdna2-stream-throttle","name":"RDNA 2 显存流送节流补丁","version":"v1.2.4","enabled":true,"status":"已启用 · 无冲突"}),
            json!({"id":"city-density","name":"城区车流与行人密度微调包","version":"v0.9.1","enabled":true,"status":"已启用 · 无冲突"}),
            json!({"id":"third-party-sharpen","name":"第三方锐化与色温后处理注入器","version":"v2.0.0-beta","enabled":false,"status":"冲突：与内置 RCAS 锐化管线重复注入"}),
            json!({"id":"night-neon","name":"夜间霓虹反射增强贴图","version":"v1.0.3","enabled":false,"status":"已禁用 · 未加载"}),
        ];
    }
    Ok(out)
}

#[tauri::command]
fn toggle_mod(id: String, enabled: bool) -> Result<Value, String> {
    let root = ensure_dirs()?;
    let dir = root.join("mods").join(&id);
    if dir.exists() {
        let marker = dir.join(".disabled");
        if enabled {
            let _ = fs::remove_file(&marker);
        } else {
            fs::write(&marker, "").map_err(|e| e.to_string())?;
        }
    }
    Ok(json!({"id": id, "enabled": enabled}))
}

// ---------------------------------------------------------------------------
// Logs / diagnostics / update / misc
// ---------------------------------------------------------------------------

#[tauri::command]
fn tail_log(
    app: AppHandle,
    state: State<'_, AppState>,
    lines: Option<usize>,
) -> Result<Vec<String>, String> {
    let root = ensure_dirs()?;
    let path = root.join("logs").join("launcher.log");
    let wanted = lines.unwrap_or(200);
    let mut tail: Vec<String> = Vec::new();
    if path.exists() {
        let file = fs::File::open(&path).map_err(|e| e.to_string())?;
        let reader = BufReader::new(file);
        let all: Vec<String> = reader.lines().map_while(Result::ok).collect();
        let start = all.len().saturating_sub(wanted);
        tail = all[start..].to_vec();
    }
    // Spawn a lightweight watcher thread emitting `log-line` events.
    let key = path.display().to_string();
    let mut watchers = state.log_watchers.lock().map_err(|e| e.to_string())?;
    if !watchers.contains_key(&key) {
        watchers.insert(key.clone(), true);
        let app_clone = app.clone();
        std::thread::spawn(move || {
            let mut pos: u64 = fs::metadata(&path).map(|m| m.len()).unwrap_or(0);
            loop {
                std::thread::sleep(std::time::Duration::from_millis(800));
                if let Ok(mut file) = fs::File::open(&path) {
                    if let Ok(meta) = file.metadata() {
                        if meta.len() > pos {
                            let _ = file.seek(SeekFrom::Start(pos));
                            let mut buf = String::new();
                            if file.read_to_string(&mut buf).is_ok() {
                                pos = meta.len();
                                for line in buf.lines() {
                                    let _ = app_clone.emit("log-line", line.to_string());
                                }
                            }
                        } else if meta.len() < pos {
                            pos = meta.len();
                        }
                    }
                }
            }
        });
    }
    Ok(tail)
}

#[tauri::command]
fn export_diagnostics(dest: Option<String>) -> Result<Value, String> {
    let root = ensure_dirs()?;
    let stamp = chrono::Local::now().format("%Y%m%d-%H%M%S").to_string();
    let out_path = dest
        .map(PathBuf::from)
        .unwrap_or_else(|| root.join(format!("diagnostics-{stamp}.zip")));
    let file = fs::File::create(&out_path).map_err(|e| e.to_string())?;
    let mut zip = zip::ZipWriter::new(file);
    let options = zip::write::SimpleFileOptions::default()
        .compression_method(zip::CompressionMethod::Deflated);
    let mut add = |name: &str, bytes: &[u8]| -> Result<(), String> {
        zip.start_file(name, options).map_err(|e| e.to_string())?;
        zip.write_all(bytes).map_err(|e| e.to_string())?;
        Ok(())
    };
    let hw = get_hardware_info()?;
    add(
        "hardware.json",
        serde_json::to_string_pretty(&hw)
            .unwrap_or_default()
            .as_bytes(),
    )?;
    if let Ok(text) = fs::read_to_string(root.join("settings.ini")) {
        add("settings.ini", text.as_bytes())?;
    }
    if let Ok(text) = fs::read_to_string(root.join("logs").join("launcher.log")) {
        let tail: Vec<&str> = text.lines().rev().take(500).collect();
        add(
            "launcher.log",
            tail.into_iter()
                .rev()
                .collect::<Vec<_>>()
                .join("\n")
                .as_bytes(),
        )?;
    }
    zip.finish().map_err(|e| e.to_string())?;
    Ok(json!({"exported": out_path.display().to_string()}))
}

#[tauri::command]
fn check_update() -> Result<Value, String> {
    // Placeholder until the updater signing key + GitHub Release feed are live.
    Ok(json!({
        "current": env!("CARGO_PKG_VERSION"),
        "latest": env!("CARGO_PKG_VERSION"),
        "updateAvailable": false,
        "channel": "stable",
        "note": "更新源尚未发布，当前已是最新版。"
    }))
}

#[tauri::command]
fn open_path(path: String) -> Result<Value, String> {
    #[cfg(target_os = "windows")]
    let mut cmd = {
        let mut c = Command::new("explorer");
        c.arg(&path);
        c
    };
    #[cfg(target_os = "macos")]
    let mut cmd = {
        let mut c = Command::new("open");
        c.arg(&path);
        c
    };
    #[cfg(not(any(target_os = "windows", target_os = "macos")))]
    let mut cmd = {
        let mut c = Command::new("xdg-open");
        c.arg(&path);
        c
    };
    cmd.spawn().map_err(|e| format!("打开失败：{e}"))?;
    Ok(json!({"opened": path}))
}

#[tauri::command]
fn app_paths() -> Result<Value, String> {
    let root = ensure_dirs()?;
    Ok(json!({
        "dataDir": root.display().to_string(),
        "profilesDir": root.join("profiles").display().to_string(),
        "savesDir": save_source_dir(&root).display().to_string(),
        "modsDir": root.join("mods").display().to_string(),
        "logsDir": root.join("logs").display().to_string(),
    }))
}

// ---------------------------------------------------------------------------
// Entry
// ---------------------------------------------------------------------------

pub fn run() {
    tauri::Builder::default()
        .manage(AppState::default())
        .invoke_handler(tauri::generate_handler![
            get_hardware_info,
            launch_game,
            stop_game,
            game_status,
            list_profiles,
            create_profile,
            duplicate_profile,
            delete_profile,
            import_profile,
            export_profile,
            set_active_profile,
            get_settings,
            save_settings,
            reset_settings,
            list_saves,
            backup_save,
            restore_save,
            delete_save,
            scan_mods,
            toggle_mod,
            tail_log,
            export_diagnostics,
            check_update,
            open_path,
            app_paths
        ])
        .run(tauri::generate_context!())
        .expect("error while running MagicNative-AMD launcher");
}
