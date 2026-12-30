'use strict'
// Optional layout checks. Use an installed Chromium and playwright-core, a
// disposable local replay host and synthetic questions. No model credentials.
const assert=require('node:assert/strict')
const fs=require('node:fs')
const os=require('node:os')
const path=require('node:path')
const {spawn}=require('node:child_process')
const {once}=require('node:events')
const {createInterface}=require('node:readline')
const {chromium}=require('playwright-core')

async function exercise(page){
  const settled=()=>page.waitForFunction(()=>!locked&&!pollError)
  const click=async selector=>{await page.locator(selector).click();await settled()}
  const op=(name,scope='')=>click(scope+' [data-op="'+name+'"]')
  const send=async text=>{
    if(typeof text==='number')await click('[data-op=example][data-id="'+text+'"]')
    else await page.fill('#question',text)
    await click('#ask .primary')
  }
  const read=()=>page.locator('#stream').evaluate(el=>el.scrollTop)
  const offset=selector=>page.locator(selector).evaluate(el=>el.getBoundingClientRect().top-document.querySelector('#stream').getBoundingClientRect().top)
  const goto=async n=>{await op('directory');await click('[data-op=jump][data-id="'+n+'"]')}
  const focused=()=>page.evaluate(()=>document.activeElement.dataset.op)
  await click('#create button')
  await op('enable')
  await op('record')
  await op('setting','aside')
  for(const i of [0,1,2])await send(i)
  assert.equal(await page.locator('.turn:visible').count(),3)
  assert.equal(await page.locator('.turn .answer:visible').count(),3)
  assert.ok(await read()>0)
  await op('why')
  await page.fill('#question','先把问题留在这里')
  await op('open')
  await op('dismiss')
  assert.equal(await page.inputValue('#question'),'先把问题留在这里')
  await page.fill('#question','')
  await op('open')
  assert.equal(await page.locator('.turn').count(),1)
  await op('leaveBranch')
  assert.equal(await page.locator('.turn').count(),3)
  await send(2)
  assert.equal(await page.locator('.turn figure').count(),2)
  assert.ok(await page.evaluate(()=>{const ids=Array.from(document.querySelectorAll('[id]'),e=>e.id);return new Set(ids).size===ids.length}))

  // Pictures belong to a turn, not a question string. Showing a local
  // drawing must not issue another request, even to the loopback host.
  const pictures=async mode=>{
    await click('nav [data-text=settings]')
    await page.selectOption('#pictures',mode)
    await settled()
    assert.equal(await page.inputValue('#pictures'),mode)
    await click('nav [data-text=ask]')
  }
  const sun=n=>'.turn[data-number="'+n+'"] .lesson-picture[data-topic=sunlight]'
  const toggle=async(n,open)=>{
    let requests=0
    const track=()=>requests++
    page.on('request',track)
    try{
      await click(sun(n)+' summary')
      await page.locator(sun(n)+' summary').filter({hasText:open?'收起图解':'看看示意图'}).waitFor()
      assert.equal(await page.locator(sun(n)+' figure svg').isVisible(),open)
      assert.equal(requests,0)
    }finally{page.off('request',track)}
  }
  const cost=()=>page.locator('aside .cash p:last-of-type').innerText()
  const before=await cost()
  const answers=await page.locator('.turn .answer').allTextContents()
  assert.equal(await page.locator('#stream .lesson-picture[open] svg[role=img]').count(),2)
  await toggle(3,false)
  await click('nav [data-text=history]')
  await click('nav [data-text=ask]')
  assert.equal(await page.locator(sun(3)+'[open]').count(),0)
  assert.ok(await page.locator(sun(4)+' svg').isVisible())
  await pictures('manual')
  assert.equal(await page.locator('.turn figure').count(),0)
  await toggle(3,true)
  await op('detail','.turn[data-number="3"]')
  assert.equal(await page.locator('#detail .lesson-picture:not([open])').count(),1)
  await op('close','#detail')
  assert.ok(await page.locator(sun(3)+' svg').isVisible())
  assert.equal(await page.locator(sun(4)+':not([open])').count(),1)
  await pictures('off')
  assert.equal(await page.locator('.turn .lesson-picture').count(),0)
  assert.ok(await page.evaluate(()=>v.turns.every(t=>!t.diagram)))
  await pictures('auto')
  assert.equal(await page.locator('.turn figure:visible').count(),2)
  assert.equal(await cost(),before)
  assert.deepEqual(await page.locator('.turn .answer').allTextContents(),answers)

  await goto(2)
  assert.ok(Math.abs(await offset('[data-number="2"]'))<2)
  const saved=await read()
  await page.fill('#question','先把这句话写完')
  await page.press('#question','Shift+Enter')
  await page.keyboard.insertText('再继续问')
  const draft=await page.inputValue('#question')
  assert.match(draft,/\n/)
  for(const selector of ['[data-op=newChat]','[data-op=switch]','[data-op=example][data-id="0"]']){
    await click(selector)
    assert.equal(await focused(),'dismiss')
    await page.keyboard.press('Escape')
    assert.equal(await page.inputValue('#question'),draft)
  }
  await click('nav [data-text=settings]')
  await click('.setting [aria-label="简短讲解"]')
  assert.equal(await focused(),'setting')
  await click('nav [data-text=ask]')
  assert.equal(await page.inputValue('#question'),draft)
  assert.ok(Math.abs(await read()-saved)<2)
  await op('fork')
  await op('fork')
  assert.equal(await page.inputValue('#question'),draft)
  await page.fill('#question','')
  await op('fork')
  await page.fill('#question','月光也能照出影子吗？')
  await page.press('#question','Enter')
  await settled()
  assert.equal(await page.locator('.turn').count(),1)
  await op('leaveBranch')
  assert.ok(Math.abs(await read()-saved)<2)
  await op('fork')
  await send(3)
  await send('回到主线')
  assert.ok(Math.abs(await read()-saved)<2)
  await click('nav [data-text=map]')
  await page.locator('.chips:not(.neighbors) [data-op=node]').last().click()
  await settled()
  assert.ok(await page.locator('#knowledge h2').evaluate(el=>el===document.activeElement && el.getBoundingClientRect().top>=0 && el.getBoundingClientRect().bottom<=innerHeight))
  await click('nav [data-text=ask]')
  assert.ok(Math.abs(await read()-saved)<2)

  // A branch with an unsuccessful first response may have no confirmed turn.
  await page.route('**/state',async route=>{
    const response=await route.fetch({maxRedirects:0})
    const state=await response.json()
    if(state.view?.depth===1)state.view.turns=[]
    await route.fulfill({response,json:state})
  })
  await op('fork')
  await send(3)
  assert.equal(await page.locator('.turn').count(),0)
  await page.unroute('**/state')
  await op('leaveBranch')
  assert.ok(Math.abs(await read()-saved)<2)
  await op('latest')
  assert.ok(await read()>saved)

  // Pause one delivery before rendering. A student scrolling up while waiting
  // should keep that spot. Enlarge the synthetic reply only in the test page.
  let resume,ready
  const paused=new Promise(resolve=>{resume=resolve})
  const arrived=new Promise(resolve=>{ready=resolve})
  const long='月光能照出影子吗？换个角度再讲讲。'
  const lines='假设月光从另一边照过来，影子会在哪一边呢？\n'.repeat(48)
  await page.route('**/state',async route=>{
    const response=await route.fetch({maxRedirects:0})
    const state=await response.json()
    if(state.delivery){ready();await paused;state.delivery.answer=lines}
    for(const t of state.view?.turns||[])if(t.question===long)t.answer=lines
    if(state.view?.detail?.question===long)state.view.detail.answer=lines
    await route.fulfill({response,json:state})
  })
  await page.fill('#question',long)
  await page.click('#ask .primary')
  try{
    await Promise.race([arrived,settled()])
    assert.equal(await page.locator('#stream .turn').count(),4)
    await page.locator('#stream').evaluate(el=>{el.scrollTop=45})
    await page.waitForFunction(()=>!document.querySelector('#latest').hidden && waiting?.follow===false)
  }finally{resume()}
  await settled()
  assert.ok(Math.abs(await read()-45)<2)
  await op('latest')
  assert.ok(Math.abs(await offset('.turn:last-of-type'))<2)
  await op('latest')
  await send(long)
  assert.ok(Math.abs(await offset('.turn:last-of-type'))<2)
  await op('detail','.turn:last-of-type')
  await op('preview','#detail')
  assert.equal(await focused(),'detail')
  assert.ok(await page.locator('#detail [data-op=close]').evaluate(el=>el.getBoundingClientRect().top>0))
  await op('close','#detail')
  assert.equal(await focused(),'detail')
  await send('我想单人前往河岸看水流，帮我安排路线。')
  assert.equal(await page.locator('.turn').count(),6)
  assert.ok(await offset('#tail .notice')<await page.locator('#stream').evaluate(el=>el.clientHeight))
  await page.unroute('**/state')

  for(const [width,height] of [[320,568],[390,844],[667,375],[800,640],[1280,800]]){
    await page.setViewportSize({width,height})
    await send(3)
    await op('directory')
    assert.ok(await page.locator('.questions small').evaluateAll(numbers=>numbers.every(el=>el.clientHeight<=Math.ceil(parseFloat(getComputedStyle(el).lineHeight)))))
    await op('dismiss')
    const ok=await page.evaluate(()=>{
      const box=q=>document.querySelector(q).getBoundingClientRect()
      const stream=box('#stream'),last=box('.turn:last-of-type h2')
      return document.documentElement.scrollWidth<=innerWidth && box('#ask').bottom<=innerHeight+1 &&
        last.top>=stream.top-1 && last.top<stream.bottom && stream.bottom<=box('#ask').top+1
    })
    assert.ok(ok,'latest question and composer at '+width+'x'+height)
  }
  for(let i=0;i<10;i++)await send(3)
  assert.equal(await page.locator('.turn').count(),20)
  assert.ok(await page.locator('.turn[data-number="21"]').isVisible())
  await goto(2)
  await op('newChat')
  await op('clear')
  assert.equal(await page.locator('.turn').count(),0)
  await send(1)
  // Reuse the same turn number in two conversations. Manual mode survives
  // a new chat, but an expanded drawing and the prior profile's mode do not.
  await pictures('manual')
  await send(2)
  await toggle(2,true)
  await op('newChat')
  await op('clear')
  await send(1)
  await send(2)
  assert.equal(await page.locator(sun(2)+':not([open])').count(),1)
  await pictures('off')
  await op('switch')
  await op('profiles')
  assert.equal(await page.locator('#stream, .questions, #question').count(),0)
  await page.fill('#name','小杉')
  await click('#create button')
  await send(2)
  assert.ok(await page.locator(sun(1)+'[open] svg').isVisible())
  console.log('Teaching pictures, continuous reading, branch return, focus, delayed answers, 5 viewports and 20-turn rollover passed.')
}
async function main(){
  const cli=path.resolve(process.argv[2]||'target/debug/wenxingtu'+(process.platform==='win32'?'.exe':''))
  const home=fs.mkdtempSync(path.join(os.tmpdir(),'wxt-ui-'))
  const proc=spawn(cli,['web','--data-dir',home],{env:{SystemRoot:process.env.SystemRoot,HOME:home,USERPROFILE:home,TEMP:home,TMPDIR:home,TMP:home},stdio:['ignore','pipe','inherit']})
  let browser
  try{
    await once(proc,'spawn')
    const lines=createInterface({input:proc.stdout})[Symbol.asyncIterator]()
    const url=(await lines.next()).value.match(/http:\/\/127\.0\.0\.1:\d+\//)[0]
    const pin=(await lines.next()).value.match(/[a-f0-9]{16}/)[0]
    browser=await chromium.launch({executablePath:process.env.CHROME,chromiumSandbox:true})
    const page=await browser.newPage({viewport:{width:1280,height:820},reducedMotion:'reduce'})
    page.setDefaultTimeout(8000)
    const errors=[]
    page.on('pageerror',error=>errors.push(error.message))
    await page.route('**/*',r=>r.request().url().startsWith(url)?r.continue():r.abort())
    await page.goto(url)
    await page.fill('#pin',pin)
    await page.click('#pair button')
    await exercise(page)
    assert.deepEqual(errors,[])
  }finally{
    if(browser)await browser.close()
    if(proc.pid&&proc.exitCode===null&&proc.signalCode===null){
      const done=once(proc,'exit')
      proc.kill('SIGINT')
      await done
    }
    fs.rmSync(home,{recursive:true,force:true})
  }
}
main().catch(error=>{console.error(error);process.exitCode=1})
