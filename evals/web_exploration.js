'use strict'
// Test the product through the same controls a student uses. Synthetic prompts
// only. Online cases use a fresh temporary profile per pair, under the per-run cap.
const assert = require('node:assert/strict')
const examples = require('./scenarios/visuals.json')

module.exports = async function exploration(p, ui, options) {
  const {live,check,log,show} = options
  const {create,send,text,exists,click,nav,ready,op,leave,shot} = ui
  const row=n=>'.turn[data-number="'+n+'"] '
  const btn=(key,n=1)=>row(n)+'[data-picture="'+key+'"]'
  const choose=(key,n)=>click(btn(key,n))
  const panel=n=>row(n)+'details.lesson-picture'
  const state=n=>p.locator(panel(n)).getAttribute('data-state')
  const frame=()=>p.evaluate(()=>new Promise(resolve=>requestAnimationFrame(()=>requestAnimationFrame(()=>resolve(true)))))
  const cost=()=>text('aside .cash p:last-of-type')
  const draft='我这样挪完，面积变了没有？为什么？'

  if (live) {
    const topics=['triangle','binary-search','dissolve']
    const scenarios=[
      [5,0,'x8',draft], [11,0,'x8',draft],
      [5,1,'next','这一步以后，应该在哪几格继续找？为什么？'],
      [8,1,'next','这一步以后，应该在哪几格继续找？为什么？'],
      [8,2,'','图上两条线最后还是一样高吗？为什么？'],
      [11,2,'','两杯水都变成原来的两倍，图上两条线最后还是一样高吗？为什么？'],
      [8,0,'x8 h2','它跑到外侧后又矮了一截，和最初相比呢？差了几平方格？'],
      [5,0,'x8 h2','现在我把高改成了3格，底照旧，面积还是图上这么大吗？'],
      [11,0,'x5','只解释图中垂线的意义，不用算数字。'],
      [5,1,'goal8 next','为什么一次就结束了，二分查找每次都这么快吗？'],
      [8,1,'goal9 next next next','到底是没找到还是根本没有？能给我一个理由吗？'],
      [11,1,'goal2 next','这一轮为什么能直接省掉这么多？假如顺序打乱了呢？'],
      [5,1,'next','我想自己找。只给一个提示，别说方向、剩下哪几格或答案。'],
      [8,0,'','蓝色虚线量的是什么？换成斜边行吗？'],
      [5,2,'','为什么开始有长有短，后来就一样长了？']
    ]
    for(const [index,[grade,subject,path,q]] of scenarios.entries()){
      if(index)await leave()
      const topic=topics[subject], id='E'+(index+1)
      const small=index%2===0
      await p.setViewportSize(small?{width:390,height:844}:{width:1280,height:800})
      await create('禾'+String.fromCharCode(97+index),grade)
      await op('consent')
      await send(examples.find(e=>e.id===topic).question)
      const opened=!!await exists(panel(1)+'[data-topic="'+topic+'"] [data-picture=quote]')
      check(id+'-start','有匹配的图解和引用入口',opened,{topic,grade,...(show?{a:await text(row(1)+'.answer')}:{})})
      if(!opened){log({id,grade,cost:await cost(),skipped:'no matching diagram'});continue}
      const before=await cost()
      await choose('show')
      if(path){
        await choose('explore')
        for(const action of path.split(' '))await choose(action)
      }
      await choose('quote')
      const selected=await state(1)
      assert.equal(await cost(),before)
      const summary=await text('#reference')
      await send(q)
      const answer=await text(row(2)+'.answer')
      const delivered=answer.length>0&&await exists(btn('review',2))===1
      check(id,'收到回答并可回看同一步',delivered,{topic,grade,selected,cost:await cost()})
      if(show)log({id,grade,selected,summary,q,answer,note:await text('.notice')})
      if(delivered){
        await choose('review',2)
        assert.equal(await p.locator(row(2)+'.review-picture').getAttribute('data-state'),selected)
      }
    }
    return
  }

  await create('禾苗',8)
  await send(4)
  const initial=await cost()
  let requests=0
  const track=()=>requests++
  p.on('request',track)
  await choose('show')
  await choose('explore')
  const triangle=panel(1)
  for(const h of [4,2])for(const x of [3,5,8]){
    await choose('h'+h)
    await choose('x'+x)
    assert.equal(await state(1),'t'+x+'-'+h)
    assert.ok((await text(triangle+' strong')).includes(3*h+' 平方格'))
    const pts=await p.locator(triangle+' polygon').evaluate(poly=>Array.from(poly.points,pt=>[pt.x,pt.y]))
    assert.deepEqual(pts,[[24,152],[216,152],[24+32*x,152-32*h]])
  }
  await choose('show')
  await shot('triangle')
  await p.fill('#question',draft)
  await choose('quote')
  const original=await text('#reference')
  await choose('h4')
  assert.equal(await text('#reference'),original)
  await choose('quote')
  assert.notEqual(await text('#reference'),original)
  await click('[data-picture=remove]')
  assert.equal(await p.inputValue('#question'),draft)
  await choose('quote')
  await choose('h2')
  assert.equal(await cost(),initial)
  assert.equal(requests,0,'Local exploration must make zero requests')
  p.off('request',track)
  await nav('settings')
  await nav('ask')
  assert.equal(await p.inputValue('#question'),draft)
  assert.equal(await state(1),'t8-2')
  await shot('reference')
  await click('#ask .primary')
  assert.equal(await exists('#reference'),0)
  await choose('review',2)
  assert.equal(await state(1),'t8-2')
  assert.equal(await exists(row(2)+'.review-picture[data-state="t8-4"] svg'),1)
  await shot('review')
  await choose('review',2)
  await choose('reset')
  assert.equal(await state(1),'t3-4')
  await choose('original')
  assert.equal(await state(1),'original')
  await choose('text')
  await send(5)
  const search=panel(3)
  await choose('explore',3)
  for(const [target,steps] of [[10,[7,3,1,1]],[2,[7,3,1,1]],[8,[7,1]],[9,[7,3,1,0]]]){
    await choose('goal'+target,3)
    for(const [step,count] of steps.entries()){
      if(step)await choose('next',3)
      assert.equal(await state(3),'b'+target+'-'+step)
      assert.equal(await exists(search+' circle'),count)
      assert.equal(await p.isDisabled(btn('next',3)),step===steps.length-1)
      assert.equal(await p.isDisabled(btn('prev',3)),!step)
      if(target===10&&step===1){
        await choose('show',3)
        await shot('binary')
      }
    }
    await choose('prev',3)
    assert.equal(await state(3),'b'+target+'-'+(steps.length-2))
  }
  await choose('quote',3)
  await send('换个话题，月亮为什么是圆的？')
  assert.ok(await exists('#reference'))
  assert.equal(await p.inputValue('#question'),'换个话题，月亮为什么是圆的？')
  await click('[data-picture=remove]')
  await p.fill('#question','')
  await send(6)
  assert.equal(await exists(btn('quote',4)),1)
  assert.equal(await exists(btn('explore',4)),0)
  await choose('quote',4)
  await send('两条线最终一样高吗？')
  assert.ok((await text(row(5)+'.answer')).includes('一样高'))
  for(const [width,height] of [[320,568],[390,844],[667,375],[800,640],[1280,800]]){
    await p.setViewportSize({width,height})
    await choose('show',1)
    await choose('explore',1)
    await choose('x8')
    await choose('quote')
    await frame()
    const ok=await p.evaluate(()=>{
      const ask=document.querySelector('#ask').getBoundingClientRect()
      return document.documentElement.scrollWidth<=innerWidth&&ask.bottom<=innerHeight+1&&
        document.querySelector('#stream').clientHeight>45&&
        [...document.querySelectorAll('.example-row,.picture-tools,#reference')].every(s=>s.scrollWidth<=s.clientWidth+1)
    })
    await shot('narrow'+width)
    assert.ok(ok,'No clipping with a quotation at '+width+'x'+height)
    await click('[data-picture=remove]')
    await choose('original')
  }

  // Wait for a new answer, inspect an earlier drawing, release delivery.
  await p.setViewportSize({width:390,height:844})
  const summary=panel(4)+' summary'
  await click(summary)
  let hold,arrived
  const pending=new Promise(resolve=>hold=resolve)
  const waiting=new Promise(resolve=>arrived=resolve)
  await p.route('**/state',async r=>{
    const response=await r.fetch({maxRedirects:0})
    if((await response.json()).delivery){arrived();await pending}
    await r.fulfill({response})
  })
  const offset=()=>p.locator(summary).evaluate(el=>Math.round(el.getBoundingClientRect().top-document.querySelector('#stream').getBoundingClientRect().top))
  let before
  await p.fill('#question','月光也能照出影子吗？')
  await p.click('#ask .primary')
  try{
    await Promise.race([waiting,p.waitForTimeout(3000)])
    await p.click(summary)
    await frame()
    before=await offset()
  }finally{hold()}
  await ready()
  await p.unroute('**/state')
  const after=await offset()
  await shot('arrival')
  assert.ok(await p.locator(summary).evaluate(s=>s===document.activeElement))
  assert.ok(Math.abs(after-before)<=2,'Moving the active summary: '+before+' to '+after)
  await op('latest')
  await nav('settings')
  await p.selectOption('#pictures','manual')
  await ready()
  await nav('ask')
  assert.equal(await exists(panel(4)+'[open]'),0)
  await choose('show',4)
  assert.equal(await exists(panel(4)+'[open] svg'),1)
  await choose('quote',4)
  await p.fill('#question','我想先留着草稿')
  await nav('settings')
  await p.selectOption('#pictures','off')
  await ready()
  await nav('ask')
  assert.equal(await exists('.lesson-picture,#reference,[data-picture]'),0)
  assert.equal(await p.inputValue('#question'),'我想先留着草稿')
  await p.fill('#question','')
  await nav('settings')
  await p.selectOption('#pictures','auto')
  await ready()
  await nav('ask')
  assert.equal(await exists('[data-picture=review]'),0)
  await choose('explore',1)
  await choose('x8')
  await choose('quote')
  await send('这一步和最初相比呢？')
  assert.equal(await exists(btn('review',7)),1)
  for(let i=0;i<14;i++)await send(3)
  assert.equal(await exists('#stream .turn'),20)
  assert.equal(await exists(row(1)+'h2'),0)
  assert.equal(await exists(row(7)+'h2'),1)
  assert.equal(await exists(btn('review',7)),0,'Eviction must also remove the replay action')
  log({local:'passed',states:20,requests,before,after})
}
