#!/usr/bin/env python3
"""CI-only synthetic finance UI regression; no real backend or user profile."""
from __future__ import annotations
import argparse, html, http.server, json, os, re, shutil, struct, subprocess, tempfile, threading, zlib, binascii
from pathlib import Path
from urllib.parse import urlsplit
MOCK=r'''<script>
const captureTheme = new URLSearchParams(location.search).get('theme');
if(captureTheme === 'light' || captureTheme === 'dark') localStorage.setItem('theme',captureTheme);
const scenario = new URLSearchParams(location.search).get('s') || 'base';
const role = scenario==='partner' ? 'partner' : 'owner';
const mkGoal=(id,name,target,months,saved,isSecret=false)=>({id,name,target,months,saved,isSecret});
const basePlan={
  incomes:{tAdv:30000,lAdv:10000,extraAdv:5000,tSal:50000,lSal:10000,extraSal:5000},
  fixed:{comm:10000,rent:20000},creditCard:{amount:5000,phase:'salary',isPaid:true},
  distPct:{groc:55,wants:20,unplan:10,save:15},
  goals:[mkGoal('g1','QA public goal',12000,12,0),mkGoal('g2','QA saved goal',30000,10,18000)],
  groceries:[{id:'p1',name:'QA done groceries',amount:25000,done:true},{id:'p2',name:'QA pending groceries',amount:1000,done:false}],
  wants:[{id:'w1',name:'QA done want',amount:1000,done:true}],
  unplanned:[{id:'u1',name:'QA done unexpected',amount:9000,done:true},{id:'u2',name:'QA pending unexpected',amount:500,done:false},{id:'u3',name:'QA legacy unexpected',amount:200}],
  memos:'',groceryTags:[],wantsTags:[]
};
if(scenario==='deficit') Object.assign(basePlan,{incomes:{tAdv:1,lAdv:0,tSal:50000,lSal:0},fixed:{comm:200,rent:0},creditCard:{amount:0,phase:'salary',isPaid:false},goals:[],distPct:{groc:60,wants:20,unplan:10,save:15}});
if(scenario==='zero') Object.assign(basePlan,{incomes:{tAdv:0,tSal:0,lAdv:0,lSal:0},fixed:{comm:10,rent:20},creditCard:{amount:0,phase:'salary',isPaid:false},goals:[]});
if(scenario==='many'||scenario==='partner') basePlan.goals=Array.from({length:12},(_,i)=>mkGoal('qa-many-'+i,i===11?'QA_PRIVATE_SENTINEL':i===10?'QA_LONG_LABEL_'+('ОченьДлиннаяЦель'.repeat(12)):'QA goal '+i,12000,12,i===0?15000:0,i===11));
if(scenario==='single') basePlan.goals=[mkGoal('single','QA one goal',0,0,0)];
if(/^count(0|1|2|3|5|10)$/.test(scenario)) basePlan.goals=Array.from({length:Number(scenario.slice(5))},(_,i)=>mkGoal('count-'+i,'QA goal '+(i+1),12000,12,i*100));
if(scenario==='long-title') basePlan.goals=[mkGoal('title','QA_LONG_LABEL_'+('ОченьДлиннаяЦель'.repeat(12)),12000,12,1000)];
if(scenario==='long-amount') basePlan.goals=[mkGoal('amount','QA amount',9876543210123,12,1234567890123)];
if(scenario==='percent-overflow') {
 basePlan.goals=[mkGoal('percent','QA percent',12000,12,999999999)];
 basePlan.distPct={groc:100,wants:0,unplan:0,save:0};
 basePlan.groceries=[{id:'extreme',name:'QA ratio overflow',amount:1234567890123,done:true}];
}
if(scenario==='unpaid') basePlan.creditCard.isPaid=false;
window.__qa={written:[],calls:[],refs:[],original:JSON.parse(JSON.stringify(basePlan)),failCount:0};
let stored=structuredClone(basePlan);
window.__TAURI_INTERNALS__={invoke:async(cmd,args={})=>{
  const q=window.__qa; q.calls.push(cmd);
  switch(cmd){
    case 'profile_status':return {exists:true,user:{id:1,username:role,name:'QA'}};
    case 'read_plan': {const copy=structuredClone(stored);q.refs.push(copy);return copy;}
    case 'read_stats':return [];
    case 'sync_settings':return {config:null,role,pending:0,conflicts:0};
    case 'check_update':return null;
    case 'write_plan':
      q.written.push(structuredClone(args));
      await new Promise(r=>setTimeout(r,350));
      if(scenario==='save-error'&&q.failCount++===0) throw new Error('QA synthetic failure');
      stored=structuredClone(args.next);return {state:structuredClone(stored),conflicts:0};
    default:throw new Error('Unexpected mocked native command: '+cmd);
  }
}};
</script>'''
CAPTURE=r'''<!doctype html><meta charset="utf-8"><style>html,body{margin:0;padding:0;overflow:hidden;background:#fff}iframe{display:block;border:0}</style><pre id="capture-status" hidden>pending</pre><script>
(async()=>{
 const qs=new URLSearchParams(location.search),width=+qs.get('w'),height=+qs.get('h'),theme=qs.get('theme'),scenario=qs.get('s'),goalsOnly=qs.get('goals')==='1';
 const status=document.querySelector('#capture-status'), frame=document.createElement('iframe');
 frame.style.width=width+'px';frame.style.height=height+'px';frame.src='/app?s='+scenario+'&theme='+theme;document.body.appendChild(frame);
 const pause=ms=>new Promise(r=>setTimeout(r,ms));
 try{
  for(let i=0;i<150&&!frame.contentDocument?.querySelector('[data-testid="fund-card-reserve"]');i++)await pause(50);
  const d=frame.contentDocument,w=frame.contentWindow;await d.fonts.ready;await pause(400);
  const cards=[...d.querySelectorAll('[data-testid="goal-card"]')],grid=d.querySelector('[data-testid="goal-grid"]');
  if(goalsOnly&&grid){const sticky=d.querySelector('header');const top=sticky?sticky.getBoundingClientRect().bottom+24:120;w.scrollTo(0,grid.getBoundingClientRect().top+w.scrollY-top);await pause(300);}
  const rect=el=>{const r=el.getBoundingClientRect();return {top:r.top,bottom:r.bottom,width:r.width};};
  const data={width:w.innerWidth,height:w.innerHeight,dark:d.documentElement.classList.contains('dark'),funds:d.querySelectorAll('[data-testid^="fund-card-"]').length,goals:cards.length,goalRects:cards.map(rect),scrollY:w.scrollY,readOnly:w.__qa.written.length===0};
  // Verify the actual rendered primary controls in both themes, not just tokens.
  const rgb=color=>color.match(/[\d.]+/g).slice(0,3).map(Number);
  const lum=color=>rgb(color).map(x=>{x/=255;return x<=.04045?x/12.92:((x+.055)/1.055)**2.4}).reduce((a,v,i)=>a+v*[.2126,.7152,.0722][i],0);
  const contrast=(a,b)=>{const x=lum(a),y=lum(b);return (Math.max(x,y)+.05)/(Math.min(x,y)+.05);};
  const probe=d.createElement('span');probe.style.color='hsl(356 59% 35%)';d.body.appendChild(probe);
  const burgundy=w.getComputedStyle(probe).color;probe.remove();
  const solids=[...d.querySelectorAll('.bg-primary.text-primary-foreground')].filter(el=>el.getBoundingClientRect().width>0);
  data.primaryControls=solids.length;
  data.primaryFillExact=solids.every(el=>w.getComputedStyle(el).backgroundColor===burgundy);
  data.primaryTextContrast=Math.min(...solids.map(el=>{const style=w.getComputedStyle(el);return contrast(style.color,style.backgroundColor);}));
  status.textContent=JSON.stringify(data);
 }catch(e){status.textContent=JSON.stringify({error:String(e)})}
})();
</script>'''

def png_crop(src:Path,dst:Path,width:int,height:int):
 """Exact CSS viewport crop of actual Chrome screenshot; no rendering changes."""
 data=src.read_bytes();assert data[:8]==b'\x89PNG\r\n\x1a\n';offset=8;chunks=[];header=None
 while offset<len(data):
  length=struct.unpack_from('>I',data,offset)[0];kind=data[offset+4:offset+8];payload=data[offset+8:offset+8+length];offset+=12+length
  if kind==b'IHDR':header=struct.unpack('>IIBBBBB',payload)
  if kind==b'IDAT':chunks.append(payload)
  if kind==b'IEND':break
 ow,oh,depth,ctype,compression,filter_,interlace=header
 assert ow>=width and oh>=height and depth==8 and ctype in (2,6) and (compression,filter_,interlace)==(0,0,0),(header,width,height)
 bpp=3 if ctype==2 else 4;stride=ow*bpp
 unpacked=zlib.decompress(b''.join(chunks));assert len(unpacked)==oh*(stride+1)
 out=bytearray();prev=bytearray(stride); pos=0
 for y in range(height):
  mode=unpacked[pos];row=bytearray(unpacked[pos+1:pos+stride+1]);pos+=stride+1
  for x in range(stride):
   a=row[x-bpp] if x>=bpp else 0;b=prev[x];c=prev[x-bpp] if x>=bpp else 0
   if mode==1:v=a
   elif mode==2:v=b
   elif mode==3:v=(a+b)//2
   elif mode==4:
    p=a+b-c;pa,pb,pc=abs(p-a),abs(p-b),abs(p-c)
    v=a if pa<=pb and pa<=pc else b if pb<=pc else c
   else:assert mode==0;v=0
   row[x]=(row[x]+v)&255
  out.extend(b'\x00');out.extend(row[:width*bpp]);prev=row
 def chunk(kind,payload):return struct.pack('>I',len(payload))+kind+payload+struct.pack('>I',binascii.crc32(kind+payload)&0xffffffff)
 dst.write_bytes(b'\x89PNG\r\n\x1a\n'+chunk(b'IHDR',struct.pack('>IIBBBBB',width,height,8,ctype,0,0,0))+chunk(b'IDAT',zlib.compress(out))+chunk(b'IEND',b''))
 assert dst.stat().st_size>4096

def capture(chrome,server,temp,path:Path):
 path=path.resolve();path.mkdir(parents=True,exist_ok=True)
 cases=[('mobile-light','base','light',390,850,False),('mobile-dark','base','dark',390,850,False),('desktop-light','base','light',1180,900,False),('desktop-dark','base','dark',1180,900,False),('many-goals-mobile-crop','many','light',390,1000,True),('many-goals-desktop','many','dark',1180,2000,True)]
 report=[]
 for name,s,theme,w,h,goals in cases:
  url=f"http://127.0.0.1:{server.server_address[1]}/capture?s={s}&theme={theme}&w={w}&h={h}&goals={int(goals)}"
  base=[chrome,'--headless','--disable-gpu','--no-first-run','--disable-default-apps','--disable-sync','--disable-background-networking','--force-device-scale-factor=1','--force-prefers-reduced-motion=reduce',f'--window-size={max(500,w)+40},{h+180}','--virtual-time-budget=7000']
  probe=subprocess.run(base+[f'--user-data-dir={Path(temp)/(name+"-check")}','--dump-dom',url],capture_output=True,timeout=100)
  assert probe.returncode==0
  match=re.search(r'<pre id="capture-status" hidden="">(.*?)</pre>',probe.stdout.decode('utf-8',errors='replace'),re.S)
  if not match:match=re.search(r'<pre id="capture-status"[^>]*>(.*?)</pre>',probe.stdout.decode('utf-8',errors='replace'),re.S)
  assert match and match.group(1)!='pending',name
  status=json.loads(html.unescape(match.group(1)));print('[CAPTURE DOM]',name,json.dumps(status),flush=True)
  assert status['width']==w and status['height']==h and status['dark']==(theme=='dark') and status['funds']==4 and status['goals']==(12 if s=='many' else 2) and status['readOnly']
  assert status['primaryControls']>0 and status['primaryFillExact'] and status['primaryTextContrast']>=4.5,status
  if name=='many-goals-desktop':assert all(0<=r['top']<r['bottom']<=h for r in status['goalRects']),status
  if name=='many-goals-mobile-crop':assert status['scrollY']>0 and any(0<=r['top']<r['bottom']<=h for r in status['goalRects'])
  raw=Path(temp)/(name+'.png');image=path/(name+'.png')
  result=subprocess.run(base+[f'--user-data-dir={Path(temp)/(name+"-shot")}',f'--screenshot={raw}',url],capture_output=True,timeout=100)
  assert result.returncode==0 and raw.is_file(),name
  png_crop(raw,image,w,h)
  report.append({'file':image.name,'width':w,'height':h,'theme':theme,'scenario':s,'goal_count':status['goals'],'cropped_viewport':name=='many-goals-mobile-crop','source':'actual mounted synthetic app in isolated hosted Chromium'})
 (path/'capture-report.json').write_text(json.dumps(report,indent=2)+'\n')

def main():
 p=argparse.ArgumentParser(description=__doc__);p.add_argument('--dist',type=Path,default=Path('dist'));p.add_argument('--capture-dir',type=Path);a=p.parse_args()
 root=a.dist.resolve();source=(root/'index.html').read_text('utf-8');assert '</head>' in source
 page=source.replace('</head>',MOCK+'</head>').encode()
 fixture=Path(__file__).with_name('ui-finance.html').read_bytes()
 chrome=os.getenv('FINANSES_TEST_CHROME') or next((v for n in ('google-chrome','google-chrome-stable','chromium','chromium-browser','chrome') if (v:=shutil.which(n))),None)
 assert chrome,'Hosted Chrome missing'
 class Handler(http.server.SimpleHTTPRequestHandler):
  def __init__(self,*args,**kwargs):super().__init__(*args,directory=str(root),**kwargs)
  def do_GET(self):
   path=urlsplit(self.path).path
   if path not in ('/fixture','/app','/capture'):return super().do_GET()
   content=fixture if path=='/fixture' else CAPTURE.encode() if path=='/capture' else page
   self.send_response(200);self.send_header('Content-Type','text/html; charset=utf-8');self.send_header('Cache-Control','no-store');self.send_header('Content-Length',str(len(content)));self.end_headers();self.wfile.write(content)
  def log_message(self,*_):pass
 failed=0
 with http.server.ThreadingHTTPServer(('127.0.0.1',0),Handler) as server,tempfile.TemporaryDirectory(prefix='finance-ci-mock-') as tmp:
  thread=threading.Thread(target=server.serve_forever);thread.start()
  try:
   for reduced in (False,True):
    args=[chrome,'--headless','--disable-gpu','--no-first-run','--disable-default-apps','--disable-sync','--disable-background-networking',f'--user-data-dir={Path(tmp)/str(reduced)}','--virtual-time-budget=55000','--dump-dom']
    if reduced:args.append('--force-prefers-reduced-motion=reduce')
    args.append(f'http://127.0.0.1:{server.server_address[1]}/fixture')
    r=subprocess.run(args,capture_output=True,timeout=180)
    if r.returncode:raise RuntimeError('Chrome failed: '+r.stderr.decode(errors='replace')[-1000:])
    match=re.search(r'<pre id="result">(.*?)</pre>',r.stdout.decode('utf-8',errors='replace'),re.S);assert match and match.group(1)!='pending','Fixture timed out'
    result=json.loads(html.unescape(match.group(1))); assert result['reduced']==reduced and result['checks']
    for c in result['checks']:
     passed=c['pass'] is True; failed+=not passed;print(f"{'PASS' if passed else 'FAIL'} motion={'reduced' if reduced else 'normal'}: {c['name']} {c.get('detail','')}",flush=True)
   if failed==0 and a.capture_dir:capture(chrome,server,tmp,a.capture_dir)
  finally:server.shutdown();thread.join()
 return int(failed>0)
if __name__=='__main__':raise SystemExit(main())

