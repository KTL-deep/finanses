import os,pathlib,json,base64,re,hashlib,subprocess,tempfile,time
from urllib.request import Request,urlopen
R='KTL-deep/finanses'; V=os.environ['RELEASE_VERSION']; S=os.environ['SOURCE_SHA']; T='v'+V; P='repos/'+R
assert re.fullmatch(r'(0|[1-9]\d*)\.(0|[1-9]\d*)\.(0|[1-9]\d*)',V)
assert re.fullmatch('[a-f0-9]{40}',S) and V!='2.0.0'
assert os.environ['GITHUB_REPOSITORY']==R and os.environ['GITHUB_REF']=='refs/heads/release/'+V+'-assets'
W=f'Finanses-Setup-{V}-x64.exe'; A=f'Finanses-Android-{V}.apk'; Z=f'Finanses-Source-{V}.zip'; M='finanses-local-update.json'; C='SHA256SUMS.txt'; names={W,A,Z,M,C}
def run(*a):return subprocess.check_output(a)
def gh(*a):return run('gh',*a)
def api(path):return json.loads(gh('api',path))
def sha(b):return hashlib.sha256(b).hexdigest()
def valid(b,s):assert len(b)==s['bytes'] and sha(b)==s['sha256']
assert api(P+'/commits/'+S)['sha']==S
old_tag=api(P+'/git/ref/tags/v2.0.0')['object'];old_release=api(P+'/releases/tags/v2.0.0')
assert not old_release['draft'] and not old_release['prerelease']
keypath='src-tauri/src/update-public-key.txt'
key=base64.b64decode(run('git','show',S+':'+keypath).strip(),validate=True)
assert len(key)==32 and sha(key)=='b3b4f0acdc0e82f0663924acf5d34ccb5d1c240bd5318dbd2bed6ec881dde8e7'
assert key==base64.b64decode(run('git','show','v2.0.0:'+keypath).strip(),validate=True)
assert json.loads(run('git','show',S+':src-tauri/tauri.conf.json'))['version']==V
plan=json.load(open('release-plan.json'));assert set(plan)==names
with tempfile.TemporaryDirectory() as d:
 p=pathlib.Path(d)
 for n,s in plan.items():
  assert 0<s['bytes']<=100000000 and re.fullmatch('[a-f0-9]{64}',s['sha256']) and s['blobs']
  with (p/n).open('wb') as f:
   for h in s['blobs']:
    assert re.fullmatch('[a-f0-9]{40}',h); b=api(P+'/git/blobs/'+h);assert b['sha']==h and b['encoding']=='base64'
    data=base64.b64decode(''.join(b['content'].split()),validate=True);assert b['size']==len(data) and hashlib.sha1(b'blob '+str(len(data)).encode()+b'\0'+data).hexdigest()==h
    f.write(data)
  valid((p/n).read_bytes(),s)
 pairs=[line.split() for line in (p/C).read_text('utf-8-sig').splitlines() if line.strip()];assert len(pairs)==4 and {n:h for h,n in pairs}=={n:s['sha256'] for n,s in plan.items() if n!=C}
 m=json.loads((p/M).read_bytes());msg=base64.b64decode(m['data'],validate=True);sig=base64.b64decode(m['signature'],validate=True);assert len(sig)==64
 for n,b in [('pub.der',bytes.fromhex('302a300506032b6570032100')+key),('sig',sig),('msg',msg)]: (p/n).write_bytes(b)
 run('openssl','pkeyutl','-verify','-pubin','-inkey',str(p/'pub.der'),'-keyform','DER','-rawin','-in',str(p/'msg'),'-sigfile',str(p/'sig'))
 m=json.loads(msg);assert (m['version'],m['product'],m['channel'])==(V,'com.familyfinance.local','local-v1')
 arch={('windows','x86_64'):W,('android','aarch64'):A,('android','x86_64'):A}
 assert len(m['artifacts'])==3 and {(a['os'],a['arch']) for a in m['artifacts']}==set(arch)
 url='https://github.com/'+R+'/releases/download/'+T+'/'
 for a in m['artifacts']:
  n=arch[a['os'],a['arch']];assert a['url']==url+n and a['bytes']==plan[n]['bytes'] and a['sha256']==plan[n]['sha256']
 assert not run('git','ls-remote','--tags','origin','refs/tags/'+T).strip()
 # Draft only until every uploaded byte passes verification. No existing release overwrite.
 gh('release','create',T,'--repo',R,'--target',S,'--draft','--title','Finanses '+V,'--notes-file','release-notes.md',*[str(p/n) for n in sorted(names)])
 rel=json.loads(gh('release','view',T,'--repo',R,'--json','databaseId,isDraft,isPrerelease,targetCommitish'));assert rel['isDraft'] and not rel['isPrerelease'] and rel['targetCommitish']==S
 rid=str(rel['databaseId']);assets=api(P+'/releases/'+rid+'/assets');assert len(assets)==5 and {a['name'] for a in assets}==names
 for a in assets:
  n=a['name']; assert a['state']=='uploaded' and a['size']==plan[n]['bytes']
  valid(gh('api','-H','Accept: application/octet-stream',P+'/releases/assets/'+str(a['id'])),plan[n])
 gh('release','edit',T,'--repo',R,'--draft=false','--latest')
 assert api(P+'/git/ref/tags/'+T)['object']=={'sha':S,'type':'commit','url':'https://api.github.com/'+P+'/git/commits/'+S}
 live=api(P+'/releases/latest');assert live['tag_name']==T and not live['draft'] and not live['prerelease'] and str(live['id'])==rid
 assert api(P+'/git/ref/tags/v2.0.0')['object']==old_tag
 old_after=api(P+'/releases/tags/v2.0.0');assert old_after['id']==old_release['id'] and not old_after['draft'] and not old_after['prerelease']
 def asset_identity(a):return sorted((x['id'],x['name'],x['size'],x.get('digest'),x['state']) for x in a['assets'])
 assert asset_identity(old_after)==asset_identity(old_release)
 for n in sorted(names):
  for attempt in range(5):
   try:
    with urlopen(Request(url+n,headers={'User-Agent':'Finanses-release-verify'}),timeout=120) as q:valid(q.read(),plan[n])
    break
   except Exception:
    if attempt==4:raise
    time.sleep(3*(attempt+1))
 print('Verified',url+A,plan[A]['sha256'])


