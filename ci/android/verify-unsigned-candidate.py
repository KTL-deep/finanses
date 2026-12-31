import hashlib,json,os,pathlib,re,struct,sys,zipfile
out=pathlib.Path(sys.argv[1]); manifest=pathlib.Path(sys.argv[2]).read_text()
version=os.environ['EXPECTED_VERSION']; major,minor,patch=map(int,version.split('.'))
version_code=major*1000000+minor*1000+patch
apk=out/f'Finanses-Android-{version}-UNSIGNED.apk'
data=apk.read_bytes()
# Detect v2/v3 signing block without relying solely on negative apksigner exit.
eocd=data.rfind(b'PK\x05\x06')
assert eocd>=0 and eocd+22<=len(data)
central=struct.unpack_from('<I',data,eocd+16)[0]
assert data[central:central+4]==b'PK\x01\x02'
assert data[central-16:central]!=b'APK Sig Block 42'
with zipfile.ZipFile(apk) as z:
 names=z.namelist(); assert len(names)==len(set(names)); assert z.testzip() is None
 assert not any(re.match(r'META-INF/.*\.(RSA|DSA|EC|SF)$',n,re.I) for n in names)
 abis={n.split('/')[1] for n in names if re.match(r'^lib/[^/]+/[^/]+\.so$',n)}
 assert abis=={'arm64-v8a','x86_64'}, abis
badging=(out/'badging.txt').read_text()
package=re.search(r"^package: name='([^']+)' versionCode='([^']+)' versionName='([^']+)'",badging,re.M)
assert package and package.groups()==('com.familyfinance.local',str(version_code),version)
assert 'application-debuggable' not in badging
assert re.search(r'android:usesCleartextTraffic\([^\n]*\)=\(type 0x12\)0x0(?:\s|$)',manifest)
report={'source_sha':os.environ['EXPECTED_SOURCE_SHA'],'version':version,'version_code':version_code,'package':'com.familyfinance.local','architectures':sorted(abis),'name':apk.name,'bytes':len(data),'sha256':hashlib.sha256(data).hexdigest(),'alignment':'zipalign -c -P 16 4 verified by wrapper','signing':'UNSIGNED — must sign locally using existing production release key, never install/publish as-is','source_transform':'release signingConfig = null, disposable archive only'}
(out/'candidate.json').write_text(json.dumps(report,indent=2)+'\n')
print(json.dumps(report,indent=2))

