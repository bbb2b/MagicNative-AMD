
(function(){
"use strict";
var $=function(s,c){return (c||document).querySelector(s)};
var $$=function(s,c){return Array.prototype.slice.call((c||document).querySelectorAll(s))};
var reduced=window.matchMedia("(prefers-reduced-motion: reduce)").matches;
var win=$("#window");

/* ---------- 进场动画「点火」：冷启动播一次（body 初始带 intro-playing），页面切换不重播 ----------
   点击遮罩或任意按键跳过；减少动态效果时直接显示界面；播完移除动画层不拦截点击。
   logo 飞入顶栏的落点在开播时实测（顶栏标志与进场标志的中心差 + 缩放比），
   写进 CSS 变量，窗口大小不同也落得准。 */
var introEl=$("#intro"),introTimer=null,introPlaying=false;
function measureFly(){
  var t=$(".titlebar .mark"),m=$(".intro-mark");
  if(!t||!m)return;
  var tr=t.getBoundingClientRect(),mr=m.getBoundingClientRect();
  if(!mr.width)return;
  introEl.style.setProperty("--fly-x",(tr.left+tr.width/2-(mr.left+mr.width/2))+"px");
  introEl.style.setProperty("--fly-y",(tr.top+tr.height/2-(mr.top+mr.height/2))+"px");
  introEl.style.setProperty("--fly-s",String(tr.width/mr.width));
}
function endIntro(){
  if(!introPlaying)return;
  introPlaying=false;clearTimeout(introTimer);
  document.body.classList.remove("intro-playing");
}
function playIntro(){
  if(reduced){document.body.classList.remove("intro-playing");return}
  document.body.classList.remove("intro-playing");
  void win.offsetWidth; /* 强制回流，让 CSS 动画从头重播 */
  document.body.classList.add("intro-playing");
  measureFly();
  introPlaying=true;clearTimeout(introTimer);
  introTimer=setTimeout(endIntro,2000);
}
if(reduced){document.body.classList.remove("intro-playing")}
else if(document.body.classList.contains("intro-playing")){
  measureFly();
  introPlaying=true;
  introTimer=setTimeout(endIntro,2000);
}
introEl.addEventListener("pointerdown",function(e){e.preventDefault();endIntro()});
document.addEventListener("keydown",function(e){
  if(!introPlaying)return;
  e.preventDefault();e.stopPropagation();endIntro();
},true);
$("#btnReplayIntro").addEventListener("click",function(){goto("home");playIntro()});

/* ---------- Toast：只放结果，不带对勾；可撤销的操作带撤销入口 ---------- */
var toastEl=$("#toast"),toastText=$("#toastText"),toastAct=$("#toastAct"),toastTimer=null;
function toast(msg,actLabel,actFn){
  toastText.textContent=msg;
  if(actLabel){toastAct.style.display="";toastAct.textContent=actLabel;
    toastAct.onclick=function(){hideToast();if(actFn)actFn()};}
  else{toastAct.style.display="none";toastAct.onclick=null}
  toastEl.classList.remove("leaving");toastEl.classList.add("show");
  clearTimeout(toastTimer);toastTimer=setTimeout(hideToast,actLabel?6000:3400);
}
function hideToast(){
  if(!toastEl.classList.contains("show"))return;
  toastEl.classList.add("leaving");toastEl.classList.remove("show");
  setTimeout(function(){toastEl.classList.remove("leaving")},170);
}

/* ---------- 弹窗：从触发点展开，退场加速离开 ---------- */
var scrim=$("#scrim"),dialog=$("#dialog"),dlgTitle=$("#dlgTitle"),dlgBody=$("#dlgBody"),dlgActs=$("#dlgActs");
var dlgCleanup=null,lastTrigger=null;
function closeDialog(){
  if(!scrim.classList.contains("open"))return;
  scrim.classList.add("closing");scrim.classList.remove("open");
  setTimeout(function(){scrim.classList.remove("closing")},reduced?0:160);
  if(dlgCleanup){dlgCleanup();dlgCleanup=null}
  if(lastTrigger&&lastTrigger.focus)lastTrigger.focus();
}
function openDialog(title,bodyHTML,acts,trigger){
  lastTrigger=trigger||document.activeElement;
  dlgTitle.textContent=title;dlgBody.innerHTML=bodyHTML;dlgActs.innerHTML="";
  (acts||[{label:"知道了"}]).forEach(function(a){
    var b=document.createElement("button");
    b.className="btn small"+(a.solid?" solid":"")+(a.danger?" danger-text":"");
    if(a.solid)b.style.minHeight="38px";
    b.textContent=a.label;
    b.onclick=function(){if(a.fn)a.fn();if(!a.keep)closeDialog()};
    dlgActs.appendChild(b);
  });
  /* 原点贴触发点 */
  if(lastTrigger&&lastTrigger.getBoundingClientRect){
    var wr=win.getBoundingClientRect(),tr=lastTrigger.getBoundingClientRect();
    var ox=((tr.left+tr.width/2)-wr.left)/wr.width*100;
    var oy=((tr.top+tr.height/2)-wr.top)/wr.height*100;
    dialog.style.transformOrigin=ox+"% "+oy+"%";
  }else dialog.style.transformOrigin="50% 50%";
  scrim.classList.remove("closing");
  requestAnimationFrame(function(){scrim.classList.add("open")});
  var first=dlgActs.querySelector(".solid")||dlgActs.querySelector("button");
  if(first)setTimeout(function(){first.focus()},80);
}
scrim.addEventListener("click",function(e){if(e.target===scrim)closeDialog()});

/* ---------- 悬停提示：显示 220ms / 隐藏 300ms / 已打开时切换 120ms，贴边翻转 ---------- */
var tip=$("#tip"),tipShowTimer=null,tipHideTimer=null,tipVisible=false;
function placeTip(el){
  tip.textContent=el.getAttribute("data-tip");
  tip.style.visibility="hidden";tip.classList.add("show");
  var wr=win.getBoundingClientRect(),tr=el.getBoundingClientRect();
  var tw=tip.offsetWidth,th=tip.offsetHeight;
  var x=tr.left-wr.left+tr.width/2-tw/2;
  x=Math.max(16,Math.min(x,wr.width-tw-16));
  var y=tr.top-wr.top-th-8;
  if(y<16)y=tr.bottom-wr.top+8; /* 上方放不下翻到下方 */
  tip.style.left=x+"px";tip.style.top=y+"px";
  tip.style.visibility="";
}
$$("[data-tip]").forEach(function(el){
  el.addEventListener("pointerenter",function(e){
    if(e.pointerType!=="mouse")return;
    clearTimeout(tipHideTimer);
    clearTimeout(tipShowTimer);
    tipShowTimer=setTimeout(function(){placeTip(el);tipVisible=true},tipVisible?120:220);
  });
  el.addEventListener("pointerleave",function(){
    clearTimeout(tipShowTimer);
    tipHideTimer=setTimeout(function(){
      tip.classList.remove("show");tipVisible=false;
    },300);
  });
});

/* ---------- 页面切换：指示条迁移，内容按方向滑入 ---------- */
var navBtns=$$("#nav button[data-page]"),main=$("#main");
var pageOrder=["home","profiles","settings","saves","mods","logs","about"];
var currentPage="home";
function goto(page){
  var dir=pageOrder.indexOf(page)>=pageOrder.indexOf(currentPage)?"":"from-left";
  currentPage=page;
  navBtns.forEach(function(b){
    b.classList.toggle("on",b.dataset.page===page);
  });
  $$(".page").forEach(function(p){
    var on=p.id==="page-"+page;
    p.classList.toggle("on",on);
    p.classList.toggle("from-left",on&&dir==="from-left");
  });
  main.scrollTop=0;
}
navBtns.forEach(function(b){b.addEventListener("click",function(){goto(b.dataset.page)})});
$$("[data-goto]").forEach(function(b){b.addEventListener("click",function(){goto(b.dataset.goto)})});

/* ---------- 首页常用操作 ---------- */
$("#qEnv").addEventListener("click",function(){
  openDialog("环境检查",
    "<p>这台机器可以开始游戏，逐项结果如下。</p><div class='checklist'>"+
    "<div class='row'><div class='rt'><b>显卡与驱动</b><span>RX 6650 XT · 驱动 25.12.1 · ReBAR 已开启</span></div><div class='rend'><span class='state ok'>通过</span></div></div>"+
    "<div class='row'><div class='rt'><b>显存预算</b><span>可用 6.8GB，日常 5.9–6.1GB，剧情预留 0.8GB</span></div><div class='rend'><span class='state ok'>通过</span></div></div>"+
    "<div class='row'><div class='rt'><b>着色器缓存</b><span>12,408 个已预编译，进游戏不用现编译</span></div><div class='rend'><span class='state ok'>通过</span></div></div>"+
    "<div class='row'><div class='rt'><b>异步计算</b><span>实验性功能未开启，不影响正常游玩</span></div><div class='rend'><span class='state warn'>未开启</span></div></div>"+
    "</div>",[{label:"知道了",solid:true}],this);
});
function communityToast(){toast("演示版还没绑定社区地址。正式版点这里会打开测试与反馈区")}
$("#qCommunity").addEventListener("click",communityToast);
$("#btnCommunity2").addEventListener("click",communityToast);
$("#qFiles").addEventListener("click",function(){toast("演示版不打开真实目录。正式版会定位到 D:\\Games\\MagicNative")});

/* ---------- 开关：只用在立即生效处 ---------- */
function flipSwitch(sw){
  var on=sw.getAttribute("aria-checked")==="true";
  sw.setAttribute("aria-checked",String(!on));
  return !on;
}
$$("[data-toggle]").forEach(function(sw){
  sw.addEventListener("click",function(){
    var on=flipSwitch(sw);
    toast(sw.getAttribute("aria-label")+(on?"已开启，退出游戏时会自动备份":"已关闭，之后退出游戏不会自动备份"));
  });
});

/* ---------- 设置：立即保存，状态行预留空间不跳版 ---------- */
var setStatus=$("#setStatus");
function saved(msg){setStatus.innerHTML="所有设置即时生效 · <b>已保存</b> · "+msg+"。"}
function snapshotSettings(){
  var s={segs:[],switches:[],tier:null,rcas:$("#rangeRcas").value};
  $$("#setMain [data-seg]").forEach(function(seg){
    var idx=0;$$("button",seg).forEach(function(b,i){if(b.classList.contains("on"))idx=i});
    s.segs.push(idx);
  });
  $$("#setMain .switch").forEach(function(sw){s.switches.push(sw.getAttribute("aria-checked"))});
  var t=$("#tiers .tier.on");s.tier=t?t.dataset.tier:null;
  return s;
}
function applySnapshot(s){
  $$("#setMain [data-seg]").forEach(function(seg,i){
    $$("button",seg).forEach(function(b,j){b.classList.toggle("on",j===s.segs[i])});
  });
  $$("#setMain .switch").forEach(function(sw,i){sw.setAttribute("aria-checked",s.switches[i])});
  $$("#tiers .tier").forEach(function(c){
    var on=c.dataset.tier===s.tier;
    c.classList.toggle("on",on);c.setAttribute("aria-checked",String(on));
  });
  $("#rangeRcas").value=s.rcas;$("#rcasVal").textContent=(s.rcas/100).toFixed(2);
  applyUpscaleState();updateHeroPreset();
}
var defaultSnapshot=snapshotSettings();
function updateHeroPreset(){
  var tier=$("#tiers .tier.on").dataset.tier;
  $("#heroPreset").textContent=tier==="8GB Balanced"?"默认配置 · 1080p · FSR 4 INT8 极致画质 77%":tier;
}
function applyUpscaleState(){
  var on=$("#segUpscale button.on");
  var off=on&&on.textContent==="关闭";
  $("#segQuality").classList.toggle("disabled",!!off);
  $("#segQuality").setAttribute("aria-disabled",String(!!off));
  $("#upscaleQualityNote").textContent=off?"超分关着的时候这一项不生效":"质量越高画面越干净，帧时间越长";
}
$$("#setMain [data-seg]").forEach(function(seg){
  seg.addEventListener("click",function(e){
    var b=e.target.closest("button");if(!b||b.classList.contains("on"))return;
    if(seg.classList.contains("disabled"))return;
    $$("button",seg).forEach(function(x){x.classList.toggle("on",x===b)});
    if(seg.id==="segUpscale")applyUpscaleState();
    saved(seg.dataset.label+"改为「"+b.textContent+"」");
  });
});
$$("[data-set-switch]").forEach(function(sw){
  sw.addEventListener("click",function(){
    var on=flipSwitch(sw);
    saved(sw.getAttribute("aria-label")+(on?"已开启":"已关闭"));
  });
});
$("#rangeRcas").addEventListener("input",function(){$("#rcasVal").textContent=(this.value/100).toFixed(2)});
$("#rangeRcas").addEventListener("change",function(){saved("RCAS 锐化改为 "+(this.value/100).toFixed(2))});
$$("#tiers .tier").forEach(function(card){
  card.addEventListener("click",function(){
    if(card.classList.contains("on"))return;
    $$("#tiers .tier").forEach(function(c){
      var on=c===card;c.classList.toggle("on",on);c.setAttribute("aria-checked",String(on));
    });
    updateHeroPreset();
    saved("显存档位改为 "+card.dataset.tier);
  });
});
$("#btnResetSet").addEventListener("click",function(){
  var before=snapshotSettings();
  applySnapshot(defaultSnapshot);
  setStatus.innerHTML="所有设置即时生效 · <b>已保存</b> · 已恢复默认。";
  toast("已恢复默认设置","撤销",function(){
    applySnapshot(before);
    setStatus.innerHTML="所有设置即时生效 · <b>已保存</b> · 已撤销，回到恢复前的设置。";
  });
});
applyUpscaleState();

/* 异步计算：先讲清风险再开，存档不受影响 */
$("#swAsync").addEventListener("click",function(){
  var sw=this,on=sw.getAttribute("aria-checked")==="true";
  if(on){flipSwitch(sw);saved("异步计算重叠已关闭");return}
  openDialog("开启异步计算重叠？",
    "<p>它能把城镇帧时间里约 11ms 的空等填掉，市区有望从 20 帧往 25 帧走。</p>"+
    "<p>但当前版本开启后会闪退，报错是 <span class='num'>DXGI_ERROR_DEVICE_REMOVED</span>，大概率是跨队列资源状态没对齐。闪退不会动你的存档，关掉这个开关就恢复原样。</p>",
    [{label:"先不开"},{label:"仍要开启",fn:function(){
      flipSwitch(sw);saved("异步计算重叠已开启（实验性）");
    }}],sw);
});

/* 设置分类导航 + 搜索 */
var catBtns=$$("#setCats button");
catBtns.forEach(function(b){
  b.addEventListener("click",function(){
    catBtns.forEach(function(x){x.classList.toggle("on",x===b)});
    var sec=$("#set-"+b.dataset.cat);
    if(sec)sec.scrollIntoView({behavior:reduced?"auto":"smooth",block:"start"});
  });
});
main.addEventListener("scroll",function(){
  if(!$("#page-settings").classList.contains("on"))return;
  var top=main.getBoundingClientRect().top,current=null;
  $$(".set-sec").forEach(function(sec){
    if(sec.style.display==="none")return;
    if(sec.getBoundingClientRect().top-top<140)current=sec.dataset.cat;
  });
  if(current)catBtns.forEach(function(x){x.classList.toggle("on",x.dataset.cat===current)});
},{passive:true});
$("#setSearch").addEventListener("input",function(){
  var q=this.value.trim().toLowerCase(),any=false;
  $$(".set-sec").forEach(function(sec){
    var secMatch=false;
    $$("[data-search]",sec).forEach(function(row){
      var hit=!q||row.dataset.search.toLowerCase().indexOf(q)>-1||
        row.textContent.toLowerCase().indexOf(q)>-1;
      row.style.display=hit?"":"none";
      if(hit)secMatch=true;
    });
    if(q&&sec.querySelector("h3").textContent.toLowerCase().indexOf(q)>-1){
      $$("[data-search]",sec).forEach(function(r){r.style.display=""});secMatch=true;
    }
    sec.style.display=(!q||secMatch)?"":"none";
    if(secMatch)any=true;
  });
  $("#setEmpty").style.display=q&&!any?"block":"none";
});

/* ---------- 配置页 ---------- */
var profiles=[
  {name:"默认配置",file:"profiles/default.json",tier:"8GB Balanced",
   output:"1080p · FSR 4 INT8 极致画质 77%",vram:"6.0 / 6.8 GB",fps:"平均 31.1 FPS（海边 38–40 · 城镇 25 · 市区 20）",active:true,
   overrides:[["显存档位","8GB Balanced"],["硬件光追","硬件加速"],["RCAS","0.40"],["异步计算","关闭"]]},
  {name:"剧情稳显存",file:"profiles/story-vram.json",tier:"8GB Balanced",
   output:"1080p · FSR 4 INT8 极致画质 77%",vram:"5.6 / 6.8 GB",fps:"未单独实测",active:false,
   overrides:[["显存档位","8GB Balanced"],["剧情预算切换","开"],["纹理","标准 85%"],["异步计算","关闭"]]},
  {name:"光追截屏预设 · 海湾大桥日落 1440p 极致画质（仅截图，不建议日常游玩）",file:"profiles/rt-screenshot-1440p.json",tier:"8GB Balanced",
   output:"1440p · FSR 4 INT8 极致画质 77%",vram:"6.7 / 6.8 GB",fps:"仅截图，未测帧率",active:false,
   overrides:[["显存档位","8GB Balanced"],["硬件光追","硬件加速"],["视距","超高"],["动态模糊","关"]]},
  {name:"城镇低延迟竞技",file:"profiles/town-low-latency.json",tier:"6GB Compact",
   output:"1080p · FSR 均衡 67%",vram:"5.4 / 6.8 GB",fps:"城镇优先，未单独实测",active:false,
   overrides:[["显存档位","6GB Compact"],["帧生成","关闭"],["人群密度","低"],["车流密度","低"]]}
];
var profIndex=0;
function renderProfiles(){
  var list=$("#profList");list.innerHTML="";
  profiles.forEach(function(p,i){
    var b=document.createElement("button");
    b.className="prof-item"+(i===profIndex?" on":"");
    b.title=p.name;
    b.innerHTML="<span class='pt'><b></b><span class='num'></span><span class='meta num'></span></span>"+
      (p.active?"<span class='inuse'>使用中</span>":"");
    b.querySelector("b").textContent=p.name;
    b.querySelector("span.num").textContent=p.file;
    b.querySelector("span.meta").textContent=p.output.split(" · ")[0]+" · 显存 "+p.vram;
    b.addEventListener("click",function(){profIndex=i;renderProfiles()});
    list.appendChild(b);
  });
  var p=profiles[profIndex],d=$("#profDetail");
  var ov=p.overrides.map(function(o){return "<span>"+o[0]+" <b>"+o[1]+"</b></span>"}).join("");
  d.innerHTML="<h3 style='font-size:var(--fs-3);white-space:nowrap;overflow:hidden;text-overflow:ellipsis'></h3>"+
    "<div class='kv' style='margin-top:8px'><span class='k'>JSON 路径</span><span class='v num'>"+p.file+"</span></div>"+
    "<div class='kv'><span class='k'>输出</span><span class='v'>"+p.output+"</span></div>"+
    "<div class='kv'><span class='k'>显存占用</span><span class='v num'>"+p.vram+"</span></div>"+
    "<div class='kv'><span class='k'>平均帧率</span><span class='v num'>"+p.fps+"</span></div>"+
    "<div style='margin-top:16px'><div style='font-size:var(--fs-1);color:var(--text-tertiary)'>覆盖项</div><div class='overrides'>"+ov+"</div></div>"+
    "<div class='detail-acts'>"+
    (p.active?"<span style='font-size:var(--fs-1);color:var(--text-secondary)'>使用中，下次启动就用这份。</span>"
             :"<button class='btn small solid' id='profActivate' style='min-height:38px'>设为使用中</button>")+
    "<button class='btn small' id='profCopy'>复制</button>"+
    "<button class='btn small ghost' id='profExport'>导出</button>"+
    "<button class='btn small text danger-text' id='profDelete'>删除</button>"+
    "</div>";
  syncProfileMenu();
  d.querySelector("h3").textContent=p.name;
  d.querySelector("h3").title=p.name;
  var act=$("#profActivate");
  if(act)act.addEventListener("click",function(){
    profiles.forEach(function(x){x.active=false});p.active=true;renderProfiles();
    toast("已设为使用中：「"+p.name+"」，当前存档已自动备份");
  });
  $("#profCopy").addEventListener("click",function(){
    var copy=JSON.parse(JSON.stringify(p));
    copy.name=p.name+" 的副本";copy.active=false;
    copy.file="profiles/profile-"+(profiles.length+1)+".json";
    profiles.push(copy);profIndex=profiles.length-1;renderProfiles();
    toast("已复制出一份新配置，改动在设置页里做");
  });
  $("#profExport").addEventListener("click",function(){
    var blob=new Blob([JSON.stringify(p,null,2)],{type:"application/json"});
    var a=document.createElement("a");
    a.href=URL.createObjectURL(blob);
    a.download=p.file.split("/").pop();
    a.click();
    setTimeout(function(){URL.revokeObjectURL(a.href)},2000);
    toast("已导出 "+a.download);
  });
  var del=$("#profDelete");
  if(del)del.addEventListener("click",function(){
    if(profiles.length<=1){toast("至少保留一份配置，这份删不掉");return}
    var idx=profiles.indexOf(p),wasActive=p.active;
    profiles.splice(idx,1);
    if(wasActive&&profiles.length)profiles[0].active=true;
    profIndex=Math.max(0,Math.min(profIndex,profiles.length-1));
    renderProfiles();
    toast("已删除「"+p.name+"」"+(wasActive?"，已自动切换到「"+profiles[0].name+"」":"，使用中的配置没受影响"),"撤销",function(){
      profiles.forEach(function(x){x.active=false});
      profiles.splice(Math.min(idx,profiles.length),0,p);
      if(!wasActive){var cur=profiles.filter(function(x){return x!==p})[0];if(cur)cur.active=true}
      else p.active=true;
      profIndex=idx;renderProfiles();
    });
  });
}
function syncProfileMenu(){
  var active=profiles.filter(function(x){return x.active})[0]||profiles[0];
  if(active)$("#profileLabel").textContent=active.name;
  var menu=$("#profileMenu");menu.innerHTML="";
  profiles.forEach(function(p,i){
    var b=document.createElement("button");
    b.setAttribute("role","menuitem");
    b.innerHTML="<span style='overflow:hidden;text-overflow:ellipsis'></span>"+(p.active?"<span>使用中</span>":"");
    b.firstChild.textContent=p.name;b.title=p.name;
    b.addEventListener("click",function(){
      profiles.forEach(function(x){x.active=false});p.active=true;profIndex=i;
      renderProfiles();toggleProfileMenu(false);
      toast("已切换到「"+p.name+"」，当前存档已自动备份");
    });
    menu.appendChild(b);
  });
}
var profileMenuTimer=null;
function toggleProfileMenu(force){
  var menu=$("#profileMenu"),btn=$("#btnProfile");
  var open=typeof force==="boolean"?force:!menu.classList.contains("open");
  clearTimeout(profileMenuTimer);
  if(open){menu.classList.remove("closing");menu.classList.add("open")}
  else if(menu.classList.contains("open")){
    menu.classList.remove("open");menu.classList.add("closing");
    profileMenuTimer=setTimeout(function(){menu.classList.remove("closing")},reduced?0:150);
  }
  btn.setAttribute("aria-expanded",String(open));
}
$("#btnProfile").addEventListener("click",function(e){e.stopPropagation();toggleProfileMenu()});
document.addEventListener("click",function(e){
  if(!$("#profileMenu").contains(e.target))toggleProfileMenu(false);
});
renderProfiles();
$("#btnNewProfile").addEventListener("click",function(){
  var n=profiles.length+1;
  profiles.push({name:"新配置 "+n,file:"profiles/profile-"+n+".json",tier:"8GB Balanced",
    output:"1080p · FSR 4 INT8 极致画质 77%",vram:"6.0 / 6.8 GB",fps:"未实测",active:false,
    overrides:[["显存档位","8GB Balanced"],["硬件光追","硬件加速"],["RCAS","0.40"],["异步计算","关闭"]]});
  profIndex=profiles.length-1;renderProfiles();
  toast("已新建配置，改动在设置页里做，确认后再设为使用中");
});
$("#btnImport").addEventListener("click",function(){$("#fileImport").click()});
$("#fileImport").addEventListener("change",function(){
  var input=this;
  if(!input.files||!input.files[0])return;
  var file=input.files[0];
  function fail(why){
    openDialog("没导入「"+file.name+"」",
      "<p>"+why+"</p><p>原有配置一份没动，正在使用的还是原来那份。换一份从启动器导出的 JSON 再试。</p>",
      [{label:"知道了",solid:true}],$("#btnImport"));
    input.value="";
  }
  if(!/\.json$/i.test(file.name)){fail("这个文件不是 JSON，启动器读不了。");return}
  var reader=new FileReader();
  reader.onload=function(){
    try{JSON.parse(reader.result)}
    catch(e){fail("文件内容不是有效的 JSON，可能导出时损坏了。");return}
    profiles.push({name:file.name.replace(/\.json$/i,""),file:"profiles/"+file.name,tier:"待确认",
      output:"导入后在设置里核对",vram:"未实测",fps:"未实测",active:false,
      overrides:[["来源","导入的 JSON"],["异步计算","关闭"]]});
    profIndex=profiles.length-1;renderProfiles();
    toast("已导入 "+file.name+"。设为使用中之前，先核对显存档位");
    input.value="";
  };
  reader.onerror=function(){fail("读取文件时出错了，文件可能被占用。")};
  reader.readAsText(file);
});

/* ---------- 列表删除：邻居补位（FLIP） ---------- */
function flipRerender(listEl,renderFn){
  var before={};
  $$(".item",listEl).forEach(function(el){
    before[el.dataset.key]=el.getBoundingClientRect().top;
  });
  renderFn();
  if(reduced)return;
  $$(".item",listEl).forEach(function(el){
    var old=before[el.dataset.key];
    if(old==null)return;
    var dy=old-el.getBoundingClientRect().top;
    if(!dy)return;
    el.style.transform="translateY("+dy+"px)";
    el.style.transition="none";
    requestAnimationFrame(function(){
      el.style.transition="transform 280ms cubic-bezier(.65,0,.35,1)";
      el.style.transform="";
      setTimeout(function(){el.style.transition=""},300);
    });
  });
}

/* ---------- 存档 ---------- */
var saves=[
  {name:"主线第三章",time:"2026-12-30 23:41",size:"18.4 MB",profile:"默认配置",note:"退出时自动备份"},
  {name:"市区银行劫案前快照",time:"2026-12-30 22:17",size:"18.1 MB",profile:"剧情稳显存",note:"进剧情前自动备份"},
  {name:"海湾大桥日落",time:"2026-12-29 21:03",size:"17.9 MB",profile:"光追截屏预设",note:"手动备份"}
];
function renderSaves(animateFirst){
  var list=$("#saveList");list.innerHTML="";
  saves.forEach(function(sv,i){
    var el=document.createElement("div");
    el.className="save-row item"+(animateFirst&&i===0?" new":"");
    el.dataset.key=sv.name+sv.time;
    el.setAttribute("role","row");
    el.innerHTML="<div class='sn'><b></b><span></span></div>"+
      "<span class='sc num'></span><span class='sc num'></span><span class='sc'></span>"+
      "<span class='sacts'><button class='btn small' data-restore>恢复</button>"+
      "<button class='btn small text danger-text' data-del>删除</button></span>";
    var b=el.querySelector("b");b.textContent=sv.name;b.title=sv.name;
    el.querySelector(".sn span").textContent=sv.note;
    var cells=el.querySelectorAll(".sc");
    cells[0].textContent=sv.time;cells[1].textContent=sv.size;
    cells[2].textContent=sv.profile;cells[2].title=sv.profile;
    el.querySelector("[data-restore]").onclick=function(){
      openDialog("恢复这份存档？",
        "<p>将用「"+sv.name+"」覆盖当前进度。覆盖前会先把当前进度自动备份一份，恢复错了也能换回来。</p>",
        [{label:"取消"},{label:"恢复这份存档",solid:true,fn:function(){
          toast("已恢复「"+sv.name+"」，恢复前的进度已另行备份");
        }}],this);
    };
    el.querySelector("[data-del]").onclick=function(){
      el.classList.add("leaving");
      setTimeout(function(){
        var idx=saves.indexOf(sv);saves.splice(idx,1);
        flipRerender(list,function(){renderSaves(false)});
        toast("已删除「"+sv.name+"」，其他备份没受影响","撤销",function(){
          saves.splice(Math.min(idx,saves.length),0,sv);renderSaves(false);
        });
      },reduced?0:190);
    };
    list.appendChild(el);
  });
  $("#saveEmpty").style.display=saves.length?"none":"block";
  $("#qSaveNote").textContent=saves.length+" 份备份";
}
renderSaves(false);
$("#btnSaveFolder").addEventListener("click",function(){
  toast("演示版不打开真实目录。正式版会定位到 saves\\backup 文件夹");
});
$("#btnBackup").addEventListener("click",function(){
  var btn=this;btn.disabled=true;btn.innerHTML="<span class='spin'></span>备份中…";
  setTimeout(function(){
    btn.disabled=false;btn.textContent="立即备份";
    var now=new Date(),pad=function(n){return (n<10?"0":"")+n};
    var active=profiles.filter(function(x){return x.active})[0];
    saves.unshift({name:"手动备份 · 刚刚",
      time:now.getFullYear()+"-"+pad(now.getMonth()+1)+"-"+pad(now.getDate())+" "+pad(now.getHours())+":"+pad(now.getMinutes()),
      size:"18.4 MB",profile:active?active.name:"默认配置",note:"手动备份"});
    renderSaves(true);
    toast("备份完成，一共 "+saves.length+" 份");
  },reduced?50:750);
});

/* ---------- 模组 ---------- */
var mods=[
  {name:"RDNA 2 显存流送节流补丁",meta:"城区流式加载时给纹理池留出余量，过剧情不抢预算",on:true,ver:"v1.2.4",state:"已启用 · 无冲突"},
  {name:"城区车流与行人密度微调包",meta:"市区车流和行人密度小幅上调，帧时间变化在日志里能看到",on:true,ver:"v0.9.1",state:"已启用 · 无冲突"},
  {name:"第三方锐化与色温后处理注入器",meta:"与内置 RCAS 重复注入，两边一起开画面会过锐",on:false,ver:"v2.0.0-beta",state:"冲突 · 与内置 RCAS 重复注入"},
  {name:"夜间霓虹反射增强贴图",meta:"夜间招牌和湿路面的反射贴图替换包",on:false,ver:"v1.0.3",state:"已禁用 · 未加载"}
];
(function renderMods(){
  var list=$("#modList");
  mods.forEach(function(m){
    var el=document.createElement("div");el.className="item";
    el.innerHTML="<div class='it'><b></b><span></span></div>"+
      "<span class='itag num'>"+m.ver+"</span>"+
      "<span class='mod-state' data-mod-state></span>"+
      "<button class='switch' role='switch' aria-checked='"+m.on+"' aria-label='"+m.name+"'></button>";
    var b=el.querySelector("b");b.textContent=m.name;b.title=m.name;
    el.querySelector(".it span").textContent=m.meta;
    var st=el.querySelector("[data-mod-state]");
    function paint(){
      st.textContent=m.state;
      st.style.color=m.state.indexOf("冲突")===0?"var(--status-warn)":
        m.on?"var(--status-ok)":"var(--text-secondary)";
      st.style.fontWeight="600";
    }
    paint();
    el.querySelector(".switch").onclick=function(){
      var on=flipSwitch(this);m.on=on;
      if(m.ver==="v2.0.0-beta"){
        m.state=on?"冲突 · 与内置 RCAS 重复注入":"冲突 · 与内置 RCAS 重复注入";
        paint();
        toast(on?"「"+m.name+"」已启用，但和内置 RCAS 重复注入，画面可能过锐":"「"+m.name+"」已关闭，冲突解除");
        return;
      }
      m.state=on?"已启用 · 无冲突":"已禁用 · 未加载";
      paint();
      toast("「"+m.name+"」"+(on?"已启用":"已禁用")+"，下次启动生效");
    };
    list.appendChild(el);
  });
})();
$("#btnModFolder").onclick=function(){toast("演示版不打开真实目录。正式版会定位到 mods 文件夹")};
$("#btnAddMod").onclick=function(){
  openDialog("添加模组",
    "<p>把模组文件夹拖进 <span class='num'>D:\\Games\\MagicNative\\mods</span>，回到这一页就会出现在这里，默认不启用。</p>"+
    "<p>启用前先看状态列：写着冲突的模组和内置功能重复注入，一起开画面会出问题。</p>",
    [{label:"知道了",solid:true}],this);
};
$("#btnModCheck").onclick=function(){
  var btn=this;btn.disabled=true;btn.textContent="检查中…";
  setTimeout(function(){btn.disabled=false;btn.textContent="检查模组冲突";
    var conflict=mods.filter(function(m){return m.on&&m.state.indexOf("冲突")===0}).length;
    toast(conflict?"发现 "+conflict+" 个冲突模组正在启用，建议先关掉再启动":
      "检查完成：已启用的模组无冲突，第三方锐化注入器与内置 RCAS 冲突，保持关闭即可")},reduced?50:800);
};

/* ---------- 日志：状态不只靠颜色，带文字等级 ---------- */
var logLines=[
  ["23:41:02","ok","MagicNative v1.1.0 启动，显卡 RX 6650 XT (RDNA 2 Navi 23, 8GB)"],
  ["23:41:02","info","ReBAR 已启用，可用显存预算 6.8GB，日常占用 6.0GB（浮动 5.9–6.1，最低 5.4）"],
  ["23:41:03","ok","着色器缓存命中 12,408 / 12,408，无需重新编译"],
  ["23:41:05","info","载入默认配置 profiles/default.json，1080p · FSR 4 INT8 极致画质 77% · RCAS 0.40"],
  ["23:52:18","info","进入市区，平均 31.1 FPS，GPU busy 29ms，市区 20 FPS，空等约 11ms"],
  ["23:58:44","warn","剧情显存峰值：触及 6.5 / 6.8 GB，预算切换驱逐远景资产后回落 6.0GB，未丢失进度"],
  ["00:03:11","info","异步计算保持关闭（实验性功能，开启可能闪退）"],
  ["00:03:12","err","异步计算实验记录：设备被移除（DXGI_ERROR_DEVICE_REMOVED）。存档完好，下一步：保持异步计算关闭，更新到修复版后再试"],
  ["00:12:37","ok","退出游戏，存档自动备份完成 (18.4 MB)，本会话 0 崩溃"]
];
var levelTag={ok:"[正常]",info:"[信息]",warn:"[警告]",err:"[错误]"};
var logFilter="all",logQuery="";
function renderLogs(){
  var box=$("#logBox");box.innerHTML="";
  var shown=0;
  logLines.forEach(function(l){
    if(logFilter==="info"&&l[1]!=="info"&&l[1]!=="ok")return;
    if(logFilter==="warn"&&l[1]!=="warn")return;
    if(logFilter==="err"&&l[1]!=="err")return;
    if(logQuery&&l[2].toLowerCase().indexOf(logQuery)<0)return;
    shown++;
    var d=document.createElement("div");
    var cls=l[1]==="warn"?"lw":l[1]==="err"?"le":l[1]==="ok"?"lok":"";
    d.innerHTML="<span class='lt'>["+l[0]+"]</span> <span class='lv "+cls+"'>"+levelTag[l[1]]+"</span> <span></span>";
    d.querySelector("span:last-child").textContent=l[2];
    box.appendChild(d);
  });
  if(!shown)box.innerHTML="<div class='lt'>这个筛选下没有记录。换个筛选或清掉搜索词。</div>";
}
renderLogs();
$("#logFilter").addEventListener("click",function(e){
  var b=e.target.closest("button");if(!b)return;
  $$("button",this).forEach(function(x){x.classList.toggle("on",x===b)});
  logFilter=b.dataset.f;renderLogs();
});
$("#logSearch").addEventListener("input",function(){
  logQuery=this.value.trim().toLowerCase();renderLogs();
});
$("#btnCopyLog").onclick=function(){
  var text=logLines.map(function(l){return "["+l[0]+"] "+levelTag[l[1]]+" "+l[2]}).join("\n");
  function fail(){toast("没复制成：浏览器拒绝了剪贴板访问。日志还在，可以手动选中文本复制")}
  if(navigator.clipboard&&navigator.clipboard.writeText){
    navigator.clipboard.writeText(text).then(function(){toast("日志已复制，粘贴给排查的人就行")},fail);
  }else fail();
};
$("#btnClearLog").onclick=function(){
  var backup=logLines.slice();logLines=[];
  renderLogs();
  toast("日志已清空，游戏和存档没受影响","撤销",function(){logLines=backup;renderLogs()});
};
$("#btnLogFolder").onclick=function(){toast("演示版不打开真实目录。正式版会定位到 logs 文件夹")};
$("#btnExportDiag").onclick=function(){
  var head="MagicNative-AMD v1.1.0 诊断报告\nRX 6650 XT · RDNA 2 Navi 23 · ReBAR 已启用（可用 6.8GB）\n平均 31.1 FPS · GPU busy 29ms · 显存 6.0 / 6.8 GB（最低 5.4）· 0 崩溃\n\n";
  var text=head+logLines.map(function(l){return "["+l[0]+"] "+levelTag[l[1]]+" "+l[2]}).join("\n");
  var blob=new Blob([text],{type:"text/plain;charset=utf-8"});
  var a=document.createElement("a");
  a.href=URL.createObjectURL(blob);a.download="magicnative-diagnostic.txt";a.click();
  setTimeout(function(){URL.revokeObjectURL(a.href)},2000);
  toast("诊断报告已导出，附上显卡型号一起发给排查的人");
};

/* ---------- 更多菜单：有入场也有退场 ---------- */
var moreBtn=$("#btnMore"),moreMenu=$("#moreMenu"),menuTimer=null;
function toggleMenu(force){
  var open=typeof force==="boolean"?force:!moreMenu.classList.contains("open");
  clearTimeout(menuTimer);
  if(open){
    moreMenu.classList.remove("closing");moreMenu.classList.add("open");
  }else if(moreMenu.classList.contains("open")){
    moreMenu.classList.remove("open");moreMenu.classList.add("closing");
    menuTimer=setTimeout(function(){moreMenu.classList.remove("closing")},reduced?0:150);
  }
  moreBtn.setAttribute("aria-expanded",String(open));
}
moreBtn.addEventListener("click",function(e){e.stopPropagation();toggleMenu()});
document.addEventListener("click",function(e){
  if(!moreMenu.contains(e.target))toggleMenu(false);
});
moreMenu.addEventListener("click",function(e){
  var b=e.target.closest("button[data-act]");if(!b)return;
  toggleMenu(false);
  var act=b.dataset.act;
  if(act==="folder")toast("演示版不打开真实目录。正式版会定位到游戏文件夹");
  if(act==="diag")toast("诊断包已生成：日志、显存曲线和闪退记录都在里面");
  if(act==="verify")verifyFiles();
  if(act==="shader")shaderPrep();
  if(act==="replay"){goto("home");playIntro()}
});
function verifyFiles(){
  openDialog("验证文件完整性",
    "<p>正在逐个核对原生构建文件，缺失或损坏的会自动重新准备。取消不会动已有文件。</p>"+
    "<div class='progress'><i id='vfBar'></i></div>"+
    "<p class='num' id='vfText' style='margin-top:10px'>0%</p>",
    [{label:"取消验证"}],moreBtn);
  var p=0,timer=setInterval(function(){
    p+=4+Math.random()*7;if(p>=100){p=100;clearInterval(timer);
      var t=$("#vfText");if(t)t.textContent="全部完整，没有需要修复的文件";
      setTimeout(function(){closeDialog();toast("文件验证通过，可以放心开始游戏")},650);}
    var bar=$("#vfBar"),txt=$("#vfText");
    if(bar)bar.style.width=p+"%";
    if(txt&&p<100)txt.textContent=Math.floor(p)+"% · 已核对 "+Math.floor(p*38.4)+" / 3,842 个文件";
  },reduced?30:130);
  dlgCleanup=function(){clearInterval(timer)};
}

/* ---------- 首次启动：着色器准备 ---------- */
function shaderPrep(){
  var steps=[
    ["构建原生程序","把游戏构建成这台机器的 Windows 程序","约 4 分钟"],
    ["预编译着色器","12,408 个，按 RX 6650 XT 特化","约 5 分钟"],
    ["整理纹理池","按 6.8GB 预算裁剪和去重","约 1 分钟"],
    ["首次备份存档","准备完成后再进游戏","几秒"]
  ];
  var html="<p>第一次启动要先做一遍准备，之后每次打开都是直接玩。演示里把 11 分钟压缩成了几秒。</p><div class='steps'>";
  steps.forEach(function(s,i){
    html+="<div class='step' data-step='"+i+"'><span class='sd'></span><span>"+s[0]+"<span style='color:var(--text-tertiary);font-size:var(--fs-1)'> · "+s[1]+"</span></span><span class='sn2 num'>"+s[2]+"</span></div>";
  });
  html+="</div><div class='progress'><i id='spBar'></i></div><p class='num' id='spText' style='margin-top:10px'>准备中… 0%</p>";
  openDialog("首次启动准备",html,[{label:"取消准备"}],moreBtn);
  var idx=0,p=0;
  function setStep(i,cls,mark){
    var el=$("[data-step='"+i+"']");if(!el)return;
    el.className="step "+cls;el.querySelector(".sd").textContent=mark||"";
  }
  setStep(0,"doing");
  var timer=setInterval(function(){
    p+=2.2+Math.random()*3.4;
    var cur=Math.min(steps.length-1,Math.floor(p/100*steps.length));
    if(cur>idx){setStep(idx,"done","✓");idx=cur;setStep(idx,"doing")}
    if(p>=100){
      p=100;clearInterval(timer);setStep(steps.length-1,"done","✓");
      var t=$("#spText");if(t)t.textContent="准备完成，下次启动直接进游戏";
      dlgActs.innerHTML="";
      var b=document.createElement("button");b.className="btn small solid";
      b.style.minHeight="38px";b.textContent="开始游戏";
      b.onclick=function(){closeDialog();startGame()};
      dlgActs.appendChild(b);b.focus();
    }
    var bar=$("#spBar"),txt=$("#spText");
    if(bar)bar.style.width=p+"%";
    if(txt&&p<100)txt.textContent="准备中… "+Math.floor(p)+"%";
  },reduced?30:150);
  dlgCleanup=function(){clearInterval(timer)};
}

/* ---------- 开始游戏 ---------- */
var launch=$("#launch"),launchBar=$("#launchBar"),launchText=$("#launchText"),launchTitle=$("#launchTitle");
var launching=false;
function startGame(){
  if(launching)return;launching=true;
  var btn=$("#btnPlay");
  btn.disabled=true;
  btn.innerHTML="<span class='spin'></span><span>正在启动…</span>";
  setTimeout(function(){
    launch.classList.add("open");launch.classList.remove("ready");
    launchTitle.textContent="正在启动";
    var seq=[["载入原生构建…",22],["恢复上次存档：城镇边缘…",48],
             ["纹理池预热，显存预算 6.8GB…",74],["进入海边城市…",100]];
    seq.forEach(function(s,i){
      setTimeout(function(){
        launchText.textContent=s[0];launchBar.style.width=s[1]+"%";
        if(i===seq.length-1)setTimeout(function(){
          launchTitle.textContent="已进入游戏";
          launchText.textContent="演示到这里为止。正式版这时你已经在桥上看日落了。";
          launch.classList.add("ready");
          $("#btnLaunchBack").focus();
        },reduced?60:620);
      },reduced?60:520*(i+1));
    });
  },reduced?60:650);
}
$("#btnPlay").addEventListener("click",startGame);
$("#btnLaunchBack").addEventListener("click",function(){
  launch.classList.remove("open");launchBar.style.width="0";
  var btn=$("#btnPlay");btn.disabled=false;
  btn.innerHTML="<span class='play'></span><span>开始游戏</span>";
  launching=false;
  toast("已回到启动器，存档在退出时自动备份好了");
});

/* ---------- 设置 / 关于动作 ---------- */
$("#btnBrowse").onclick=function(){toast("演示版不打开文件选择。正式版会弹出目录选择框")};
$("#btnCheckUpdate").onclick=function(){
  var btn=this;btn.disabled=true;btn.textContent="检查中…";
  setTimeout(function(){btn.disabled=false;btn.textContent="检查更新";
    toast("已经是最新版本 v1.1.0")},reduced?50:900);
};
$("#btnClearCache").onclick=function(){
  openDialog("清理着色器缓存？",
    "<p>会释放 3.8GB 空间，但下次启动要重新准备约 11 分钟。存档和设置不受影响。</p>",
    [{label:"取消"},{label:"清理缓存",danger:true,fn:function(){
      toast("缓存已清理，下次启动会重新准备着色器");
    }}],this);
};

$("#btnChangelog").onclick=function(){
  openDialog("更新日志",
    "<p><b>v1.1.0</b> · FSR 4 INT8 极致画质 77% 成为默认组合，RCAS 默认 0.40；硬件光追走硬件加速；剧情显存峰值触及 6.5GB 后能回落 6.0GB。</p>"+
    "<p>异步计算仍是实验性，默认关闭：开启可能设备被移除闪退，存档不受影响。市区还差 10 帧，继续修。</p>",
    [{label:"知道了",solid:true}],this);
};

/* ---------- 键盘 ---------- */
document.addEventListener("keydown",function(e){
  if(e.key==="Escape"){
    if(scrim.classList.contains("open"))closeDialog();
    toggleMenu(false);
    return;
  }
  if(e.metaKey||e.ctrlKey||e.altKey)return;
  var tag=(e.target.tagName||"").toLowerCase();
  if(tag==="input"||tag==="select"||tag==="textarea")return;
  var n=parseInt(e.key,10);
  if(n>=1&&n<=7&&!launch.classList.contains("open"))goto(pageOrder[n-1]);
});
})();
