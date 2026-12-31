/* Tauri invoke bridge: demo UI stays; in Tauri these call Rust commands,
   in browser everything falls through to the demo mock handlers. */
(function(){
"use strict";
var invoke=(window.__TAURI__&&window.__TAURI__.core&&window.__TAURI__.core.invoke)
  ||(window.__TAURI_INTERNALS__&&window.__TAURI_INTERNALS__.invoke)||null;
window.MN_TAURI=!!invoke;
if(!invoke)return;
document.body.classList.add("tauri");
function call(cmd,args){return invoke(cmd,args||{})}
function toast(msg){var t=document.getElementById("toastText"),el=document.getElementById("toast");
  if(t&&el){t.textContent=msg;el.classList.add("show");setTimeout(function(){el.classList.remove("show")},3400)}}
function intercept(id,fn){var el=document.getElementById(id);if(!el)return;
  el.addEventListener("click",function(e){e.preventDefault();e.stopImmediatePropagation();fn(el)},true)}
intercept("btnPlay",function(btn){btn.disabled=true;
  call("launch_game",{args:{gamePath:null,profileId:"default"}})
   .then(function(r){toast("游戏已启动（PID "+(r.pid||"?")+"）")})
   .catch(function(err){toast(String(err))})
   .finally(function(){btn.disabled=false})});
intercept("btnBackup",function(){call("backup_save",{name:null})
  .then(function(){toast("存档已备份")}).catch(function(e){toast(String(e))})});
intercept("btnCheckUpdate",function(btn){btn.disabled=true;btn.textContent="检查中…";
  call("check_update").then(function(r){toast(r.note||"已经是最新版本")})
  .catch(function(e){toast(String(e))})
  .finally(function(){btn.disabled=false;btn.textContent="检查更新"})});
intercept("btnExportDiag",function(){call("export_diagnostics",{dest:null})
  .then(function(r){toast("诊断包已导出："+r.exported)}).catch(function(e){toast(String(e))})});
[["btnSaveFolder","savesDir"],["btnModFolder","modsDir"],["btnLogFolder","logsDir"]].forEach(function(p){
  intercept(p[0],function(){call("app_paths").then(function(paths){
    return call("open_path",{path:paths[p[1]]})}).catch(function(e){toast(String(e))})})});
intercept("btnResetSet",function(){call("reset_settings")
  .then(function(){toast("设置已重置")}).catch(function(e){toast(String(e))})});
/* settings changes persist via save_settings (collect named controls) */
document.addEventListener("change",function(){
  var out={};document.querySelectorAll("#page-settings input,#page-settings select").forEach(function(el,i){
    out[el.id||("field"+i)]=el.type==="checkbox"?String(el.checked):el.value});
  call("save_settings",{settings:out}).catch(function(){});
},true);
/* warm data + real log tail into log page */
call("get_hardware_info").catch(function(){});
call("list_profiles").catch(function(){});
call("list_saves").catch(function(){});
call("scan_mods").catch(function(){});
call("tail_log",{lines:200}).then(function(lines){
  if(lines&&lines.length){var box=document.getElementById("logBox");
    if(box)box.textContent=lines.join("\n")}}).catch(function(){});
})();
