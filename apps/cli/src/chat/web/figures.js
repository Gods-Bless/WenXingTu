'use strict'
// Only render the closed display list from Rust. Do not accept markup,
// arbitrary attributes, image URLs, links or drawing commands from text.
globalThis.teachingPictures=(()=>{
  const ink=Object.freeze({ink:'#163c40',gray:'#526665',teal:'#097366',blue:'#245b99',
    gold:'#995804',red:'#aa3b24',white:'#ffffff',mint:'#c7ebdf',sky:'#d2e6fa',
    sand:'#ffe5ae',rose:'#ffdad1',none:'none'})
  function color(key){
    if(!Object.hasOwn(ink,key))throw new Error('Unknown palette')
    return ink[key]
  }
  function svg(tag,attrs){
    const el=document.createElementNS('http://www.w3.org/2000/svg',tag)
    for(const [name,value] of Object.entries(attrs))el.setAttribute(name,String(value))
    return el
  }
  function render(spec){
    const root=svg('svg',{viewBox:'0 0 360 '+spec.height,role:'img','aria-label':spec.title+'。'+spec.caption,
      'stroke-linejoin':'round','stroke-linecap':'round','stroke-width':1.6})
    const point=p=>{
      if(!Array.isArray(p)||p.length!==2||!p.every(Number.isInteger)||p[0]<0||p[0]>360||p[1]<0||p[1]>spec.height)throw new Error('Geometry')
      return p
    }
    for(const s of spec.shapes){
      switch(s.kind){
        case 'line':{
          const [x1,y1]=point(s.from),[x2,y2]=point(s.to),stroke=color(s.stroke)
          const line=svg('line',{x1,y1,x2,y2,stroke,'stroke-width':s.arrow?2.6:s.dash?1.5:2})
          if(s.dash)line.setAttribute('stroke-dasharray','4 4')
          root.append(line)
          if(s.arrow){
            const angle=Math.atan2(y2-y1,x2-x1)*180/Math.PI
            const length=Math.min(9,Math.hypot(x2-x1,y2-y1)*.45)
            root.append(svg('polygon',{points:'1,0 '+(-length)+','+(-length*.55)+' '+(-length)+','+length*.55,
              transform:'translate('+x2+' '+y2+') rotate('+angle+')',fill:stroke}))
          }
          break
        }
        case 'rect':{
          const [x,y]=point(s.at)
          point([x+s.width,y+s.height])
          root.append(svg('rect',{x,y,width:s.width,height:s.height,fill:color(s.fill),stroke:color(s.stroke)}))
          break
        }
        case 'circle':{
          const [cx,cy]=point(s.center)
          if(!Number.isInteger(s.radius)||s.radius<1||s.radius>180)throw new Error('Radius')
          root.append(svg('circle',{cx,cy,r:s.radius,fill:color(s.fill),stroke:color(s.stroke)}))
          break
        }
        case 'polygon':
          root.append(svg('polygon',{points:s.points.map(p=>point(p).join(',')).join(' '),
            fill:color(s.fill),stroke:color(s.stroke)}))
          break
        case 'text':{
          const [x,y]=point(s.at)
          const label=svg('text',{x,y,fill:color(s.fill),'text-anchor':'middle','dominant-baseline':'central',
            'font-size':s.size===16?16:14,'font-weight':s.size===16?600:500})
          label.textContent=s.label
          root.append(label)
          break
        }
        default:throw new Error('Unknown visual')
      }
    }
    const caption=document.createElement('figcaption')
    caption.textContent=spec.caption
    return [root,caption]
  }

  const original='original'
  const dom=(tag,css,text)=>{
    const el=document.createElement(tag)
    if(css)el.className=css
    if(text!=null)el.textContent=text
    return el
  }
  function button(key,title,click){
    const el=dom('button','',title)
    el.type='button'
    el.dataset.picture=key
    el.addEventListener('click',click)
    return el
  }
  // Rust owns every example, allowed transition, classroom fact and caption.
  // A malformed or unfamiliar exploration cannot disable the static picture.
  function example(turn){
    const e=turn?.exploration
    if(!e||e.version!==1||e.topic!==turn.diagram?.id||e.level!==turn.diagram.level||
       !Number.isSafeInteger(turn.explorationId)||turn.explorationId<1||
       typeof e.summary!=='string'||!Array.isArray(e.states)||e.states.length>20)return
    const ids=new Set()
    for(const s of e.states){
      if(!s||typeof s.summary!=='string'||typeof s.label!=='string'||ids.has(s.id))return
      ids.add(s.id)
    }
    if(e.topic==='triangle'&&e.states.length===6&&e.states.every(s=>
      [3,5,8].includes(s.x)&&[4,2].includes(s.h)&&[6,12].includes(s.area)&&s.id==='t'+s.x+'-'+s.h))return e
    if(e.topic==='binary-search'&&Array.isArray(e.numbers)&&e.numbers.length===7&&
       e.numbers.every((n,i)=>Number.isSafeInteger(n)&&n>=0&&n<=99&&(!i||n>e.numbers[i-1]))&&
       ids.has('b10-0')&&e.states.every(s=>
       Number.isSafeInteger(s.target)&&[0,1,2,3].includes(s.step)&&s.id==='b'+s.target+'-'+s.step&&
       (s.mid===null||Number.isInteger(s.mid)&&s.mid>=0&&s.mid<7)&&
       Number.isInteger(s.lo)&&Number.isInteger(s.hi)&&s.lo>=0&&s.lo<=s.hi&&s.hi<=7&&
       ['start','left','right','found','missing'].includes(s.result)))return e
    if(e.topic==='dissolve'&&!e.states.length)return e
  }
  function textAt(root,x,y,label,shade='ink',size=16){
    const el=svg('text',{x,y,'text-anchor':'middle','dominant-baseline':'central',
      'font-size':size,'font-weight':600,fill:color(shade)})
    el.textContent=label
    root.append(el)
  }
  function triangle(root,state){
    const x=24+state.x*32,y=152-state.h*32
    for(let i=0;i<=8;i++)root.append(svg('line',{x1:24+32*i,y1:24,x2:24+32*i,y2:152,stroke:ink.gray,opacity:.18}))
    for(let i=0;i<=4;i++)root.append(svg('line',{x1:24,y1:24+32*i,x2:280,y2:24+32*i,stroke:ink.gray,opacity:.18}))
    if(x>216)root.append(svg('line',{x1:216,x2:x+10,y1:152,y2:152,stroke:ink.gray,'stroke-dasharray':'4 3'}))
    root.append(svg('polygon',{points:'24,152 216,152 '+x+','+y,fill:ink.mint,'fill-opacity':.75,stroke:ink.teal,'stroke-width':2.5}))
    if(x!==120||y!==24)root.append(svg('polyline',{points:'24,152 120,24 216,152',fill:'none',stroke:ink.gray,'stroke-dasharray':'4 5'}))
    root.append(svg('line',{x1:x,x2:x,y1:y,y2:152,stroke:ink.blue,'stroke-width':2.4,'stroke-dasharray':'5 4'}),
      svg('polyline',{points:x+',142 '+(x-10)+',142 '+(x-10)+',152',stroke:ink.blue,fill:'none'}),
      svg('circle',{cx:x,cy:y,r:5,fill:ink.teal}),svg('circle',{cx:x,cy:152,r:3,fill:ink.blue}))
    textAt(root,120,171,'底 6 格','teal')
    textAt(root,319,(y+152)/2,'高 '+state.h+' 格','blue')
  }
  function search(root,state,numbers){
    numbers.forEach((value,i)=>{
      const x=8+i*50,keep=i>=state.lo&&i<state.hi,compared=state.mid===i
      const fill=compared?ink.sand:keep?ink.mint:ink.white
      const stroke=compared?ink.gold:keep?ink.teal:ink.gray
      root.append(svg('rect',{x,y:31,width:44,height:44,rx:6,fill,stroke,'stroke-width':compared?2.5:1}))
      textAt(root,x+22,53,value,compared?'gold':keep?'teal':'gray',20)
      if(compared)textAt(root,x+22,14,state.result==='found'?'命中':'比较','gold')
      if(keep)root.append(svg('circle',{cx:x+22,cy:86,r:3,fill:ink.teal}))
    })
    const note=state.result==='missing'?'已排除全部数字':state.result==='found'?'已找到目标':'有圆点的格子还在查找范围内'
    textAt(root,180,106,note,'teal',15)
  }
  function drawing(e,state){
    const geo=e.topic==='triangle'
    const root=svg('svg',{viewBox:geo?'0 12 360 172':'0 0 360 124',role:'img',
      'aria-label':state.summary,'stroke-linejoin':'round','stroke-linecap':'round','stroke-width':1.5})
    const title=dom('div','example-heading')
    const name=dom('span','',geo?'另举一例':'另举一例 · 找 '+state.target)
    if(geo&&(state.x!==3||state.h!==4))name.append(dom('span','outline-key','原轮廓'))
    title.append(name,
      dom('strong','',geo?'面积 '+state.area+' 平方格':state.step?'已比较 '+state.step+' 次':'尚未比较'))
    if(geo)triangle(root,state)
    else search(root,state,e.numbers)
    const caption=dom('figcaption','',state.label)
    return [title,root,caption]
  }
  // The selected example only affects this answer. Never send an action
  // when a student changes the picture or steps backwards through a search.
  function controls(e,state,change){
    const box=dom('div','example-controls')
    function group(label,options){
      const row=dom('div','example-row')
      row.setAttribute('role','group')
      row.setAttribute('aria-label',label)
      row.append(dom('span','',label))
      for(const [key,text,next] of options){
        if(!next)continue
        const el=button(key,text,()=>change(next,key))
        el.setAttribute('aria-pressed',String(state.id===next.id))
        row.append(el)
      }
      box.append(row)
    }
    if(e.topic==='triangle'){
      group('顶点',[[3,'居中'],[5,'向右'],[8,'移到外侧']].map(([x,label])=>
        ['x'+x,label,e.states.find(s=>s.x===x&&s.h===state.h)]))
      group('高度',[4,2].map(h=>['h'+h,h===4?'原高 4 格':'减半到 2 格',e.states.find(s=>s.h===h&&s.x===state.x)]))
    }else{
      const goals=e.states.filter(s=>!s.step)
      group('目标',goals.map(s=>['goal'+s.target,s.target,state.target===s.target?state:s]))
      const steps=dom('div','example-row')
      for(const [key,text,delta] of [['prev','上一步',-1],['next','下一步',1]]){
        const next=e.states.find(s=>s.target===state.target&&s.step===state.step+delta)
        const el=button(key,text,()=>change(next,key))
        el.disabled=!next
        steps.append(el)
      }
      box.append(steps)
    }
    return box
  }

  function refresh(scope=document){
    for(const el of scope.querySelectorAll('[data-picture=quote]')){
      const panel=el.closest('.lesson-picture')
      const same=figureQuote&&figureQuote.source===Number(panel.dataset.source)&&figureQuote.state===panel.dataset.state
      el.textContent=same?'已引用':figureQuote?'更新引用':panel.dataset.state===original?'引用这张图':'带着这一步问'
      el.disabled=!!same||!!waiting||forking
    }
  }
  // Bounded local view state. The host clears it via readingRevision on
  // profile changes, deletion, corrections, and new conversations.
  let overrides=[],mode
  function reset(){overrides=[]}
  function attach(answer,spec,preference,choices,turn){
    if(!answer||!spec||spec.version!==1||spec.width!==360||!Number.isInteger(spec.height)||
       spec.height<140||spec.height>360||!['manual','auto'].includes(preference)||
       !Array.isArray(spec.shapes)||!spec.shapes.length||spec.shapes.length>160)return
    const e=example(turn),source=turn?.explorationId,number=turn?.number
    let saved=choices?.get(number)
    if(!saved||saved.source!==source)saved={source,open:preference==='auto',id:original}
    choices?.set(number,saved)
    const panel=dom('details','lesson-picture'),label=dom('summary')
    panel.dataset.topic=spec.id
    panel.dataset.level=spec.level
    if(e)panel.dataset.source=source
    const title=dom('span','',spec.title),action=dom('span')
    label.append(title,action)
    panel.append(label)
    panel.open=saved.open
    const jump=button('show','看图解',()=>{
      panel.open=saved.open=true
      paint()
      readAt(panel,4)
      label.focus({preventScroll:true})
    })
    if(turn)answer.previousElementSibling.querySelector('.flag').after(jump)
    const figure=dom('figure')
    const actions=dom('div','picture-tools')
    const initial=e?.states.find(s=>s.id===(e.topic==='triangle'?'t3-4':'b10-0'))
    function change(next,key){
      saved.id=next?.id??original
      draw()
      refresh(panel)
      // When switching views start at the visible heading. During local
      // adjustments keep keyboard focus on the same control when possible.
      if(!key){
        readAt(panel,4)
        label.focus({preventScroll:true})
      }else{
        const target=panel.querySelector('[data-picture="'+key+'"]:not(:disabled)')??
          panel.querySelector('[data-picture="'+(key==='next'?'prev':'next')+'"]:not(:disabled)')??label
        target.focus({preventScroll:true})
        target.scrollIntoView({block:'nearest'})
      }
      followScroll()
    }
    function draw(){
      const state=e?.states.find(s=>s.id===saved.id)
      title.textContent=state?(e.topic==='triangle'?'顶点挪了，面积变了吗？':'一步步缩小查找范围'):spec.title
      panel.dataset.state=state?.id??original
      actions.replaceChildren()
      panel.querySelector('.example-controls')?.remove()
      if(state){
        figure.replaceChildren(...drawing(e,state))
        figure.after(controls(e,state,change))
        actions.append(button('original','回到原图',()=>change(null)),
          button('reset','还原',()=>change(initial,'reset')))
      }else{
        figure.replaceChildren(...render(spec))
        if(initial)actions.append(button('explore',e.topic==='triangle'?'试试移动顶点':'试试逐步查找',()=>change(initial)))
      }
      if(e)actions.append(button('quote','',()=>setFigureQuote({
        source,state:state?.id??original,summary:state?.summary??e.summary
      })))
      if(turn)actions.append(button('text','回正文',()=>{
        const row=answer.closest('.turn')
        readAt(row)
        row.querySelector('h2').focus({preventScroll:true})
      }))
    }
    function paint(){
      action.textContent=panel.open?'收起图解':'看看示意图'
      jump.setAttribute('aria-expanded',String(panel.open))
      if(panel.open&&!figure.parentNode){
        try{
          panel.append(figure)
          if(turn){
            figure.setAttribute('aria-live','polite')
            panel.append(actions)
          }
          draw()
          refresh(panel)
        }catch{panel.remove();jump.remove()}
      }
    }
    answer.after(panel)
    paint()
    panel.addEventListener('toggle',()=>{
      if(!panel.isConnected)return
      saved.open=panel.open
      paint()
      if(turn)followScroll()
    })
  }
  function review(answer,reference,turn,saved){
    if(!turn||!reference||!saved)return
    const e=example(turn)
    const state=e?.states.find(s=>s.id===reference.state)
    if(!e||!state&&reference.state!==original)return
    const row=dom('div','picture-reference'),box=dom('div','review-picture')
    box.dataset.state=reference.state
    const show=button('review','',()=>{
      saved.review=!saved.review
      paint()
      if(saved.review)readAt(row,4)
      else followScroll()
    })
    function paint(){
      box.hidden=!saved.review
      show.textContent=saved.review?'收起回看':'回看这一步'
      show.setAttribute('aria-expanded',String(!!saved.review))
      if(saved.review&&!box.firstChild){
        try{
          const figure=dom('figure')
          figure.append(...(state?drawing(e,state):render(turn.diagram)))
          box.append(figure)
        }catch{box.remove();show.remove()}
      }
    }
    row.append(dom('span','',reference.summary),show)
    answer.before(row,box)
    paint()
  }
  function thread(v){
    if(mode!==v.pictures){reset();mode=v.pictures}
    if(!v.profile||!v.turns)return
    overrides.length=v.depth+1
    const choices=overrides[v.depth]??=new Map()
    for(const n of choices.keys())if(!v.turns.some(t=>t.number===n))choices.delete(n)
    if(v.page!=='ask'||mode==='off')return
    const answers=document.querySelectorAll('#stream > .turn .answer')
    v.turns.forEach((t,i)=>{
      const answer=answers[i]
      attach(answer,t.diagram,mode,choices,t)
      if(t.reference&&answer){
        const saved=choices.get(t.number)??{}
        choices.set(t.number,saved)
        review(answer,t.reference,v.turns.find(row=>row.explorationId===t.reference.source),saved)
      }
    })
  }
  return {thread,reset,attach,refresh}
})()
