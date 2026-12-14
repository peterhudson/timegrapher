const {chromium}=require('playwright'), assert=require('node:assert/strict');
(async()=>{
const browser=await chromium.launch({executablePath:process.env.CHROMIUM,headless:true,args:['--disable-dev-shm-usage','--disable-gpu']});
try{
const page=await browser.newPage({viewport:{width:1270,height:850}});
const problems=[],frames=[];
page.on('console',m=>{if(m.type()==='error')problems.push(m.text())});
page.on('pageerror',e=>problems.push(String(e)));
const start=Date.now();
await page.setContent(require('fs').readFileSync(process.argv[2],'utf8'));
const settle=async()=>page.waitForFunction(()=>document.querySelector('#cv').dataset.rendered==='Rotation '+document.querySelector('#ro').textContent+' · Tilt '+document.querySelector('#to').textContent,null,{timeout:7000});
await settle();
console.log('First paint',Date.now()-start);

const disabled=()=>page.locator('#match').isDisabled();
assert.ok(await disabled());
assert.deepEqual(await page.evaluate(()=>WebAssembly.Module.exports(mod).map(x=>x.name).filter(n=>!['__heap_base','__data_end','memory'].includes(n))),['quick']);
assert.equal(await page.locator('#cv').getAttribute('data-mode'),'start');
await page.locator('#zero').check();await page.locator('#joints').check();
assert.ok(await disabled());await page.locator('#lead').check();assert.ok(!await disabled());
await page.locator('#different').click();assert.ok(await disabled());
assert.equal(await page.locator('#status').getAttribute('data-state'),'stop');
for(const key of ['zero','joints','lead']){assert.ok(!await page.locator('#'+key).isChecked());await page.locator('#'+key).check()}
const pixels=()=>page.evaluate(()=>$('cv').toDataURL().slice(-5000));
await page.waitForTimeout(800);const initial=await pixels();
const bounds=await page.locator('#cv').boundingBox();
await page.mouse.move(bounds.x+160,bounds.y+140);await page.mouse.down();await page.mouse.move(bounds.x+260,bounds.y+210,{steps:8});await page.mouse.up();await page.waitForTimeout(800);
assert.notEqual(await pixels(),initial);assert.ok(!await disabled());
await page.locator('#aux').uncheck();await page.locator('#match').click();
assert.equal(await page.locator('#status').getAttribute('data-state'),'done');
await page.locator('#explore').click();await settle();
assert.equal(await page.locator('#cv').getAttribute('data-mode'),'preview');
assert.ok(await disabled());assert.ok(!await page.locator('#lead').isChecked());
console.log('Start check, visual change, mismatch, orbit, completion and invalidation passed');
for(const n of [6,10,8,12,16]){
 await page.locator('[data-list="'+n+'"]').click();
 const data=await page.locator('#stops button').allTextContents();
 assert.equal(data.length,n);
 console.log(n,data.join(' '));
 for(let i=0;i<n;i++){
  const begin=Date.now();
  await page.locator('#stops button').nth(i).click();
  await settle();
  frames.push(Date.now()-begin);
  const [r,t,code]=await page.evaluate(()=>[+$('r').value,+$('t').value,$('step').textContent]);
  assert.equal(await page.locator('#rule').getAttribute('data-level'),'standard');
  assert.ok(Math.abs(r)<=180&&Math.abs(t)<=90);assert.equal(code,(i+1)+' of '+n);
  if(n<=10&&n!==8&&i<2){assert.equal(r,90);assert.equal(t,i===0?90:-90)}
  else{
    const k=(n===6||n===10)?2:0;
    const raw=90+(i-k)*360/(n-k);assert.equal(r,raw>180?raw-360:raw);assert.equal(t,0)
  }

 }
 await page.locator('#next').click();await settle();assert.equal(await page.locator('#step').innerText(),'1 of '+n);
 await page.locator('#prev').click();await settle();assert.equal(await page.locator('#step').innerText(),n+' of '+n);
}
console.log('Clicks including browser overhead',frames.length,frames.sort((a,b)=>a-b)[26],Math.max(...frames));
const showContact=async(selector,r,t)=>{
 await page.locator(selector).click();await settle();
 assert.deepEqual(await page.evaluate(()=>[+$('r').value,+$('t').value,$('rule').dataset.level]),[r,t,'risk']);
};
await page.locator('#observations summary').click();
await showContact('#topSample',-30,100);await showContact('#bottomSample',30,-100);
const cases=await page.evaluate(()=>{
 const levels=[];
 function set(key,value){$(key).value=value;$(key).dispatchEvent(new Event('input'))}
 for(const sign of [1,-1]){
  for(const [t,r] of [[90,-30],[90.5,-50],[100,-10],[95,-30],[100,-50.5],[100,-9.5],[100,30],[100,200],[100,-200]]){
   set('t',sign*t);set('r',sign*r);
   levels.push($('rule').dataset.level);
  }
 }
 set('tube',30);levels.push($('rule').dataset.level);
 set('tube',0);set('crad',30);levels.push($('rule').dataset.level);
 set('crad',0);set('t',0);set('r',0);
 return levels;
});
const expected=['standard','risk','risk','risk','outside','outside','outside','outside','outside'];
assert.deepEqual(cases,[...expected,...expected,'custom','custom']);
console.log('Both contact examples and 20 boundary, sign and joint cases passed');
await page.locator('#observations summary').click();await settle();
await page.locator('#back').click();await page.locator('#plus').click();
await page.evaluate(()=>{for(let i=-100;i<=100;i++){$('r').value=i;$('r').dispatchEvent(new Event('input'))}});
await settle();assert.equal(await page.locator('#r').inputValue(),'100');
const updates=await page.evaluate(async()=>{
 let count=0; const o=new MutationObserver(()=>count++);
 o.observe($('cv'),{attributes:true,attributeFilter:['data-rendered']});
 for(let i=0;i<96;i++){
   $('r').value=i;$('r').dispatchEvent(new Event('input'));
   await new Promise(r=>setTimeout(r,14));
 }
 o.disconnect();return count;
});
console.log('Frames during drag',updates);assert.ok(updates>2);
await settle();await page.locator('#reset').click();await settle();
assert.ok(await disabled());
assert.equal(await page.locator('#cv').getAttribute('data-mode'),'start');
await page.setViewportSize({width:390,height:844});
await page.waitForTimeout(520);

assert.equal(await page.evaluate(()=>document.documentElement.scrollWidth),390);
await page.locator('#explore').click();await page.locator('[data-list="16"]').click();await settle();
assert.equal(await page.evaluate(()=>document.documentElement.scrollWidth),390);
console.log('Browser errors',problems);assert.deepEqual(problems,[]);
}finally{await browser.close()}
})().catch(e=>{console.error(e);process.exitCode=1})
