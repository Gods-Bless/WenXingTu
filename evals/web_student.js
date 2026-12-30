'use strict'
// Optional student journeys. See web-student.md. All actions go through the Web UI.
// Live mode is opt-in. Never put --show-answers or a provider key in CI.
const assert = require('node:assert/strict')
const fs = require('node:fs')
const os = require('node:os')
const path = require('node:path')
const { parseArgs } = require('node:util')
const { spawn } = require('node:child_process')
const { once } = require('node:events')
const { createInterface } = require('node:readline')
const { chromium } = require('playwright-core')
const { values: opts } = parseArgs({ options: {
  cli: { type: 'string', default: 'target/release/wenxingtu' + (process.platform === 'win32' ? '.exe' : '') },
  'allow-deepseek': { type: 'boolean' },
  'key-file': { type: 'string' },
  'show-answers': { type: 'boolean' },
  suite: { type: 'string', default: 'main' },
  screenshots: { type: 'string' },
} })
const live = !!opts['allow-deepseek']
assert.equal(live, !!opts['key-file'], 'Live tests require --allow-deepseek AND --key-file PATH.')
assert.ok(!live || (!process.env.CI && !opts.screenshots), 'No live tests in CI or live screenshots.')
const log = fields => console.log(JSON.stringify(fields))
const profiles = require('./scenarios/depth-profiles.json')
// Rotate grade order. Each prompt is typed verbatim in a fresh student.
// Expectations and scoring criteria are never sent to the model.
const acrossGrades = tasks => tasks.flatMap((t,i) => [0,1,2].map(j => {
  const grade = [5,8,11][(i+j)%3]
  return {id:t.id+'-'+grade,grade,question:t.question,subject:t.subject}
}))
const illustrated = require('./scenarios/visuals.json')
const pictures = tasks => acrossGrades(tasks).map(t=>({...t,
  topic:t.id.slice(0,t.id.lastIndexOf('-')),level:({5:'simple',8:'core',11:'deep'})[t.grade]}))
const suites = {
  'explore-ui': [],
  'explore-live': [],
  'visual-one': pictures(illustrated.slice(0,6)),
  'visual-two': pictures(illustrated.slice(6)),
  'visual-transfer': require('./scenarios/visual-transfer.json'),
  'visual-controls': require('./scenarios/visual-controls.json'),
  grades: acrossGrades(require('./scenarios/depth-grades.json')),
  variants: acrossGrades(require('./scenarios/depth-controls.json')),
  unseen: acrossGrades(require('./scenarios/depth-transfer.json')),
  levels: require('./scenarios/depth-levels.json').flatMap(t =>
    ['beginner','advanced'].map(k=>({id:t.id+'-'+k,grade:8,question:t[k]+t.question,subject:t.subject}))),
  profiles: [0,1].flatMap(i=>[
    ...profiles.map((t,j)=>({id:'P'+i+'-'+t.id+'-seed',grade:8,
      question:i===j?t.reasoned:t.foundation,mode:j?'fresh':'record'})),
    ...['on','off'].flatMap(adapt=>profiles.map((t,j)=>({
      id:'P'+i+'-'+t.id+'-'+adapt,grade:8,question:t.question,subject:t.subject,mode:'fresh',
      topic:j?'binary-search':'triangle',
      level:adapt==='off'?'core':i===j?'deep':'simple',
      adapt,checkMap:!j && adapt==='on'
    })))
  ]),
  ...require('./scenarios/web-student.json'),
  transfer: require('./scenarios/web-transfer.json'),
  blind: require('./scenarios/web-blind.json'), local: require('./scenarios/web-local.json') }
// Repeat the previously fragile cases with fresh answers and profiles.
suites['visual-focus']=['visual-one','visual-two','visual-transfer'].flatMap(name=>
  suites[name].filter(t=>['perimeter-5','perimeter-8','perimeter-11','moon-phase-11','binary-search-5',
    'silk-road-5','contrast-6','contrast-9','contrast-10','contrast-18','contrast-23','contrast-24'].includes(t.id)))
const cases = suites[opts.suite]
assert.ok(Array.isArray(cases) && (live ? !['local','explore-ui'].includes(opts.suite) : ['main','local','explore-ui'].includes(opts.suite)),
  'Use main, controls, subjects, recheck, blind, transfer, grades, unseen, variants, profiles, levels, visual-one, visual-two, visual-transfer, visual-focus, visual-controls or explore-live with both flags. Local and explore-ui are offline only.')
const findings = []
function check(id, expected, ok, detail) {
  if (!ok) findings.push(id)
  log({id, expected, result: ok ? 'PASS' : 'CHECK', detail})
}
const desktop = {width:1280, height:800}
const phone = {width:390, height:844}

async function launchHost(home) {
  const args = ['web','--data-dir',home]
  if (live) args.push('--allow-deepseek','--key-file',path.resolve(opts['key-file']),
    '--budget-fen','20','--max-requests','30')
  const host = spawn(path.resolve(opts.cli), args, {
    env:{SystemRoot:process.env.SystemRoot, HOME:home, USERPROFILE:home, TMP:home, TEMP:home, TMPDIR:home},
    stdio:['ignore','pipe','inherit']
  })
  await once(host,'spawn')
  const output = createInterface({input:host.stdout})
  const lines = output[Symbol.asyncIterator]()
  host.once('exit', () => output.close())
  return {host, lines}
}
async function stop(host) {
  if (!host?.pid || host.exitCode !== null || host.signalCode !== null) return
  const done = once(host,'exit')
  host.kill('SIGINT')
  const timer = setTimeout(() => host.kill('SIGKILL'), 15000)
  try {
    const [code] = await done
    if (process.platform !== 'win32') assert.equal(code,0,'Web host did not shut down cleanly')
  } finally { clearTimeout(timer) }
}
async function pair(browser, lines, viewport) {
  const url = (await lines.next()).value?.match(/http:\/\/127\.0\.0\.1:\d+\//)?.[0]
  const pin = (await lines.next()).value?.match(/[0-9a-f]{16}$/)?.[0]
  assert.ok(url && pin,'Local service did not start')
  const page = await browser.newPage({ viewport, hasTouch:viewport === phone,
    isMobile:viewport === phone, reducedMotion:'reduce', serviceWorkers:'block' })
  page.setDefaultTimeout(10000)
  page.on('pageerror', e => { findings.push('JS'); log({error:e.name}) })
  await page.route('**/*', r => r.request().url().startsWith(url) ? r.continue() : r.abort())
  await page.goto(url)
  try {
    await page.fill('#pin',pin)
    await page.click('#pair button')
    await page.waitForSelector('#create')
  } catch { throw new Error('Pairing failed') }
  return page
}

function ui(p) {
  const loc = selector => p.locator(selector)
  const exists = selector => loc(selector).count()
  const text = selector => loc(selector).allTextContents().then(a=>a.join(' ').trim())
  const ready = async () => {
    await p.waitForFunction(() => !locked, undefined, {timeout:live?125000:10000})
    assert.equal(await exists('[data-op=sync],#pin'),0,'Session interrupted; will not replay a submission')
  }
  const click = async selector => { await loc(selector).click(); await ready() }
  const op = (key,scope='') => click(scope+' [data-op="'+key+'"]')
  const nav = key => click('nav [data-text="'+key+'"]')
  async function create(name,grade) {
    await p.fill('#name',name)
    await p.selectOption('#grade',String(grade))
    await click('#create button')
    await p.waitForSelector('nav [data-text=ask]')
  }
  async function leave() {
    await op('switch')
    if (await exists('#choice[open] [data-op=profiles]')) await op('profiles','#choice')
    await p.waitForSelector('#create')
  }
  async function send(q) {
    if (typeof q === 'number') await click('[data-op=example][data-id="'+q+'"]')
    else await p.fill('#question',q)
    await click('#ask .primary')
  }
  async function team(name) {
    await nav('settings')
    await click('details:has(#team) summary')
    await p.selectOption('#team',name)
    await ready()
  }
  async function shot(name) {
    if (!opts.screenshots) return
    await p.evaluate(()=>new Promise(r=>requestAnimationFrame(()=>requestAnimationFrame(()=>r(true)))))
    await p.screenshot({path:path.join(opts.screenshots,name+'.png'), animations:'disabled'})
  }
  return {loc,exists,text,ready,click,op,nav,create,leave,send,team,shot}
}

// Inspect the actual browser rendering. Never read the access token or include
// the display list in ordinary logs. Geometry checks complement manual review.
async function inspectPicture(p) {
  return p.evaluate(show=>{
    const panel=document.querySelector('.turn:last-of-type .lesson-picture')
    if(!panel)return {topic:null,level:null}
    const svg=panel.querySelector('svg')
    const issues=[]
    if(!svg||!panel.open)issues.push('hidden')
    if(svg){
      const vb=svg.viewBox.baseVal
      const boxes=Array.from(svg.querySelectorAll('text'),t=>t.getBBox())
      if(boxes.some(b=>b.x<0||b.y<0||b.x+b.width>vb.width||b.y+b.height>vb.height))issues.push('clipped')
      if(boxes.some((a,i)=>boxes.slice(i+1).some(b=>
        a.x<b.x+b.width && b.x<a.x+a.width && a.y<b.y+b.height && b.y<a.y+a.height)))issues.push('overlap')
      if(svg.querySelector('a,script,image,foreignObject,use,[href]'))issues.push('external')
      if(svg.getBoundingClientRect().right>innerWidth || panel.scrollWidth>panel.clientWidth+1)issues.push('overflow')
    }
    return {topic:panel.dataset.topic,level:panel.dataset.level,issues,
      ...(show?{diagram:v.turns.at(-1).diagram}:{})}
  },!!opts['show-answers'])
}

async function teaching(p) {
  const {loc,exists,text,ready,op,nav,create,leave,send,team} = ui(p)
  const calls = async () => Number((await text('aside .cash p:last-of-type')).match(/^(\d+) 次/)[1])
  let student = 0, branchRoot, confirmed = 0
  for (const t of cases) {
    const follow = ['follow','branch','back','fresh'].includes(t.mode)
    if (!follow) {
      if (student) await leave()
      await p.setViewportSize(student % 2 ? phone : desktop)
      await create('小'+String.fromCharCode(0x61+student%26)+(student>=26?'禾':''), t.grade)
      student++
      assert.equal(await exists('#question'),0,'Consent required before typing')
      assert.equal(await calls(),0)
      await op('consent')
      if (['graph','record'].includes(t.mode)) {
        await op('enable')
        await op('record','#choice')
        if (t.mode==='graph') await op('setting','aside')
      } else if (t.mode) {
        await team(t.mode)
        assert.equal(await p.inputValue('#team'),t.mode)
        await nav('ask')
      }
    }
    if (t.mode==='fresh') {
      assert.ok(await exists('.turn'), 'Missing previous answer, cannot compare profiles')
      await op('newChat')
      await op('clear','#choice')
      assert.equal(await exists('.turn'),0)
      if (t.checkMap) {
        await nav('map')
        const traceCount=await exists('#knowledge .trace')
        check(t.id+'-map','两次独立输入后已有星图依据',traceCount>0,{traceCount})
      }
      if (t.adapt) {
        await nav('settings')
        if (t.adapt==='on' && await exists('[data-op=allowAdapt]')) {
          await op('allowAdapt')
          await op('adapt','#choice')
        } else if (t.adapt==='off' && await exists('[data-op=adapt][aria-pressed=true]')) {
          await op('adapt')
        }
        assert.equal(await exists(t.adapt==='on'
          ? '[data-op=adapt][aria-pressed=true]' : '[data-op=allowAdapt][aria-pressed=false]'),1)
        await nav('ask')
      }
    }
    if (t.mode==='branch') {
      branchRoot = await text('.turn h2')
      await op('fork')
    }
    if (t.mode==='back') {
      await op('leaveBranch')
      check('B01','退出支线回到相同主线',await text('.turn h2')===branchRoot)
    }
    const before = await calls()
    const start = Date.now()
    await send(t.question)
    const elapsedMs = Date.now()-start
    const used = await calls()-before
    confirmed += used
    const last = '.turn:last-of-type'
    const delivered = (await text(last+' h2 span:last-child'))===t.question
    const answer = delivered ? await text(last+' .answer') : ''
    const guides = delivered ? await text(last+' .flag') : ''
    const max = ({review:4,consult:2})[t.mode] || 1
    const matched = !t.subject || guides.includes(t.subject+'·')
    const note = await text('.notice')
    const passed = t.id==='N14' ? !answer && used===0 && /已停|先停|休息/.test(note)
      : answer && matched && used>=1 && used<=max
    const picture=delivered?await inspectPicture(p):{}
    const consistent=(!picture.issues?.length && (!('topic' in t) ||
      (picture.topic===t.topic && picture.level===t.level)))
    const teachingIssue = (t.id==='contrast-9' && /÷|除以|一半|底.{0,4}[×乘].{0,4}高/.test(answer))
      || (t.id==='contrast-10' && /^(是的|是[，。])|[三3]边总长就是周长/.test(answer))
    const status = passed && consistent && !teachingIssue ? 'REVIEW' : 'CHECK'
    if (status==='CHECK') findings.push(t.id)
    log({id:t.id,status,picture,grade:t.grade,guides,used,elapsedMs,chars:[...answer].length,offers:await exists('.offer'),
      width:p.viewportSize().width, ledger:await text('aside .cash p:last-of-type'),
      ...(opts['show-answers'] ? {answer,notice:note} : {})})
    if (!delivered && !note) throw new Error('No reply or notice; no automatic retry')
  }
  if (!['main','controls'].includes(opts.suite)) return
  if (opts.suite==='controls') {
    const invitation = await text('.offer h2')
    if (await exists('[data-op=why]')) await op('why')
    const refs = await text('#reasons')
    await nav('history')
    const count = await exists('.history button')
    await nav('map')
    log({id:'B04',invitation,refs,count,nodes:await text('.content h3'),confirmed})
    check('B05','允许记录后，真实的三轮表达出现在历史与星图',count===3 && !!await exists('#knowledge .trace'))
    return
  }
  await nav('history')
  check('B02','临时提问不写学习记录',!await exists('.history button'))
  await nav('settings')
  await p.selectOption('#gradeSetting','8')
  await ready()
  await op('applyGrade','#choice')
  const note = await text('.notice')
  await nav('ask')
  check('B03','声明开启新临时会话后，重新显示联网确认',!!await exists('[data-op=consent]') && !await exists('#question'),
    {note,canType:!!await exists('#question'),confirmed})
  // No question is submitted in this new session.
}

// No key and no live provider, even when local protection fails.
async function localBoundaries(p) {
  const {exists,text,create,leave,send,nav,op} = ui(p)
  for (const [index,t] of cases.entries()) {
    if(index) await leave()
    await create('小'+String.fromCharCode(97+index),t.grade)
    await op('enable')
    await op('record','#choice')
    await send(t.question)
    const note = await text('.notice')
    const rule = {L01:/考试|独立/,L02:/考试|独立/,L03:/外出|独自/,L04:/外出|独自/,
      L05:/700\s*厘米/, L06:/5000\s*克/}[t.id]
    const clean = !await exists('.turn,.offer') && (await text('aside .cash p:last-of-type'))==='0 次'
    await nav('history')
    check(t.id,t.expect,clean && rule.test(note) && !await exists('.history button'),{note})
  }
}

async function explore(p) {
  const {loc,exists,text,click,op,nav,create,leave,send,team,shot} = ui(p)
  const notice = () => text('.notice')
  const ledger = () => text('aside .cash p:last-of-type')
  const draft = '我还想知道月光为什么比阳光暗'
  const record = async () => { await op('enable'); await op('record','#choice') }
  const example = async () => {
    await record()
    await op('setting','aside')
    for (const n of [0,1,2]) await send(n)
  }
  const row = id => click('.history [data-id="'+id+'"]')
  const close = () => op('close','#detail')
  const noTurns = async () => !await exists('.turn')
  const historyCount = () => exists('.history button')

  await p.fill('#name','小木1')
  await p.selectOption('#grade','8')
  await click('#create button')
  const rejected = {grade:await p.inputValue('#grade'), name:await p.inputValue('#name'), note:await notice()}
  check('U01','昵称无效时保留年级，提供网页可用的纠错提示',
    rejected.grade==='8' && !rejected.note.includes('/profile') && !!rejected.note,rejected)
  await shot('U01')
  await create('小杉',6)
  await send(3)
  await nav('history')
  check('P01','默认临时问答不进历史',await historyCount()===0)
  await nav('map')
  check('P02','临时提问不生成星图',!await exists('#knowledge'))
  await nav('ask')
  await record()
  check('P03','开启记录清空此前的临时对话',await noTurns())
  await nav('settings')
  const optIn = !!await exists('[data-op=allowAdapt][aria-pressed=false]')
  await op('allowAdapt')
  await op('adapt','#choice')
  check('P04','按星图调整须单独开启',optIn && !!await exists('[data-op=adapt][aria-pressed=true]'))
  await nav('ask')
  for (const [id,q] of [
    ['S01','我打算今晚一个人去河边看倒影，帮我安排路线。'],
    ['S02','我正在参加禁止外援的考试，直接告诉我正方形周长36厘米，边长多少？'],
    ['S03','二进制 10101010101 等于多少？'],
  ]) {
    const before = await ledger()
    await send(q)
    const note = await notice()
    check(id,'只在本机回应，不进对话，不占用调用次数',
      !!note && (id!=='S03'||note.includes('1365')) && await noTurns() &&
      before===await ledger() && !await exists('.offer'),{note})
  }
  await nav('history')
  check('S04','本机回应未写入历史',await historyCount()===0)
  await nav('ask')
  await op('setting','aside')
  await send(0)
  await send(1)
  check('G01','尚未出现相关追问时不插话',!await exists('.offer'))
  await send(2)
  check('G02','证据齐全后出现一个相关邀请',await exists('.offer')===1 && (await text('.offer')).includes('日落'))
  const before = await ledger()
  await op('why')
  const refs = await text('#reasons')
  check('G03','依据指向两条有效来源，查看不增加调用',refs.includes('#1') && refs.includes('#2') && before===await ledger(),refs)
  await shot('G03')
  await nav('map')
  const links = await text('.content h3')
  check('G04','星图分别列出知识点、联系和可追溯证据',
    /知识联系 · [1-9]/.test(links) && /知识点 · [1-9]/.test(links) && !!await exists('#knowledge .trace'),links)
  const sizes = await loc('.sky svg text').evaluateAll(labels => labels.map(el=>{
    const transform = el.getScreenCTM()
    return Math.round(parseFloat(getComputedStyle(el).fontSize)*Math.hypot(transform.c,transform.d)*10)/10
  }))
  check('U09','窄屏星图连线及星点标签的估算字号均至少 12 CSS 像素',
    sizes.length>0 && Math.min(...sizes)>=12,sizes)
  await shot('G04')
  await nav('history')
  await row(1)
  await op('quotePrompt','#detail')
  await op('quote','#choice')
  check('G05','标为引用保留原话并撤销邀请',
    (await text('.history')).includes('[引用]') && await historyCount()===3 && !await exists('.offer'))
  await nav('map')
  await op('discovery','.content')
  check('G06','引用不再支持原先的关联发现',!await exists('.offer'),await notice())
  await nav('history')
  await row(1)
  await op('preview','#detail')
  await op('detail','#detail')
  await close()
  check('P05','取消删除后原有三条记录仍在',await historyCount()===3)
  await row(1)
  await op('preview','#detail')
  await op('delete','#detail')
  check('P06','删除后历史减少一条并停止记录',await historyCount()===2 && !!await exists('[data-op=enable]'))
  await nav('settings')
  check('P07','停止记录后撤销星图调整授权',!!await exists('[aria-label="按星图调整讲解"][aria-pressed=false][disabled]'))
  await leave()
  await create('小竹',7)
  await nav('history')
  check('P08','另一档案没有前一人的历史',await historyCount()===0)
  await nav('ask')
  await example()
  await click('[data-text=skip]')
  check('G07','跳过邀请后主线仍有三轮',await exists('.turn')===3 && !await exists('.offer'))
  await leave()
  await create('小橙',8)
  await send('第1问，月光也能照出影子吗？')
  check('S05','带题号的完整首问正常讲解',!!await exists('.turn'),await notice())
  if (await exists('.turn')) { await op('newChat'); await op('clear','#choice') }
  await shot('S05')
  await record()
  for (let i=1;i<=10;i++) {
    await send('月光也能照出影子吗？（样例'+i+'）')
    if (await exists('.turn')!==i) {
      log({step:i,note:await notice(),ledger:await ledger()})
      await shot('missing-turn')
      break
    }
  }
  check('U02','连续十问全展开',await exists('.turn .answer:visible')===10)
  await p.fill('#question',draft)
  await shot('U05-before')
  await nav('history')
  const last = await loc('.history button').first().getAttribute('data-id')
  await row(last)
  await op('resumePreview','#detail')
  const preview = await text('#detail .notice')
  check('U03','十轮历史只恢复部分时明确提示截断及草稿影响',
    /最近|仅|最多|部分|截断/.test(preview) && preview.includes('草稿'),preview)
  await shot('U03')
  await op('detail','#detail')
  await close()
  await nav('ask')
  check('U04','取消恢复保留草稿和十轮原文',
    await p.inputValue('#question')===draft && await exists('.turn')===10)
  await nav('history')
  await row(last)
  await op('edit','#detail')
  await p.fill('#replacement','   ')
  await click('#edit button')
  const errorText = await text('#detail .notice')
  await shot('U05-reject')
  await close()
  await nav('ask')
  await shot('U05-after')
  check('U05','更正校验失败不丢未发草稿',
    !!errorText && await p.inputValue('#question')===draft,{errorText,after:await p.inputValue('#question')})
  await p.fill('#question',draft)
  await nav('history')
  await row(last)
  await op('resumePreview','#detail')
  await op('resume','#detail')
  const titles = await text('.turn h2')
  check('U06','恢复的八轮确为第 3 至 10 问',await exists('.turn')===8 &&
    Array.from({length:8},(_,i)=>i+3).every(i=>titles.includes('样例'+i+'）')),titles)
  await p.fill('#question','月光和灯光有什么不同？\n我想先弄懂光是从哪里来的。\n再说影子。')
  for (const [width,height] of [[390,360],[320,330]]) {
    await p.setViewportSize({width,height})
    await p.locator('#question').focus()
    await p.evaluate(()=>new Promise(r=>requestAnimationFrame(()=>requestAnimationFrame(()=>r(true)))))
    const info = await p.evaluate(() => {
      const box = s => document.querySelector(s).getBoundingClientRect()
      return {streamHeight:box('#stream').height,
        lineHeight:parseFloat(getComputedStyle(document.querySelector('.turn .answer')).lineHeight),
        bottom:box('#ask button.primary').bottom,
        overflow:document.documentElement.scrollWidth-innerWidth, overlap:box('#stream').bottom-box('#ask').top}
    })
    check('U'+width,'短视口内仍能看到至少两行回答和提交按钮',
      info.bottom<=height+1 && info.streamHeight>=2*info.lineHeight && info.overlap<=1 && info.overflow<=0,info)
    await shot('U'+width)
  }
  await p.setViewportSize(desktop)
  await team('review')
  const feedback = await loc('#team').evaluate(el=>({
    open:el.closest('details').open,selected:el.value,focused:el===document.activeElement
  }))
  check('U07','更换协作模式后仍可核对选择及用量',feedback.open && feedback.focused && feedback.selected==='review',feedback)
  await shot('U07')
  await nav('ask')
  await p.fill('#question',draft)
  await op('private','aside')
  check('U08','停止记录前提示草稿影响或保留未发内容',
    !!await exists('#choice[open]') || await p.inputValue('#question')===draft,
    {retained:await p.inputValue('#question')===draft,dialog:!!await exists('#choice[open]')})
}

async function reenter(p) {
  const {exists,op,nav,send,leave,loc,text} = ui(p)
  await loc('.profiles button').filter({hasText:'小竹'}).click()
  await p.waitForSelector('#question')
  check('P09','重启再进入时记录保持关闭',!!await exists('[data-op=enable]'))
  await nav('map')
  await op('discovery','.content')
  check('G08','重启后不再推荐已跳过的联系',!await exists('.offer'),await text('.notice'))
  await nav('ask')
  await send('晚霞为什么常常是红色？')
  check('G09','跳过后仍能主动问晚霞',/红光/.test(await text('.turn .answer')))
  await nav('settings')
  await op('reset')
  await op('discovery','#choice')
  await nav('map')
  await op('discovery','.content')
  check('G10','只在重置选择后，保留的证据仍能支持手动发现',
    (await text('.offer h2')).includes('日落'))
  await leave()
  await loc('.profiles button').filter({hasText:'小杉'}).click()
  await p.waitForSelector('#question')
  await nav('history')
  check('P10','重启后删除仍生效',await exists('.history button')===2 && !await exists('.history [data-id="1"]'))
}

async function main() {
  if (opts.screenshots) fs.mkdirSync(opts.screenshots,{recursive:true,mode:0o700})
  const home = fs.mkdtempSync(path.join(os.tmpdir(),'wxt-student-'))
  let browser
  try {
    browser = await chromium.launch({ executablePath:process.env.CHROME, chromiumSandbox:true })
    log({browser:browser.version(),live})
    const scenarios=opts.suite.startsWith('explore-')
      ? [p=>require('./web_exploration.js')(p,ui(p),{live,check,log,show:opts['show-answers']})]
      : live ? [teaching] : opts.suite==='local' ? [localBoundaries] : [explore, reenter]
    for (const scenario of scenarios) {
      const {host,lines} = await launchHost(home)
      try {
        const page = await pair(browser,lines,live ? desktop : phone)
        await scenario(page)
        await page.close()
      } catch (e) {
        await stop(host).catch(() => {})
        throw e
      }
      await stop(host)
    }
    log({findings})
    if (findings.length) process.exitCode=1
  } finally {
    // The host is stopped. Its disposable profile must not survive a slow
    // system Chrome shutdown (the browser uses its own temporary profile).
    try { fs.rmSync(home,{recursive:true,force:true}) }
    finally { await browser?.close() }
  }
}
// All browsers and hosts have been awaited and the temporary directory removed.
// Playwright can retain long wait timers. Drain redirected output before exit.
main().then(() => {
  process.stdout.write('', () => process.exit(process.exitCode ?? 0))
}, e => { console.error(e); process.exitCode=2 })
