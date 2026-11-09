"""Disposable backup integration run; build the binary/UI first. Requires Docker.
MINIO_BINARY enables S3 tests; PLAYWRIGHT_MODULE enables browser tests.
All task databases/containers/processes are removed even on test failure.
"""
import os, pathlib, shutil, subprocess
here=pathlib.Path(__file__).resolve().parent
root=here.parents[1]
os.environ['METRIAL_TEST_REPO']=str(root)
work=pathlib.Path('/tmp/backups-e2e');work.mkdir(exist_ok=True);work.chmod(0o700)
for name in ['setup.py','run.py','test.py','verify-db.py','s3.py','browser.mjs','http_checks.py']:
 shutil.copyfile(here/name,work/name)
server=None
try:
 subprocess.run(['python3',str(work/'setup.py')],check=True)
 subprocess.run(['python3',str(work/'test.py')],check=True)
 subprocess.run(['python3',str(work/'verify-db.py')],check=True)
 if os.environ.get('MINIO_BINARY'):
  if pathlib.Path(os.environ['MINIO_BINARY']).resolve() != (work/'minio').resolve():shutil.copyfile(os.environ['MINIO_BINARY'],work/'minio')
  (work/'minio').chmod(0o700)
  subprocess.run(['python3',str(work/'s3.py')],check=True)
 if os.environ.get('PLAYWRIGHT_MODULE'):
  import json,time,urllib.request
  env=json.loads((work/'env.json').read_text());address='http://'+env['METRIAL_BIND']
  with (work/'server.log').open('w') as log:
   server=subprocess.Popen(['python3',str(work/'run.py'),'serve'],stdout=log,stderr=log)
   for _ in range(60):
    try:urllib.request.urlopen(address+'/');break
    except Exception:time.sleep(1)
   subprocess.run(['python3',str(work/'http_checks.py')],check=True)
   subprocess.run(['node',str(work/'browser.mjs')],check=True)
finally:
 if server:
  server.terminate()
  try:server.wait(timeout=10)
  except subprocess.TimeoutExpired:server.kill();server.wait()
 # These names are exclusive to this task; never stop shared containers.
 subprocess.run(['docker','rm','-f','mt-backups-minio','mt-backups-mariadb','mt-backups-postgres'],stdout=subprocess.DEVNULL,stderr=subprocess.DEVNULL)
 user=subprocess.check_output(['docker','exec','metrial-postgres','printenv','POSTGRES_USER'],text=True).strip()
 subprocess.run(['docker','exec','metrial-postgres','dropdb','--if-exists','-U',user,'metrial_backups'],check=True)
 for name in ['env.json','state.json','passwords.json']:(work/name).unlink(missing_ok=True)
