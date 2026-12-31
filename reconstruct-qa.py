import os,sys,pathlib,json,base64,re,hashlib,subprocess
R='KTL-deep/finanses'; plan=json.load(open('qa-plan.json')); n=sys.argv[1]
assert os.environ['GITHUB_REPOSITORY']==R and os.environ['GITHUB_REF']=='refs/heads/release/2.0.1-assets'
assert set(plan)=={'Finanses-Android-2.0.1.apk','Finanses-Setup-2.0.1-x64.exe'} and n in plan
p=pathlib.Path(sys.argv[2]).resolve(); temp=pathlib.Path(os.environ['RUNNER_TEMP']).resolve()
assert p.is_relative_to(temp);p.parent.mkdir(parents=True,exist_ok=True)
s=plan[n];assert re.fullmatch('[a-f0-9]{64}',s['sha256']) and 0<s['bytes']<100_000_000
with p.open('wb') as f:
 for h in s['blobs']:
  assert re.fullmatch('[a-f0-9]{40}',h)
  b=json.loads(subprocess.check_output(['gh','api','repos/'+R+'/git/blobs/'+h]))
  data=base64.b64decode(''.join(b['content'].split()),validate=True)
  assert b['sha']==h and b['encoding']=='base64' and len(data)==b['size'] and hashlib.sha1(b'blob '+str(len(data)).encode()+b'\0'+data).hexdigest()==h
  f.write(data)
assert p.stat().st_size==s['bytes'] and hashlib.sha256(p.read_bytes()).hexdigest()==s['sha256']
print(s['sha256'])
