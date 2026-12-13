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
  const [r,t,range,code]=await page.evaluate(()=>[+$('r').value,+$('t').value,$('rule').dataset.range,$('step').textContent]);
  assert.equal(range,'2');assert.equal(code,(i+1)+' of '+n);
  if(n<=10&&n!==8&&i<2){assert.equal(r,90);assert.equal(t,i===0?90:-90)}
  else{
    const k=(n===6||n===10)?2:0;
    const raw=90+(i-k)*360/(n-k);assert.equal(r,raw>210?raw-360:raw);assert.equal(t,0)
  }
  if((n===16&&r===202.5)||(n===12&&r===210)){

   await page.locator('#alt').click();await settle();
   assert.equal(await page.locator('#rule').getAttribute('data-range'),'0');
   assert.equal(await page.locator('#r').inputValue(),String(r-360));
   await page.locator('#alt').click();await settle();
  }
 }
 await page.locator('#next').click();await settle();assert.equal(await page.locator('#step').innerText(),'1 of '+n);
 await page.locator('#prev').click();await settle();assert.equal(await page.locator('#step').innerText(),n+' of '+n);
}
console.log('Clicks including browser overhead',frames.length,frames.sort((a,b)=>a-b)[26],Math.max(...frames));
await page.locator('#solve').click();await page.waitForTimeout(350);
assert.equal(await page.locator('#solve').innerText(),'Cancel solve');
await page.locator('#next').click();await settle();
assert.equal(await page.locator('#solve').innerText(),'Solve cables');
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
await page.setViewportSize({width:390,height:844});
await page.waitForTimeout(520);

assert.equal(await page.evaluate(()=>document.documentElement.scrollWidth),390);
console.log('Browser errors',problems);assert.deepEqual(problems,[]);
}finally{await browser.close()}
})().catch(e=>{console.error(e);process.exitCode=1})
