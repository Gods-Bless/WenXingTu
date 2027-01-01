'use strict'
// All student text is escaped at the rendering boundary. No storage, URL
// parameters, external images, linkification or execution of model markup.
const $=s=>document.querySelector(s)
const esc=v=>String(v??'').replace(/[&<>"']/g,c=>({'&':'&amp;','<':'&lt;','>':'&gt;','"':'&quot;',"'":'&#39;'}[c]))
const btn=(op,label,text='',css='',id=0,attrs='')=>`<button type="button" data-op="${op}" data-id="${id}" data-text="${esc(text)}" class="${css}" ${attrs}>${esc(label)}</button>`
const action=(op,label,text='',id=0)=>btn(op,label,text,'primary',id)
const primary=label=>`<button class="primary">${label}</button>`
const flag=t=>`<span class="flag">${esc(t)}</span>`
const notice=t=>t?`<div class="notice" role="status">${esc(t)}</div>`:''
const art=()=>$('#landscape').innerHTML
const pages={ask:'探索问答',map:'我的星图',history:'学习记录',settings:'偏好设置'}
let token='',seq=0,v=null,locked=false,why=false,node='',draft='',problem='',pending=0,pollError=false,stopping=0
function head(){
  $('#nav').innerHTML=v?.profile?Object.entries(pages).map(([k,n])=>btn('page',n,k,'',0,`aria-current="${k===v.page}"`)).join(''):''
  const tag=v?.mode==='offline'?'离线演示':v?.mode==='local'?'本机管理':v?.service?.localModel?'本机模型':'联网讲解'
  $('#identity').innerHTML=v?.profile?`<span class="mode-tag">${tag}</span><span class="profile-name">${esc(v.profile.name)} · ${v.profile.grade} 年级</span><span class="avatar">${esc(Array.from(v.profile.name).at(-1))}</span>`:token?mode():'本机连接'
}
function serviceName(){return v?.service?.name||'DeepSeek'}
function serviceHost(){return v?.service?.host||'api.deepseek.com'}
function mode(){return v.mode==='live'?esc(serviceName())+' · '+esc(v.model):v.mode==='local'?'本机管理':'离线演示'}
function connect(){
  stopping=0;pollError=false
  v=null;token='';seq=0;locked=false;pending=0;resetReading()
  document.body.classList.remove('reading')
  for(const d of document.querySelectorAll('dialog')){d.close();d.replaceChildren()}
  head()
  $('#app').innerHTML=`<div class="pair">${art()}<section>${flag('连接本机问星图')}<h1>从一个问题开始</h1>
  <p>输入启动窗口里显示的 16 位一次性配对码，仅供这台电脑使用。</p>
  <form id="pair" autocomplete="off"><label>本机配对码<input id="pin" placeholder="16 位配对码" type="password" maxlength="32" autocomplete="off" autocapitalize="none" autocorrect="off" spellcheck="false" required></label>
  <div id="issue">${notice(problem)}</div><div class="actions">${primary('连接　→')}<small>仅连接本机，无需输入密钥</small></div></form></section></div>`
  $('#pin').focus()
}
function profiles(){
  const existing=v.profiles.map(p=>`<button data-op="choose" data-id="${p.id}">${esc(p.name)} · ${p.grade} 年级 <span>进入 →</span></button>`).join('')
  return `<div class="pair">${art()}<section>${flag(mode())}<h1>${existing?'今天，谁来提问？':'先认识一下你'}</h1>
  <p>年级帮助老师选择讲解的起点。每次进入都从临时会话开始。档案没有独立密码，共用设备请分开使用系统账户。</p>
  ${existing?`<div class="profiles">${existing}</div>`:''}
  ${notice(v.notice)}
  <form id="create" autocomplete="off"><div class="fields">
  <label>昵称<input id="name" spellcheck="false" autocomplete="off" maxlength="12" value="${existing?'':'小禾'}" placeholder="请勿填真名" required></label>
  <label>年级<select id="grade">${Array.from({length:12},(_,n)=>`<option value="${n+1}" ${n===5?'selected':''}>${n+1} 年级</option>`).join('')}</select></label></div>
  <div class="actions">${primary(existing?'新建档案':'开始探索　→')}<small>档案保存在本机</small></div></form></section></div>`
}
const toggle=(op,name,on,text='',label=name)=>btn(op,name,text,'toggle',0,`aria-label="${esc(label)}" aria-pressed="${on}"`)
function rail(){
  const offline=v.mode==='offline'
  const titles=['蓝光散射','阳光的颜色','傍晚的光路','月光与影子','移动顶点','二分查找','搅拌与溶解']
  const pricing=v.cost?.pricing||(offline?'offline':'estimated')
  const cashTitle=offline?'演示用量 · 不收费':v.mode==='local'?'不会发起模型请求':pricing==='local-free'?'本机模型 · 0 费用':pricing==='provider-billed'?'本档案 · 按服务商账单':'本档案 · 费用估算'
  const cashMain=offline?`${v.cost.calls} 次`:pricing==='local-free'?`${v.cost.calls} 次 · 0 费用`:pricing==='provider-billed'?`${v.cost.calls} 次 · ${v.cost.tokens||0} Token`:`${v.cost.calls} 次 · ${v.cost.paid}`
  const cashSub=pricing==='provider-billed'||pricing==='local-free'?`共享剩余 ${v.cost.remaining} 次 · ${v.cost.tokensLeft??0} Token`:`共享额度剩余 ${v.cost.remaining} 次`
  return `<aside><section>${flag(mode())}
  ${v.mode!=='local'?toggle(v.recording?'private':'enable','本机记录',v.recording)+toggle('setting','允许可选拓展',v.prefs.extend,v.prefs.extend?'focus':'extend'):''}
  ${btn('switch','切换档案　↗')}</section>
  ${offline&&v.page==='ask'?`<section class="examples">${flag('体验场景')}${v.examples.map((q,i)=>`<button data-op="example" data-id="${i}"><small>0${i+1}</small>${titles[i]}</button>`).join('')}</section>`:''}
  <section class="cash"><p class="minor">${cashTitle}</p>
  ${v.mode!=='local'?`<p>${cashMain}</p><small>${cashSub}</small>`:''}
  </section></aside>`
}
function offer(){
  if(!v.offer){
    return v.detour&&v.page==='ask'?`<div class="offer">${flag('可选支线')}<h2>${esc(v.detour)}</h2>${action('detour','进入支线　↗')}</div>`:''
  }
  return `<div class="offer"><div class="row">${flag('可以顺着想一想')}${btn('why',why?'收起依据':'为什么想到这个？','','',0,`aria-expanded="${why}"`)}</div>
  <h2>${esc(v.offer.title)}</h2>
  <div id="reasons" ${why?'':'hidden'}><p>${esc(v.offer.why)}</p><div class="chips">${v.offer.sources.map(n=>btn('detail','查看依据 #'+n,'','chip',n)).join('')}</div></div>
  <div class="actions">${v.mode==='local'?'':action('open','听听看　↗')}${btn('discovery','跳过这条','skip')}<small>${v.mode==='live'?'选择讲解才会请求模型':'可直接继续原题'}</small></div></div>`
}
// Reading positions contain only numbers. The host owns each level's bounded
// display window and decides which questions and answers can be shown.
let positions=[],forking=false,waiting=null,detailTrigger=null
let figureQuote=null,submittedQuote=null,unread=false
function resetReading(keepDraft=false){
  globalThis.teachingPictures?.reset()
  figureQuote=null;submittedQuote=null;unread=false
  positions=[];forking=false;waiting=null;detailTrigger=null;node='';why=false
  if(!keepDraft)draft=''
  $('#readStatus').textContent=''
}
function remember(){
  const box=$('#stream')
  if(!box)return
  const top=box.getBoundingClientRect().top
  const row=Array.from(box.querySelectorAll('.turn')).find(el=>el.getBoundingClientRect().bottom>top)
  positions[v.depth]={number:row?.dataset.number,inset:row?row.getBoundingClientRect().top-top:0,scroll:box.scrollTop}
}
function nextStop(box){
  const visible=box.getBoundingClientRect()
  const message=$('#tail .notice')
  if(message&&message.getBoundingClientRect().top>=visible.bottom)return {row:message,label:'↓ 新提示'}
  const last=box.querySelector(':scope > .turn:last-of-type')
  if(last.getBoundingClientRect().top>visible.top+2)return {row:last,label:'↓ 回到最新'}
  return {label:'↓ 到末尾'}
}
function followScroll(){
  const box=$('#stream')
  if(!box)return
  const below=box.scrollHeight-box.scrollTop-box.clientHeight
  if(waiting){
    if(box.scrollTop<waiting.top-2)waiting.follow=false
    if(below<3&&!waiting.inspecting)waiting.follow=true
    waiting.top=box.scrollTop
  }
  if(below<3)unread=false
  const latest=$('#latest')
  latest.hidden=below<3
  const label=unread?'↓ 有新回答':nextStop(box).label
  if(latest.textContent!==label)latest.textContent=label
}
function readAt(row,inset=0){
  const box=$('#stream')
  box.scrollTop+=row.getBoundingClientRect().top-box.getBoundingClientRect().top-inset
  followScroll()
}
function positionThread(aim){
  const box=$('#stream')
  if(!box)return
  const saved=positions[v.depth]
  const anchor=saved&&box.querySelector('[data-number="'+saved.number+'"]')
  if(aim==='notice'&&$('#tail .notice'))readAt($('#tail .notice'),10)
  else if(aim==='latest'||!saved)readAt(box.querySelector('.turn:last-of-type'))
  else if(anchor)readAt(anchor,-saved.inset>anchor.getBoundingClientRect().height+2?0:saved.inset)
  else{box.scrollTop=saved.number?0:saved.scroll;followScroll()}
  box.addEventListener('scroll',followScroll,{passive:true})
}
function directory(){
  const box=$('#stream'),top=box.getBoundingClientRect().top
  const atEnd=box.scrollHeight-box.scrollTop-box.clientHeight<3
  const current=atEnd?box.querySelector('.turn:last-of-type'):Array.from(box.querySelectorAll('.turn')).find(el=>el.getBoundingClientRect().bottom>top+22)
  const dialog=$('#choice')
  dialog.innerHTML=`<div class="row dialog-head"><h2 id="choiceTitle">问题目录</h2>${btn('dismiss','关闭　×')}</div>
    <p class="minor">${v.depth?'当前支线':'当前主线'} · ${v.turns[0].number>1?'最近 20 轮':'共 '+v.turns.length+' 轮'}</p>
    <div class="questions">${v.turns.map(t=>`<button data-op="jump" data-id="${t.number}" aria-current="${current?.dataset.number===String(t.number)}"><small>${String(t.number).padStart(2,'0')}</small><span>${esc(t.question)}</span></button>`).join('')}</div>`
  dialog.showModal()
  dialog.querySelector('[aria-current=true]')?.scrollIntoView({block:'nearest'})
}
function turn(t){
  const who=t.guides.join(' · ')||'问星图指导者'
  const num=t.number
  return `<article class="turn" data-number="${num}"><h2 tabindex="-1"><span class="ordinal" aria-label="第 ${num} 轮">${String(num).padStart(2,'0')}</span><span>${esc(t.question)}</span></h2>
    <div class="row">${flag(who)}${t.source?btn('detail','记录 #'+t.source,'','minor',t.source):''}</div><p class="answer">${esc(t.answer)}</p></article>`
}
function quoteBox(){
  if(!figureQuote)return ''
  const note=v.mode==='offline'?'离线只演示这一步':'随本次提问发送'
  return `<div id="reference"><div><strong>${note}</strong> ${esc(figureQuote.summary)}</div>
    <button type="button" data-picture="remove" aria-label="移除引用">移除</button></div>`
}
function setFigureQuote(reference){
  if(locked||forking)return
  figureQuote=reference
  $('#reference')?.remove()
  const input=$('#question')
  if(reference)input.insertAdjacentHTML('beforebegin',quoteBox())
  globalThis.teachingPictures?.refresh()
  $('#readStatus').textContent=reference?'已引用。'+reference.summary:'已移除图解引用。'
  fitDraft()
  input.focus({preventScroll:true})
}
function composer(active){
  const offline=v.mode==='offline'
  const privacy=v.recording?'本机明文记录':'临时 · 不保存'
  const conn=offline?'离线':v.service?.localModel?'本机模型':'联网'
  const status=active?`<span class="compact-mode">${conn} · </span>`:''

  return `<form class="compose" id="ask">${quoteBox()}
    <textarea id="question" spellcheck="false" autocomplete="off" rows="${active?1:2}" maxlength="4000" aria-label="${forking?'输入支线问题':'输入问题'}" placeholder="${forking?'写下想在支线里问的问题…':active?'接着问，或换个问题…':offline?'选择预设问题，或试试安全边界示例…':'为什么……'}"></textarea>
    <div class="row compose-foot"><small>${status}${privacy}</small><div class="row">
    ${active&&v.depth<6?btn('fork',forking?'取消支线':'另开支线','','',0,`aria-pressed="${forking}"`):''}
    ${primary(forking?'支线提问　↑':'提问　↑')}</div></div></form>`
}
function thread(){
  const rows=v.turns
  return `<div class="row thread-head">
    <h1>${flag(v.depth?'支线 '+v.depth:'主线')}</h1>
    ${btn('directory','问题目录 · '+rows.length,'','directory',0,'aria-haspopup="dialog"')}
    <button id="latest" data-op="latest" hidden>↓ 回到最新</button>
    ${v.depth?btn('leaveBranch',v.depth===1?'← 回到原题':'← 上一级'):btn('newChat','新对话 ＋')}</div>
    <div class="reader"><section id="stream" tabindex="0" aria-label="本段问答">
    ${rows[0].number>1?'<p class="limit">这里显示本段对话最近的 20 轮。已保存的问答可在「学习记录」中查看。</p>':''}
    ${rows.map(turn).join('')}<div id="tail">${offer()}${notice(v.notice)}</div></section>
    </div>
    ${composer(true)}`
}
function ask(){
  const local=v.mode==='local',offline=v.mode==='offline'
  const start=`<div class="intro">${art()}${flag(local?'本机档案':v.depth?'探索支线':'好奇心的起点')}<h1>${local?'回看自己的探索':'今天想弄懂什么？'}</h1>
    <p>${local?'可以查看星图、管理记录。当前没有接入模型。':offline?'试试预设问题。所有回答均为离线样例。':'说说你刚想到的事，或者你已经想明白的那一部分。'}</p></div>`
  if(local)return start+`<div class="actions">${action('page','我的星图','map')}${btn('page','查看记录','history')}</div>`
  if(!offline&&!v.consent){
    if(v.service?.localModel){
      return start+`<div class="box"><h2>开始前，确认本机模型连接范围</h2>
      <p>回答由本机模型（${esc(serviceHost())} · ${esc(v.model)}）生成。仅连接本机回环地址，不向外部云端发送数据，连接失败也不会回退到云端。提问时会向本机服务发送问题、必要的当前上文、年级、语言和教学偏好。无 API 费用。</p>
      <p>默认不使用星图调整讲解，另行同意后主讲可收到一项相关知识名称与讲法建议。</p><div class="actions">${action('consent','同意本次会话使用本机模型')}${btn('page','只看星图','map')}</div></div>`
    }
    const billing=v.service?.pricing==='provider-billed'?'该模型未内置参考价表，实际费用以服务商账单为准，本机按次数与 Token 上限控制。':'服务商可能处理、留存内容并收费。请勿填写个人信息。'
    return start+`<div class="box"><h2>开始前，确认问题发往哪里</h2>
    <p>回答由 ${esc(serviceName())}（${esc(serviceHost())} · ${esc(v.model)}）生成。提问时会发送问题、必要的当前上文、年级、语言和教学偏好。仅在你主动引用图解时，附上所选示例的条件和相关事实。${billing}</p>
    <p>临时模式仍会联网。默认不使用星图调整讲解，另行同意后主讲可收到一项相关知识名称与讲法建议。</p><div class="actions">${action('consent','同意本次会话联网')}${btn('page','只看星图','map')}</div></div>`
  }
  if(v.turns.length)return thread()
  // The first answer in a new branch can fail before a turn is confirmed.
  const back=v.depth?btn('leaveBranch',v.depth===1?'← 回到原题':'← 回到上一级','','sub'):''
  return `${back}${start}${offer()}${notice(v.notice)}${composer(false)}
    <div class="row"><small>${offline?'体验星图时，先开启本机记录和可选拓展，再依次发送前三个示例。':'重要知识请结合可靠资料核对。'}</small>
    ${btn('page','查看我的星图　→','map')}</div>`
}
// Two columns below the selection keep labels readable on narrow screens.
// Reflow only the illustration, so rotating the device leaves dialogs intact.
function neighbors(all,selected){
  const known=new Set(all.map(x=>x.key))
  return selected.relation
    ?selected.members.map(m=>({...m,key:known.has(m.key)?m.key:''}))
    :all.filter(x=>x.relation&&x.members.some(m=>m.key===selected.key))
}
function drawSky(){
  const svg=$('.sky svg')
  if(!svg)return
  const compact=svg.parentElement.clientWidth<570
  if(svg.dataset.compact===String(compact))return
  svg.dataset.compact=String(compact)
  const selected=v.graph.find(x=>x.key===node)
  const items=neighbors(v.graph,selected).slice(0,6)
  const width=compact?360:720
  const rows=Math.ceil(items.length/2)
  const height=compact?(rows?122+rows*126:120):345
  svg.setAttribute('viewBox',`0 0 ${width} ${height}`)
  const stars=Array.from({length:95},(_,i)=>`<circle cx="${(i*91)%width}" cy="${(i*173+i*i*13)%height}" r="${.42+.32*(i%5)}" opacity=".52" fill="#b7d5ce"/>`).join('')
  function mark(obj,x,y,current){
    const name=obj.name||obj.key
    const limit=compact?(current?17:8):9
    const chars=Array.from(name)
    const cut=chars.length<=limit?limit:Math.min(limit,Math.ceil(chars.length/2))
    const lines=[chars.slice(0,cut).join('')]
    if(chars.length>cut)lines.push(chars.length>cut+limit?chars.slice(cut,cut+limit-1).join('')+'…':chars.slice(cut).join(''))
    const baseY=current?52:42
    const tspans=lines.map((line,idx)=>`<tspan x="0" dy="${idx===0?0:21}">${esc(line)}</tspan>`).join('')
    const role=obj.role?`<text text-anchor="middle" y="${baseY+21*lines.length}" font-size="16" fill="#c0e2d9">${esc(obj.role)}</text>`:''
    return `<g transform="translate(${x} ${y})" ${!current&&obj.key?`role="button" tabindex="0" data-op="node" data-text="${esc(obj.key)}" aria-label="${esc(name)}"`:''}><title>${esc(name)}</title>
      <circle r="${current?28:21}" fill="${current?'#ecb75d':'#21575e'}" stroke="${current?'#ffe2a9':'#a2ded4'}" stroke-width="2"/>
      <path d="M0 -14Q1 -2 13 0Q1 2 0 14Q-1 2 -13 0Q-1 -2 0 -14" fill="${current?'#153b40':'#ffedc2'}"/>
      <text text-anchor="middle" y="${baseY}" font-size="16" fill="#fffaf0">${tspans}</text>${role}</g>`
  }
  const positions=compact
    ?items.map((m,i)=>[items.length===1?180:i%2?272:88,144+126*Math.floor(i/2)])
    :items.length<=2?[[135,148],[585,148]]:[[112,44],[608,44],[112,250],[608,250],[112,147],[608,147]]
  const branches=items.map((m,i)=>{
    const [x,y]=positions[i]
    const path=compact?`M180 ${y} H${x}`:`M360 148 H${x<360?266:454} L${x<360?206:514} ${y} H${x}`
    return `<path d="${path}" stroke="#a6ded7" opacity=".75" stroke-width="1.7" stroke-dasharray="${m.key?'none':'6 6'}"/>`
  }).join('')
  const spine=compact&&rows?`<path d="M180 114 V${positions.at(-1)[1]}" stroke="#a6ded7" opacity=".75" stroke-width="1.7"/>`:''
  svg.innerHTML=stars+spine+branches+items.map((m,i)=>mark(m,...positions[i],false)).join('')+mark(selected,width/2,compact?38:148,true)
}
function map(){
  const all=v.graph,byKey=new Map(all.map(x=>[x.key,x]))
  const links=all.filter(x=>x.relation),points=all.filter(x=>!x.relation)
  const selected=byKey.get(node)||links[0]||points[0]
  const find=v.prefs.links&&!v.offer?action('discovery','发现一条新联系'):''
  if(!selected)return `${flag('个人星图')}<h1>第一颗星，从提问开始</h1><p>当你愿意开启本机记录，老师会把能辨认的知识点和联系整理在这里。还没出现的知识，不代表你不会。</p><div class="actions">${action('page',v.mode==='local'?'查看记录':'去提问',v.mode==='local'?'history':'ask')}</div>`
  node=selected.key
  const near=neighbors(all,selected)
  const items=near.slice(0,6)
  const chips=items=>items.map(x=>btn('node',x.name,x.key,'chip',0,`aria-pressed="${x.key===node}"`)).join('')
  return `<div class="row">${flag(v.profile.name+'的星图')}${find}</div>
    <h1>哪些线索连起来了？</h1>
    ${offer()}
    <div class="sky"><svg role="group" aria-label="选中知识及相邻联系"></svg></div>
    <small>金色星点为当前选择。只展示相邻的部分，虚线表示还没有独立记录的成员。${near.length>6?`当前画布展示 6 / ${near.length} 个相邻项，完整列表见下方。`:''}</small>
    <div class="box" id="knowledge"><div class="row">${flag(selected.relation?'知识联系':'知识点')}<small>${esc(selected.summary)}</small></div>
    <h2 tabindex="-1">${esc(selected.name)}</h2><p>${esc(selected.condition)}</p>
    ${selected.relation?`<p class="minor">${selected.members.map(m=>esc(m.role)+' · '+esc(m.name)).join('　')}</p>`:''}
    ${items.some(m=>m.key)?`<div class="chips neighbors" aria-label="相邻线索">${chips(items.filter(m=>m.key))}</div>`:''}
    ${selected.traces.map(t=>`<button class="trace" data-op="detail" data-id="${t.id}">${esc(t.label)}<span>依据 #${t.id}　→</span></button>`).join('')}
    ${selected.total>selected.traces.length?btn('more','查看更多依据',selected.key):''}</div>
    <h3>知识联系 · ${links.length}</h3><div class="chips">${chips(links)||'暂时没有记录'}</div>
    <h3>知识点 · ${points.length}</h3><div class="chips">${chips(points)}</div>`
}
function records(){
  return `${flag('本机档案 · 共 '+v.count+' 条')}<h1>走过的探索</h1>
  <p>选一条记录，查看原话、注明引用、更正或删除。${v.count>128?'这里只列出最近的 128 条，早期记录可用编号查看。':''}</p>
  ${v.count?`<form class="actions" id="lookup"><label>按记录编号查看<input type="number" required min="1" id="lookupId" placeholder="例如 12"></label>${primary('查看')}</form>`:'<div class="hint">目前没有保存的问答。临时会话结束后，内容不会出现在这里。</div>'}
  <div class="history">${v.history.map(r=>`<button data-op="detail" data-id="${r.id}"><small>#${r.id}</small><span>${r.quoted?'[引用] ':''}${esc(r.question)}</span>→</button>`).join('')}</div>`
}
function settings(){
  const p=v.prefs,c=v.cost
  const setting=(title,desc,control,cls='')=>`<div class="setting${cls?' '+cls:''}"><div><h3>${title}</h3><small>${desc}</small></div>${control}</div>`
  const teams={solo:'单独讲解 · 1 次',joint:'联合讲解 · 1 次',consult:'按需补充 · 最多 2 次',review:'独立评议 · 最多 4 次'}
  const grades=Array.from({length:12},(_,n)=>`<option value="${n+1}" ${n+1===v.profile.grade?'selected':''}>${n+1} 年级</option>`).join('')
  const adaptControl=v.recording
    ?toggle(v.adapt?'adapt':'allowAdapt',v.adapt?'已开启':'已关闭',v.adapt,'off','按星图调整讲解')
    :`<button type="button" class="toggle" aria-label="按星图调整讲解" aria-pressed="false" disabled>需先开启记录</button>`
  const roster=v.teachers?v.teachers.split('\n').map(line=>{
    const [name,remit='']=line.split('　')
    return `<div class="roster-row"><strong>${esc(name)}</strong><span>${esc(remit)}</span></div>`
  }).join(''):''
    const pricing=c.pricing||(v.mode==='offline'?'offline':'estimated')
    const usageHeading=v.mode==='offline'?'模拟用量 · 不收费':pricing==='local-free'?'本机模型用量 · 0 费用':pricing==='provider-billed'?'用量统计 · 按服务商账单':'用量与费用估算'
    const usageLine1=pricing==='estimated'||v.mode==='offline'
      ?`本档案已确认 ${c.calls} 次 · ${c.paid}，待核对 ${c.pending} 次，预留 ${c.reserved} 次。`
      :`本档案已确认 ${c.calls} 次 · ${c.tokens||0} Token，待核对 ${c.pending} 次，预留 ${c.reserved} 次。`
    const usageLine2=pricing==='estimated'||v.mode==='offline'
      ?`共享额度剩余 ${c.remaining} 次 · ${c.left}`
      :`共享剩余 ${c.remaining} 次 · 剩余 Token 上限 ${c.tokensLeft??0}`
    const usageHint=pricing==='local-free'
      ?'仅连接本机回环地址，无 API 费用。导出或跨设备迁移个人知识包可在终端 CLI 使用 /export 与 /import 完成。'
      :'实际费用以服务商账单为准。API 密钥只由启动程序读取。导出或跨设备迁移个人知识包目前可在终端 CLI 使用 /export 与 /import 完成。'
    return `${flag('此档案的选择')}<h1>按你喜欢的节奏</h1>
    ${setting('所在年级','作为讲解深度的初始参考，随时可以调整。',`<select aria-label="所在年级" id="gradeSetting">${grades}</select>`)}
    ${setting('教学配图','在本机绘图和操作，不增加模型调用。纯文字会清除草稿中的图解引用。切换档案或重启服务后恢复智能配图。',`<select aria-label="教学配图" id="pictures">${Object.entries({auto:'智能配图',manual:'按需配图',off:'纯文字'}).map(([key,label])=>`<option value="${key}" ${key===v.pictures?'selected':''}>${label}</option>`).join('')}</select>`)}
    ${setting('简短讲解','简答时不会自动邀请拓展。',toggle('setting',p.brief?'已开启':'已关闭',p.brief,p.brief?'normal':'brief','简短讲解'))}
    ${setting('允许可选拓展','只在适当时机提供一条邀请。',toggle('setting',p.extend?'已允许':'专注原题',p.extend,p.extend?'focus':'extend','允许可选拓展'))}
    ${setting('星图关联发现','自动邀请还需要本机记录和常规讲解。关闭后也暂停主动查找。',toggle('discovery',p.links?'已开启':'已关闭',p.links,p.links?'off':'on','星图关联发现'))}
    ${setting('按星图调整讲解',v.recording?'仅本次记录期间有效。联网时最多向主讲发送一项相关知识名称和讲法建议，不附加旧原话。':'开启「本机记录」后可用。不附加记录原话、编号或整张星图。',adaptControl)}
    ${setting('重置已看与跳过','让这些主题可以再次出现，保留原来的记录。',btn('reset','重置选择'))}
    ${roster?`<details class="details-panel"><summary>认识九位学科指导者</summary><div class="roster">${roster}</div></details>`:''}
    <details class="details-panel"><summary>家长与服务详情（协作模式、用量与迁移）</summary>
    ${v.mode==='local'?'':setting('指导者协作','本次会话有效。额外的模型请求可能产生费用。',`<select aria-label="指导者协作" id="team">${Object.entries(teams).map(([k,name])=>`<option value="${k}" ${k===p.team?'selected':''}>${name}</option>`).join('')}</select>`,'stack')}
    <div class="box">${flag(mode())}<h2>${usageHeading}</h2>
    <p>${usageLine1}</p>
    <p>${usageLine2}</p>
    <p class="minor">${usageHint}</p></div></details>`
}
function detail(){
  const r=v.detail,d=$('#detail')
  if(!r){d.close();d.replaceChildren();return}
  const canResume=!r.hidden&&!!r.answer&&v.mode!=='local'
  const resumeAction=v.mode==='live'&&!v.consent
    ?'<p class="minor">想接着聊，请先回到探索问答确认本次联网。</p>'
    :action('resumePreview','接着这条继续聊','',r.id)
  const resumeBlock=v.resuming?`<div class="notice">${v.resumeTruncated?'仅恢复此分支最近可用的':'将恢复此分支的'} ${v.resuming.length} 轮。确认后会替换当前对话并清空未发送的草稿，记录模式不变。${v.mode==='live'?'下次提问时，'+esc(serviceName())+' 可能收到这些记录的必要内容。':''}
    <ul>${v.resuming.map(x=>`<li>#${x.id}　${esc(x.question)}</li>`).join('')}</ul></div>
    <div class="actions">${action('resume','确认接着聊','',r.id)}${btn('detail','取消','','',r.id)}</div>`:''
  const deleteBlock=v.deleting?`<div class="notice">将删除这条问答和对应证据。${v.deleting.length?'涉及 '+v.deleting.map(esc).join('、')+'。':''}失去依据的联系会撤回，当前上文和草稿将清空并停止记录。已产生的费用、备份和服务商留存不受影响。</div>
    <div class="actions">${btn('delete','确认删除','','danger',r.id)}${btn('detail','取消','','',r.id)}</div>`:''
  const defaultActions=`<div class="actions">${canResume?resumeAction:''}
    ${r.quoted||r.hidden||r.suggested?'':btn('quotePrompt','这句话是我引用的','','',r.id)}
    ${r.hidden||r.suggested?'':btn('edit','更正我的话') }${btn('preview','删除记录','','danger',r.id)}</div>
    <form id="edit" hidden><label>只更正你自己的话<textarea id="replacement" spellcheck="false" maxlength="4000" required>${esc(r.question)}</textarea></label>
    <p class="minor">更正成功后会移除旧回答和相关判断，清空当前上文和未发送的草稿。原来的引用标记会保留。</p>
    <div class="actions">${primary('确认更正')}</div></form>`
  d.innerHTML=`<div class="row dialog-head">${flag('本机记录 #'+r.id+' · 修订 '+r.revision)}${btn('close','关闭　×')}</div>
  ${notice(v.notice)}<h2>${esc(r.question)}</h2><p class="answer">${esc(r.answer)}</p>
  <p class="minor">${r.hidden?'仍可以删除这条记录。':r.suggested?'题干由系统提供，不算作你的独立表达。':r.quoted?'这段话已标明来自引用。':r.hint?'当时有上文或提示。':'这段话来自学生。'}</p>
  ${deleteBlock||resumeBlock||defaultActions}`
  if(r.diagram&&!v.deleting&&!v.resuming){
    const info=document.createElement('p')
    info.className='minor'
    info.textContent='回顾时根据当前年级和原问答重新绘图，不读取后来积累的学习依据。'
    d.querySelector('.answer').after(info)
  }
  if(!v.deleting && !v.resuming) globalThis.teachingPictures?.attach(d.querySelector('.answer'), r.diagram, v.pictures)
  if(!d.open)d.showModal()
  if(v.deleting||v.resuming){
    const cancel=d.querySelector('[data-op=detail]')
    cancel.scrollIntoView({block:'end'})
    cancel.focus({preventScroll:true})
  }else d.scrollTop=0
}
function fitDraft(){
  const input=$('#question')
  if(!input||!$('#stream'))return
  input.style.height='auto'
  input.style.height=input.scrollHeight+'px'
  followScroll()
}
function render(aim){
  const reading=v.page==='ask'&&v.turns?.length>0
  const expanded=Array.from(document.querySelectorAll('.details-panel'),panel=>panel.open)
  document.body.classList.toggle('reading',reading)
  head()
  const page={ask,map,history:records,settings}[v.page]||ask
  $('#app').innerHTML=v.profile?`<div class="shell">${rail()}<section class="content">
    ${v.page!=='ask'||v.mode==='local'?notice(v.notice):''}${page()}</section></div>`:profiles()
  if($('#question'))$('#question').value=draft
  document.querySelectorAll('.details-panel').forEach((panel,i)=>{panel.open=!!expanded[i]})
  globalThis.teachingPictures?.thread(v)
  fitDraft()
  drawSky()
  positionThread(aim)
  detail()
}
function beginAnswer(op,text){
  const box=$('#stream')
  const status=`<div class="row" id="progress" role="status">${flag('正在准备完整讲解…')}${btn('cancel','停止本次回答','','sub')}</div>`
  $('#readStatus').textContent=''
  unread=false
  waiting={follow:true,top:box?.scrollTop||0,depth:v.depth,
    title:op==='open'?v.offer?.title:op==='detour'?v.detour:text}
  if(figureQuote&&op==='ask')submittedQuote={draft,selection:figureQuote}
  const remove=$('[data-picture=remove]')
  if(remove)remove.disabled=true
  globalThis.teachingPictures?.refresh()
  draft='';forking=false;why=false
  if(box){
    // Leave the current turns mounted and readable while the model is busy.
    $('#question').readOnly=true
    $('.compose-foot').outerHTML=status
    box.setAttribute('aria-busy','true')
  }else{
    $('.content').innerHTML=`<h1>正在思考你的问题</h1>${status}`
    window.scrollTo(0,0)
  }
}
function displayAnswer(delivery){
  if(waiting)waiting.delivered=true
  const tail=$('#tail')
  if(tail&&waiting){
    tail.innerHTML=turn({...delivery,number:v.turns.at(-1).number+1,question:waiting.title})
    if(waiting.follow)readAt(tail)
    else followScroll()
  }else{
    const panel=$('#progress')||$('#app')
    panel.innerHTML=`<article>${flag(delivery.guides.join(' · ')||'问星图指导者')}<p class="answer">${esc(delivery.answer)}</p></article>`
  }
}
function finishView(view){
  const before=v
  const answering=waiting
  const active=document.activeElement
  const focus=answering?.inspecting&&active?.matches('summary,[data-picture]')&&active.closest('#stream .turn')
  const number=focus?.dataset?.number
  const key=active?.dataset?.picture
  const inset=number?active.getBoundingClientRect().top-$('#stream').getBoundingClientRect().top:0
  if(answering&&answering.depth===view.depth&&!answering.follow)remember()
  if(!view.profile||before?.readingRevision!==view.readingRevision)resetReading(view.keepDraft)
  if(submittedQuote){
    if(view.referenceRejected){
      draft=submittedQuote.draft
      figureQuote=submittedQuote.selection
    }else figureQuote=null
    submittedQuote=null
  }
  if(before?.depth!==view.depth||view.pictures==='off')figureQuote=null
  waiting=null
  v=view
  let aim='restore'
  if(v.profile){
    positions.length=v.depth+1
    // A typed return can pop several levels, with or without a new question.
    // A pure return should behave just like the Back button.
    if(answering){
      if(answering.depth!==v.depth)aim=answering.delivered?'latest':'restore'
      else if(answering.follow)aim=v.turns.at(-1)?.number!==before.turns.at(-1)?.number?'latest':'notice'
    }
  }
  render(aim)
  if(aim==='restore'&&answering?.inspecting&&before?.readingRevision===v.readingRevision&&before.depth===v.depth){
    const row=number?$('#stream .turn[data-number="'+number+'"]'):null
    const control=row?.querySelector(key?'[data-picture="'+key+'"]':'.lesson-picture summary')
    if(control){
      readAt(control,inset)
      control.focus({preventScroll:true})
    }
    unread=!!answering.delivered
    followScroll()
  }
  if(answering?.delivered&&v.turns?.length){
    $('#readStatus').textContent='第 '+v.turns.at(-1).number+' 轮讲解已显示。'
  }
  if(before?.page!==v.page||!v.profile||!before?.profile||answering&&!$('#stream'))window.scrollTo(0,0)
  if(answering&&v.notice&&!$('#stream'))$('.content .notice')?.scrollIntoView({block:'nearest'})
}

async function post(path,body){
  const res=await fetch(path,{method:'POST',credentials:'omit',cache:'no-store',headers:{'Content-Type':'application/json',...(token?{Authorization:'Bearer '+token}:{})},body:JSON.stringify(body),signal:AbortSignal.timeout(8000)})
  if(!res.ok)throw new Error(String(res.status))
  return res.json()
}
const wait=ms=>new Promise(r=>setTimeout(r,ms))
const transportFailure=e=>e instanceof TypeError||e.name==='TimeoutError'
// A closed idle loopback connection can lose the response. Retry only a
// read; an uncertain action must never be posted a second time.
async function queryState(){
  try{return await post('/state',{})}
  catch(e){
    if(!transportFailure(e))throw e
    await wait(100)
    return post('/state',{})
  }
}
async function submitOnce(command){
  try{return await post('/run',command)}
  catch(e){
    if(!transportFailure(e))throw e
    const state=await queryState()
    if(state.seq!==command.seq)throw e
    return state
  }
}
async function receive(state){
  while(state.busy){
    seq=state.seq;pending=seq
    if(state.delivery && stopping!==seq){
      displayAnswer(state.delivery)
      await new Promise(r=>requestAnimationFrame(()=>requestAnimationFrame(r)))
      if(stopping!==seq && document.visibilityState==='visible'){
        try{await post('/ack',seq)}catch(e){if(e.message!=='409')throw e}
      }
    }
    await wait(95)
    state=await queryState()
  }
  seq=state.seq;locked=false;pollError=false;pending=0;stopping=0
  finishView(state.view)
}
function failure(error){
  locked=false
  if(error.message==='403'||!token){
    problem=error.message==='403'?'请检查终端中最新的配对码。':'本机连接中断，请检查问星图是否仍在运行。'
    connect();return
  }
  for(const d of document.querySelectorAll('dialog')){d.close();d.replaceChildren()}
  pollError=true;waiting=null
  document.body.classList.remove('reading')
  $('#app').innerHTML=`<section class="shell"><div></div><div class="content"><h2>还没有确认操作结果</h2><p>请检查本机连接。只查询上次的状态，不会重复提问。</p><div class="actions">${action('sync','重新连接')}</div></div></section>`
}
async function run(op,text='',id=0,grade=0){
  if(locked || (pollError&&op!=='sync'))return
  const active=document.activeElement||document.body
  const label=active.matches('.toggle')?active.getAttribute('aria-label'):null
  const group=active.closest('aside')?'aside':'.content'
  if(op==='detail'&&!$('#detail').open)detailTrigger=active.id==='lookupId'||active.closest('#lookup')?'lookup':id
  locked=true
  remember()
  if(['ask','open','branch','detour'].includes(op))beginAnswer(op,text)
  if(op==='back'){draft='';figureQuote=null;forking=false;why=false}
  if(op==='discovery')why=false
  try{
    if(op==='sync'){await receive(await queryState());return}
    const target=seq+1;pending=target
    const command={op,text,id,grade,seq:target}
    if(op==='ask'&&figureQuote){
      const {source,state}=figureQuote
      command.reference={source,state}
    }
    const data=await submitOnce(command)
    if(stopping===target)await stop(target)
    await receive(data)
    if(op==='create'&&!v.profile){
      // Retain rejected fields only on this page, never in a server snapshot.
      $('#name').value=text
      $('#grade').value=String(grade)
      $('#name').focus()
    }else if(op==='close'){
      const trigger=detailTrigger==='lookup'?$('#lookupId'):$('[data-op=detail][data-id="'+detailTrigger+'"]')
      trigger?.focus({preventScroll:true})
      detailTrigger=null
    }else if(label){
      const toggles=document.querySelectorAll(group+' .toggle')
      Array.from(toggles).find(el=>el.getAttribute('aria-label')===label)?.focus({preventScroll:true})
    }else if(op==='pictures'){
      $('#pictures')?.focus({preventScroll:true})
    }else if(op==='team'){
      const team=$('#team')
      team?.focus({preventScroll:true})
      team?.closest('details').scrollIntoView({block:'nearest'})
    }
    if(op==='private'&&draft)$('#ask')?.scrollIntoView({block:'nearest'})
    else if(['clear','private','record','profiles','choose'].includes(op)||op==='create'&&v.profile)window.scrollTo(0,0)
  }catch(e){failure(e)}
}
function promptAction(title,message,label,op,text='',id=0){
  const dialog=$('#choice')
  dialog.innerHTML=`<h2 id="choiceTitle">${esc(title)}</h2><p>${esc(message)}</p><div class="actions">${action(op,label,text,id)}${btn('dismiss','取消')}</div>`
  dialog.showModal()
  dialog.querySelector('[data-op=dismiss]').focus()
}
async function stop(id){
  try{await post('/cancel',id)}catch(e){if(e.message!=='409')throw e}
}
async function activate(el){
  const {op,text=''}=el.dataset,id=Number(el.dataset.id||0)
  if(op==='cancel'){
    el.disabled=true;el.textContent='正在停止…'
    stopping=pending
    if(seq===pending)try{await stop(stopping)}catch{el.textContent='等待连接恢复'}
    return
  }
  if(op==='latest'){
    const box=$('#stream')
    unread=false
    if(waiting){waiting.inspecting=false;waiting.follow=true}
    const {row}=nextStop(box)
    if(row)readAt(row)
    else box.scrollTop=box.scrollHeight
    box.focus({preventScroll:true});followScroll();return
  }
  if(locked)return
  if($('#choice').open)$('#choice').close()
  switch(op){
    case 'dismiss':return
    case 'directory':return directory()
    case 'jump':{
      const row=$('[data-number="'+id+'"]')
      readAt(row)
      row.querySelector('h2').focus({preventScroll:true})
      return
    }
    case 'newChat':return promptAction('开始新对话？','当前对话和草稿会从这里清空。临时问答无法找回，已保存的学习记录不受影响。','开始新对话','clear')
    case 'leaveBranch':
      if(draft.trim()||figureQuote)return promptAction('离开支线？','支线中未发送的草稿和引用将被清空。','返回上一级','back')
      return run('back')
    case 'switch':
      if(v.turns.length||v.depth||draft.trim())return promptAction('切换档案？','将结束当前会话并清空草稿。临时问答无法找回，已保存的学习记录不受影响。','切换档案','profiles')
      return run('profiles')
    case 'allowAdapt':return promptAction('按星图调整讲解？','只在本次开启记录期间使用。联网时，本机可向主讲发送与当前问题有关的一项知识名称和讲法建议，不附加记录原话、编号或整张星图。可随时关闭。','同意开启','adapt','on')
    case 'enable':return promptAction('开启本机记录？','开启后会清空当前上文和草稿。之后的完整问答和学习依据以明文保存在本机，共用系统账户的人可能看到。随时可以停止。','从新会话开始记录','record')
    case 'reset':return promptAction('重置主题选择？','之前看过和跳过的主题可能再次出现。','确认重置','discovery','reset')
    case 'quotePrompt':return promptAction('这句话来自引用？','原话会保留。独立解释判断和依赖它的邀请将撤回，当前上文和草稿会清空。','确认是引用','quote','',id)
    case 'why':{
      why=!why;$('#reasons').hidden=!why
      el.textContent=why?'收起依据':'为什么想到这个？'
      el.setAttribute('aria-expanded',why)
      const card=el.closest('.offer'),box=$('#stream')
      if(why&&card){
        if(box){
          const overflow=card.getBoundingClientRect().bottom-box.getBoundingClientRect().bottom+16
          if(overflow>0)box.scrollTop+=overflow
        }else card.scrollIntoView({block:'nearest'})
      }
      followScroll();return
    }
    case 'applyGrade':return run('grade','',0,id)
    case 'edit':
      $('#edit').hidden=false;$('#edit').scrollIntoView({block:'nearest'})
      $('#replacement').focus({preventScroll:true});return
    case 'example':
      if(figureQuote)return promptAction('换成示例问题？','将移除图解引用并替换当前草稿。','使用示例','replace','',id)
      if(draft.trim()&&!v.examples.includes(draft))return promptAction('换成示例问题？','这会替换输入框中还没发出的文字。','使用示例','replace','',id)
      // fall through
    case 'replace':
      if(figureQuote)setFigureQuote(null)
      draft=v.examples[id];$('#question').value=draft;fitDraft();$('#question').focus();return
    case 'node':{
      node=text
      await run('graph',text)
      const title=$('#knowledge h2')
      if(!title)return
      const rect=title.getBoundingClientRect()
      if(rect.top<0||rect.bottom>innerHeight)title.scrollIntoView({block:'center'})
      title.focus({preventScroll:true})
      return
    }
    case 'fork':
      if(figureQuote)return promptAction('另开支线？','图解引用只在当前对话可用，草稿文字会保留。','移除引用并开支线','detachFork')
      // fall through
    case 'detachFork':{
      if(figureQuote)setFigureQuote(null)
      const input=$('#question'),start=input.selectionStart,end=input.selectionEnd
      forking=!forking
      $('#ask').outerHTML=composer(true)
      $('#question').value=draft
      globalThis.teachingPictures?.refresh()
      fitDraft()
      $('#question').focus({preventScroll:true})
      $('#question').setSelectionRange(start,end)
      return
    }
    case 'open':
    case 'detour':
      if(draft.trim()||figureQuote)return promptAction('先了解这个问题？','继续会清空未发送的草稿和引用。'+(v.mode==='live'?'讲解会发起模型请求，可能产生费用。':''),'继续讲解','acceptOffer',op)
      return run(op)
    case 'acceptOffer':figureQuote=null;$('#reference')?.remove();return run(text==='open'?'open':'detour')
    default:return run(op,text,id)
  }
}
// An expansion, a local step or keyboard focus signals that the student
// is still reading an earlier answer even if the stream did not scroll.
function inspecting(e){
  if(waiting&&e.target.closest('#stream .lesson-picture,#stream .review-picture,#stream [data-picture]')){
    waiting.inspecting=true
    waiting.follow=false
  }
}
document.addEventListener('focusin',inspecting)
document.addEventListener('click',inspecting,true)
document.addEventListener('click',e=>{
  if(e.target.closest('[data-picture=remove]'))return setFigureQuote(null)
  const el=e.target.closest('[data-op]')
  if(el)activate(el)
})
document.addEventListener('input',e=>{if(e.target.id==='question'){draft=e.target.value;fitDraft()}})
document.addEventListener('change',e=>{
  if(e.target.id==='pictures')run('pictures',e.target.value)
  if(e.target.id==='team')run('team',e.target.value)
  if(e.target.id==='gradeSetting'){
    const next=Number(e.target.value)
    if(next===v.profile.grade)return
    e.target.value=String(v.profile.grade)
    promptAction('调整为 '+next+' 年级？','会开启新的临时会话并清空当前上文和草稿，已保存的学习记录不受影响。'+(v.mode==='live'?'下次提问前需要重新确认联网。':''),'确认调整','applyGrade','',next)
  }
})
document.addEventListener('keydown',e=>{
  if(e.target.matches('g[data-op]')&&['Enter',' '].includes(e.key)){e.preventDefault();activate(e.target)}
  if(e.target.id==='question'&&e.key==='Enter'&&!e.shiftKey&&!e.isComposing&&e.keyCode!==229){e.preventDefault();$('#ask').requestSubmit()}
})
window.addEventListener('resize',()=>{drawSky();fitDraft();followScroll()})
$('#choice').addEventListener('close',()=>{if(!$('#choice').open)$('#choice').replaceChildren()})
$('#detail').addEventListener('cancel',e=>{e.preventDefault();run('close')})
document.addEventListener('submit',async e=>{
  e.preventDefault();if(locked)return
  switch(e.target.id){
    case 'pair':
      try{
        locked=true
        const pin=$('#pin').value.trim();$('#pin').value=''
        token=(await post('/pair',pin)).token
        await receive(await queryState())
      }catch(error){failure(error)}
      break
    case 'create':await run('create',$('#name').value.trim(),0,Number($('#grade').value));break
    case 'ask':{
      const typing=document.activeElement===$('#question')
      if(!draft.trim()){$('#question').focus();break}
      await run(forking?'branch':'ask',draft.trim())
      if(typing&&document.activeElement===document.body&&matchMedia('(pointer:fine)').matches)$('#question')?.focus({preventScroll:true})
      break
    }
    case 'edit':await run('correct',$('#replacement').value.trim(),v.detail.id);break
    case 'lookup':await run('detail','',Number($('#lookupId').value));break
  }
})
window.addEventListener('pagehide',()=>{problem='';connect()})
connect()
