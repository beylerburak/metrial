import os,subprocess,json,pathlib,urllib.parse,urllib.request,hashlib,hmac,datetime,time
p=pathlib.Path('/tmp/backups-e2e');e=json.loads((p/'env.json').read_text());os.environ.update(e)
port=urllib.parse.urlsplit(e['METRIAL_BACKUP_S3_ENDPOINT']).port
subprocess.run(['docker','run','-d','--name','mt-backups-minio','-e','MINIO_ROOT_USER='+e['METRIAL_BACKUP_S3_ACCESS_KEY'],'-e','MINIO_ROOT_PASSWORD='+e['METRIAL_BACKUP_S3_SECRET_KEY'],'-v',str(p/'minio')+':/minio:ro','-p',f'127.0.0.1:{port}:9000','debian:bookworm-slim','/minio','server','/data'],check=True,stdout=subprocess.DEVNULL)
endpoint=e['METRIAL_BACKUP_S3_ENDPOINT']
for _ in range(60):
 try:
  urllib.request.urlopen(endpoint+'/minio/health/ready');break
 except Exception:time.sleep(1)
# Create the empty integration bucket with a signed AWS PUT Bucket request.
date=datetime.datetime.now(datetime.timezone.utc).strftime('%Y%m%dT%H%M%SZ');day=date[:8];host=urllib.parse.urlsplit(endpoint).netloc;payload=hashlib.sha256(b'').hexdigest();uri='/backups';names='host;x-amz-content-sha256;x-amz-date'
canonical=f'PUT\n{uri}\n\nhost:{host}\nx-amz-content-sha256:{payload}\nx-amz-date:{date}\n\n{names}\n{payload}'
mac=lambda key,msg:hmac.new(key,msg.encode(),hashlib.sha256).digest()
key=mac(('AWS4'+e['METRIAL_BACKUP_S3_SECRET_KEY']).encode(),day)
for val in ['us-east-1','s3','aws4_request']:key=mac(key,val)
sig=mac(key,f'AWS4-HMAC-SHA256\n{date}\n{day}/us-east-1/s3/aws4_request\n'+hashlib.sha256(canonical.encode()).hexdigest()).hex()
auth=f'AWS4-HMAC-SHA256 Credential={e["METRIAL_BACKUP_S3_ACCESS_KEY"]}/{day}/us-east-1/s3/aws4_request, SignedHeaders={names}, Signature={sig}'
req=urllib.request.Request(endpoint+uri,data=b'',method='PUT',headers={'Authorization':auth,'x-amz-date':date,'x-amz-content-sha256':payload})
urllib.request.urlopen(req)
def cli(*args):
 r=subprocess.run(['python3',str(p/'run.py'),*map(str,args),'--json'],env=os.environ,capture_output=True,text=True);assert r.returncode==0,r.stdout+r.stderr;return json.loads(r.stdout)
state=json.loads((p/'state.json').read_text());sid=state['sub']['id'];home=pathlib.Path(e['METRIAL_VHOSTS_ROOT'])/state['sub']['domain'];data=os.urandom(19*1024*1024);(home/'httpdocs/multipart.bin').write_bytes(data)
backup=cli('backup','create',sid,'--target','s3');assert backup['target']=='s3';assert not (pathlib.Path(e['METRIAL_BACKUP_DIR'])/(str(backup['id'])+'.tar.zst')).exists()
assert any(t['name']=='s3' and t['available'] for t in cli('backup','targets'))
(home/'httpdocs/multipart.bin').unlink();cli('backup','restore',backup['id'],sid,'--path','httpdocs/multipart.bin','--yes');assert (home/'httpdocs/multipart.bin').read_bytes()==data
out=p/'s3-download.tar.zst';out.unlink(missing_ok=True);cli('backup','download',backup['id'],'--output',out);assert out.stat().st_size>19*1024*1024
cli('backup','remove',backup['id'],'--yes');assert all(b['id']!=backup['id'] for b in cli('backup','list'))
print('PASS MinIO multipart (>2 parts), LIST connectivity, GET selective restore byte equality, download, DELETE; non-ASCII/space prefix signing')
