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
  $('#identity').innerHTML=v?.profile?`<span>${esc(v.profile.name)} · ${v.profile.grade} 年级</span><span class="avatar">${esc(Array.from(v.profile.name).at(-1))}</span>`:token?mode():'本机连接'
}
function mode(){return v.mode==='live'?'DeepSeek · '+esc(v.model):v.mode==='local'?'本机管理':'离线演示'}
function connect(){
  stopping=0;pollError=false
  v=null;token='';seq=0;locked=false;draft='';node='';pending=0;why=false
  for(const d of document.querySelectorAll('dialog')){d.close();d.replaceChildren()}
  head()
  $('#app').innerHTML=`<div class="pair">${art()}<section>${flag('连接本机问星图')}<h1>从一个问题开始</h1>
  <p>输入启动问星图时，终端里显示的一次性配对码。配对码仅供这台电脑使用。</p>
  <form id="pair" autocomplete="off"><label>本机配对码<input id="pin" placeholder="16 位配对码" type="password" maxlength="32" autocomplete="off" required></label>
  <div id="issue">${notice(problem)}</div><div class="actions">${primary('连接　→')}<small>这里无需输入 API 密钥</small></div></form></section></div>`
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
const toggle=(op,name,on,text='')=>btn(op,name,text,'toggle',0,`aria-pressed="${on}"`)
function rail(){
  const offline=v.mode==='offline'
  const titles=['蓝光散射','阳光的颜色','傍晚的光路','月光与影子']
  return `<aside><section>${flag(mode())}
  ${v.mode!=='local'?toggle(v.recording?'private':'enable','本机记录',v.recording)+toggle('setting','允许可选拓展',v.prefs.extend,v.prefs.extend?'focus':'extend'):''}
  ${btn('profiles','切换档案　↗')}</section>
  ${offline&&v.page==='ask'?`<section class="examples">${flag('体验场景')}${v.examples.map((q,i)=>`<button data-op="example" data-id="${i}"><small>0${i+1}</small>${titles[i]}</button>`).join('')}</section>`:''}
  <section class="cash"><p class="minor">${offline?'演示用量 · 不收费':v.mode==='live'?'本档案 · 费用估算':'不会发起模型请求'}</p>
  ${v.mode!=='local'?`<p>${v.cost.calls} 次${offline?'':' · '+v.cost.paid}</p><small>共享额度剩余 ${v.cost.remaining} 次</small>`:''}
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
function turn(t){
  const who=t.guides.join(' · ')||'问星图指导者'
  const figure=v.mode==='offline'&&t.question===v.examples[2]?$('#sun').innerHTML:''
  return `<h1>${esc(t.question)}</h1><div class="row">${flag(who)}${t.source?btn('detail','记录 #'+t.source,'','minor',t.source):''}</div><p class="answer">${esc(t.answer)}</p>${figure}`
}
function ask(){
  const local=v.mode==='local',offline=v.mode==='offline'
  const start=`<div class="intro">${art()}${flag(local?'本机档案':v.depth?'探索支线':'好奇心的起点')}<h1>${local?'回看自己的探索':'今天想弄懂什么？'}</h1>
    <p>${local?'可以查看星图、管理记录。当前没有接入模型。':offline?'试试预设问题。所有回答均为离线样例。':'说说你刚想到的事，或者你已经想明白的那一部分。'}</p></div>`
  if(local)return start+`<div class="actions">${action('page','我的星图','map')}${btn('page','查看记录','history')}</div>`
  if(!offline&&!v.consent)return start+`<div class="box"><h2>开始前，确认问题发往哪里</h2>
  <p>回答由 DeepSeek（${esc(v.model)}）生成。提问时会发送问题、必要的当前上文、年级、语言和教学偏好。服务商可能处理、留存内容并收费。请勿填写个人信息。</p>
  <p>临时模式仍会联网。默认不使用星图调整讲解，另行同意后主讲可收到一项相关知识名称与讲法建议。</p><div class="actions">${action('consent','同意本次会话联网')}${btn('page','只看星图','map')}</div></div>`
  const rows=v.turns,top=rows.at(-1)
  const old=rows.length>1?`<details class="previous"><summary>本段对话的前 ${rows.length-1} 轮</summary>${rows.slice(0,-1).map(turn).join('')}</details>`:''
  return `<div class="row">${flag(v.depth?'支线　/　第 '+v.depth+' 层':'主线　/　自由提问')}
    ${v.depth?btn('back',v.depth===1?'← 回到原题':'← 回到上一级'):top?btn('clear','新问题　＋'):''}</div>
    ${old}${top?turn(top):`<div class="actions"></div>`+start}
    ${offer()}${notice(v.notice)}
    <form class="compose" id="ask"><textarea id="question" spellcheck="false" autocomplete="off" rows="2" maxlength="4000" aria-label="输入问题" placeholder="${top?'接着问，或换个问题…':offline?'选择预设问题，或试试安全边界示例…':'为什么……'}">${esc(draft)}</textarea>
    <div class="row"><small>${v.recording?'本机明文记录中':'临时问答 · 不保存记录'}</small><div class="row">${top?btn('fork','另开支线'):''}${primary('提问　↑')}</div></div></form>
    <div class="row"><small>${offline?'体验星图时，先开启本机记录和拓展，再依次发送前三个示例。':'重要知识请结合可靠资料核对。'}</small>
    ${btn('page','查看我的星图　→','map')}</div>`
}
function map(){
  const all=v.graph,byKey=new Map(all.map(x=>[x.key,x]))
  const links=all.filter(x=>x.relation),points=all.filter(x=>!x.relation)
  const selected=byKey.get(node)||links[0]||points[0]
  const find=v.prefs.links&&!v.offer?action('discovery','发现一条新联系'):''
  if(!selected)return `${flag('个人星图')}<h1>第一颗星，从提问开始</h1><p>当你愿意开启本机记录，老师会把能辨认的知识点和联系整理在这里。还没出现的知识，不代表你不会。</p><div class="actions">${action('page',v.mode==='local'?'查看记录':'去提问',v.mode==='local'?'history':'ask')}</div>`
  node=selected.key
  const near=selected.relation?selected.members.map(m=>byKey.get(m.key)||{key:'',name:m.name,role:m.role}):links.filter(l=>l.members.some(m=>m.key===node))
  const items=near.slice(0,6)
  const stars=Array.from({length:95},(_,i)=>`<circle cx="${(i*91)%720}" cy="${Math.round(154+142*Math.sin(i*17))}" r="${.42+.32*(i%5)}" opacity=".52" fill="#b7d5ce"/>`).join('')
  function mark(obj,x,y,current){
    const name=obj.name||obj.key
    const short=name.length>9?name.slice(0,8)+'…':name
    return `<g transform="translate(${x} ${y})" ${!current&&obj.key?`role="button" tabindex="0" data-op="node" data-text="${esc(obj.key)}" aria-label="${esc(name)}"`:''}><title>${esc(name)}</title>
      <circle r="${current?29:22}" fill="${current?'#ecb75d':'#21575e'}" stroke="${current?'#ffe2a9':'#a2ded4'}" stroke-width="2"/>
      <path d="M0 -15Q1 -2 14 0Q1 2 0 15Q-1 2 -14 0Q-1 -2 0 -15" fill="${current?'#153b40':'#ffedc2'}"/>
      <text text-anchor="middle" y="${current?59:48}" font-size="18" fill="#fffaf0">${esc(short)}</text></g>`
  }
  const positions=items.length<=2?[[128,135],[588,135]]:[[142,62],[575,62],[142,214],[575,214],[358,32],[358,250]]
  const scene=items.map((m,i)=>{
    const [x,y]=positions[i]
    return `<path d="M358 135 L${x} ${y}" stroke="#a6ded7" opacity=".75" stroke-width="1.7" stroke-dasharray="${m.key?'none':'6 6'}"/>`
  }).join('')+items.map((m,i)=>mark(m,...positions[i],false)).join('')+mark(selected,358,135,true)
  const chips=items=>items.map(x=>btn('node',x.name,x.key,'chip',0,`aria-pressed="${x.key===node}"`)).join('')
  return `<div class="row">${flag(v.profile.name+'的星图')}${find}</div>
    <h1>哪些线索连起来了？</h1>
    ${offer()}
    <div class="sky"><svg role="group" aria-label="选中知识及相邻联系" viewBox="0 0 720 315">${stars+scene}</svg></div>
    <small>金色星点为当前选择。只展示相邻的部分，虚线表示还没有独立记录的成员。</small>
    <div class="box"><div class="row">${flag(selected.relation?'知识联系':'知识点')}<small>${esc(selected.summary)}</small></div>
    <h2>${esc(selected.name)}</h2><p>${esc(selected.condition)}</p>
    ${selected.relation?`<p class="minor">${selected.members.map(m=>esc(m.role)+' · '+esc(m.name)).join('　')}</p>`:''}
    <div class="actions"></div>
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
  const setting=(title,desc,control)=>`<div class="setting"><div><h3>${title}</h3><small>${desc}</small></div>${control}</div>`
  const teams={solo:'单独讲解 · 1 次',joint:'联合讲解 · 1 次',consult:'按需补充 · 最多 2 次',review:'独立评议 · 最多 4 次'}
  return `${flag('此档案的选择')}<h1>按你喜欢的节奏</h1>
    ${v.recording ? setting('按星图调整讲解','仅本次记录期间有效。联网时，最多向主讲发送一项相关知识名称和讲法建议，不附加旧原话或编号。',toggle(v.adapt?'adapt':'allowAdapt',v.adapt?'已开启':'已关闭',v.adapt,'off')) : ''}
    ${setting('简短讲解','简答时不会自动邀请拓展。',toggle('setting',p.brief?'已开启':'已关闭',p.brief,p.brief?'normal':'brief'))}
    ${setting('允许可选拓展','只在适当时机提供一条邀请。',toggle('setting',p.extend?'已允许':'专注原题',p.extend,p.extend?'focus':'extend'))}
    ${setting('星图关联发现','自动邀请还需要本机记录和常规讲解。关闭后也暂停主动查找。',toggle('discovery',p.links?'已开启':'已关闭',p.links,p.links?'off':'on'))}
    ${setting('重置已看与跳过','让这些主题可以再次出现，保留原来的记录。',btn('reset','重置选择'))}
    ${v.mode==='local'?'':setting('指导者协作','本次会话有效。额外的模型请求可能产生费用。',`<select aria-label="指导者协作" id="team">${Object.entries(teams).map(([k,name])=>`<option value="${k}" ${k===p.team?'selected':''}>${name}</option>`).join('')}</select>`)}
    <div class="box">${flag(mode())}<h2>${v.mode==='offline'?'模拟用量 · 不收费':'用量与费用估算'}</h2>
    <p>本档案已确认 ${c.calls} 次 · ${c.paid}，待核对 ${c.pending} 次，预留 ${c.reserved} 次。</p>
    <p>共享额度剩余 ${c.remaining} 次 · ${c.left}</p><p class="minor">实际费用以服务商账单为准。API 密钥只由启动程序读取。</p></div>`
}
function detail(){
  const r=v.detail,d=$('#detail')
  if(!r){d.close();d.replaceChildren();return}
  d.innerHTML=`<div class="row">${flag('本机记录 #'+r.id+' · 修订 '+r.revision)}${btn('close','关闭　×')}</div>
  ${notice(v.notice)}<h2>${esc(r.question)}</h2><p class="answer">${esc(r.answer)}</p>
  <p class="minor">${r.hidden?'仍可以删除这条记录。':r.suggested?'题干由系统提供，不算作你的独立表达。':r.quoted?'这段话已标明来自引用。':r.hint?'当时有上文或提示。':'这段话来自学生。'}</p>
  ${v.deleting?`<div class="notice">将删除这条问答和对应证据。${v.deleting.length?'涉及 '+v.deleting.map(esc).join('、')+'。':''}失去依据的联系会撤回，当前上文将清空并停止记录。已产生的费用、备份和服务商留存不受影响。</div>
    <div class="actions">${btn('delete','确认删除','','danger',r.id)}${btn('detail','取消','','',r.id)}</div>`:
    `<div class="actions">${r.quoted||r.hidden||r.suggested?'':btn('quotePrompt','这句话是我引用的','','',r.id)}
    ${r.hidden||r.suggested?'':btn('edit','更正我的话') }${btn('preview','删除记录','','danger',r.id)}</div>
    <form id="edit" hidden><label>只更正你自己的话<textarea id="replacement" spellcheck="false" maxlength="4000" required>${esc(r.question)}</textarea></label>
    <p class="minor">更正会移除旧回答和相关判断，清空当前上文。原来的引用标记会保留。</p>
    <div class="actions">${primary('确认更正')}</div></form>`}`
  if(!d.open)d.showModal()
}
function render(){
  head()
  const page={ask,map,history:records,settings}[v.page]||ask
  $('#app').innerHTML=v.profile?`<div class="shell">${rail()}<section class="content">
    ${v.page!=='ask'||v.mode==='local'?notice(v.notice):''}${page()}</section></div>`:profiles()
  detail()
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
      const panel=$('#progress')||$('#app')
      panel.innerHTML=`<article>${flag(state.delivery.guides.join(' · ')||'问星图指导者')}<p class="answer">${esc(state.delivery.answer)}</p></article>`
      await new Promise(r=>requestAnimationFrame(()=>requestAnimationFrame(r)))
      if(stopping!==seq && document.visibilityState==='visible'){
        try{await post('/ack',seq)}catch(e){if(e.message!=='409')throw e}
      }
    }
    await wait(95)
    state=await queryState()
  }
  seq=state.seq;v=state.view;locked=false;pollError=false;pending=0;stopping=0
  render()
}
function failure(error){
  locked=false
  if(error.message==='403'||!token){
    problem=error.message==='403'?'请检查终端中最新的配对码。':'本机连接中断，请检查问星图是否仍在运行。'
    connect();return
  }
  for(const d of document.querySelectorAll('dialog')){d.close();d.replaceChildren()}
  pollError=true
  $('#app').innerHTML=`<section class="shell"><div></div><div class="content"><h2>还没有确认操作结果</h2><p>请检查本机连接。只查询上次的状态，不会重复提问。</p><div class="actions">${action('sync','重新连接')}</div></div></section>`
}
async function run(op,text='',id=0,grade=0){
  if(locked || (pollError&&op!=='sync'))return
  locked=true
  const oldPage=v?.page
  const question=['ask','open','branch','detour'].includes(op)
  if(question){
    draft='';why=false
    $('.content').innerHTML=`<h1>${esc(op==='open'?v.offer?.title:'正在思考你的问题')}</h1><div id="progress" role="status">${flag('正在准备完整讲解…')}<div class="actions">${btn('cancel','停止本次回答','','sub')}</div></div>`
  }
  if(['profiles','create','choose','private','record','back','clear','delete','quote','correct'].includes(op)){draft='';why=false;node=''}
  if(op==='discovery')why=false
  try{
    if(op==='sync'){await receive(await queryState());return}
    const target=seq+1;pending=target
    const data=await submitOnce({op,text,id,grade,seq:target})
    if(stopping===target)await stop(target)
    await receive(data)
    if(question||oldPage!==v.page||['back','clear','choose','create','profiles'].includes(op))window.scrollTo(0,0)
  }catch(e){failure(e)}
}
function promptAction(title,message,label,op,text='',id=0){
  const dialog=$('#choice')
  dialog.innerHTML=`<h2 id="choiceTitle">${esc(title)}</h2><p>${esc(message)}</p><div class="actions">${action(op,label,text,id)}${btn('dismiss','取消')}</div>`
  dialog.showModal()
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
  if(locked)return
  if($('#choice').open)$('#choice').close()
  switch(op){
    case 'dismiss':return
    case 'allowAdapt':return promptAction('按星图调整讲解？','只在本次开启记录期间使用。联网时，本机可向主讲发送与当前问题有关的一项知识名称和讲法建议，不附加记录原话、编号或整张星图。可随时关闭。','同意开启','adapt','on')
    case 'enable':return promptAction('开启本机记录？','开启后会清空当前上文。之后的完整问答和学习依据以明文保存在本机，共用系统账户的人可能看到。随时可以停止。','从新会话开始记录','record')
    case 'reset':return promptAction('重置主题选择？','之前看过和跳过的主题可能再次出现。','确认重置','discovery','reset')
    case 'quotePrompt':return promptAction('这句话来自引用？','原话会保留。独立解释判断和依赖它的邀请将撤回，当前上文会清空。','确认是引用','quote','',id)
    case 'why':why=!why;$('#reasons').hidden=!why;el.textContent=why?'收起依据':'为什么想到这个？';el.setAttribute('aria-expanded',why);return
    case 'edit':$('#edit').hidden=false;$('#replacement').focus();return
    case 'example':draft=v.examples[id];$('#question').value=draft;$('#question').focus();return
    case 'node':node=text;return run('graph',text)
    case 'fork':if(draft.trim())return run('branch',draft.trim());$('#question').placeholder='写下想在支线里问的问题';$('#question').focus();return
    case 'detour':return run('detour')
    default:return run(op,text,id)
  }
}
document.addEventListener('click',e=>{const el=e.target.closest('[data-op]');if(el)activate(el)})
document.addEventListener('input',e=>{if(e.target.id==='question')draft=e.target.value})
document.addEventListener('change',e=>{if(e.target.id==='team')run('team',e.target.value)})
document.addEventListener('keydown',e=>{
  if(e.target.matches('g[data-op]')&&['Enter',' '].includes(e.key)){e.preventDefault();activate(e.target)}
  if(e.target.id==='question'&&e.key==='Enter'&&!e.shiftKey&&!e.isComposing){e.preventDefault();$('#ask').requestSubmit()}
})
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
    case 'ask':if(draft.trim())await run('ask',draft.trim());else $('#question').focus();break
    case 'edit':await run('correct',$('#replacement').value.trim(),v.detail.id);break
    case 'lookup':await run('detail','',Number($('#lookupId').value));break
  }
})
window.addEventListener('pagehide',()=>{problem='';connect()})
connect()
