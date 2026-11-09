import subprocess,pathlib,json,os,time,hashlib,hmac,urllib.request,urllib.parse
p=pathlib.Path('/tmp/backups-e2e');env=json.loads((p/'env.json').read_text());os.environ.update(env)
binary=str(pathlib.Path(os.environ['METRIAL_TEST_REPO'])/'target/debug/metrial')
def cli(*args,data=None):
 r=subprocess.run([binary,*map(str,args),'--json'],input=data,text=True,capture_output=True,env=os.environ)
 if r.returncode:raise RuntimeError('CLI '+str(args[:2])+': '+r.stdout+r.stderr)
 return json.loads(r.stdout)
# Recreate ONLY this task's panel database after editing the assigned migration.
user=subprocess.check_output(['docker','exec','metrial-postgres','printenv','POSTGRES_USER'],text=True).strip()
for cmd in ['dropdb','createdb']:subprocess.run(['docker','exec','metrial-postgres',cmd,'-U',user,'metrial_backups'],check=True)
for container,cmd in [('mt-backups-postgres',['pg_isready','-U','postgres']),('mt-backups-mariadb',['healthcheck.sh','--connect','--innodb_initialized'])]:
 for _ in range(60):
  if subprocess.run(['docker','exec',container,*cmd],capture_output=True).returncode==0:break
  time.sleep(1)
plan=cli('plan','create','Backup Test','--domains','10','--databases','10','--disk-mb','1024')
customer=cli('customer','create','Backup Test','--email','backups@example.test')
sub=cli('subscription','create','backup-source.test','--customer',customer['id'],'--plan',plan['id'],'--no-php')
cli('user','add','backups@example.test','--name','Backup Tester','--password-stdin',data='Backups-Test-2026!\n')
home=pathlib.Path(env['METRIAL_VHOSTS_ROOT'])/sub['domain'];(home/'httpdocs/data.bin').write_bytes(bytes(range(256))*8192);(home/'logs/excluded').write_text('skip')
cli('cron','add',sub['id'],'--schedule','@daily','--command','echo backup')
creds=[]
for engine in ['postgres','mysql']:
 db=cli('database','create',sub['id'],'data','--engine',engine);creds.append(db)
 script='CREATE TABLE backup_test (id integer primary key, value text); INSERT INTO backup_test VALUES (1,\'round trip\');'
 args=[str(p/('psql' if engine=='postgres' else 'mysql'))]
 if engine=='postgres':args+=['-U',db['user'],'-d',db['name']];key='PGPASSWORD'
 else:args+=['-u',db['user'],db['name']];key='MYSQL_PWD'
 e=dict(os.environ);e[key]=db['password'];subprocess.run(args,input=script,text=True,env=e,capture_output=True,check=True)
backup=cli('backup','create',sub['id']); assert backup['status']=='succeeded'
assert 'webhook_token' not in json.dumps(backup['manifest'])
(home/'httpdocs/data.bin').unlink();passwords={d['name']:d['password'] for d in creds}
(p/'passwords.json').write_text(json.dumps(passwords));(p/'passwords.json').chmod(0o600)
cli('backup','restore',backup['id'],sub['id'],'--yes','--path','httpdocs/data.bin')
assert (home/'httpdocs/data.bin').read_bytes()==bytes(range(256))*8192
clone=cli('backup','restore',backup['id'],sub['id'],'--yes','--clone-domain','backup-clone.test','--mode','full')
clonehome=pathlib.Path(env['METRIAL_VHOSTS_ROOT'])/'backup-clone.test';assert (clonehome/'httpdocs/data.bin').read_bytes()==(home/'httpdocs/data.bin').read_bytes();assert not (clonehome/'logs/excluded').exists()
assert len(clone['databases'])==2
(p/'state.json').write_text(json.dumps({'sub':sub,'backup':backup,'clone':clone,'creds':creds}));(p/'state.json').chmod(0o600)
print('PASS local archive, selective restore, full clone with MariaDB + PostgreSQL, file byte equality, excluded logs')
# MCP stdio must keep all output valid JSON-RPC and list every adapter tool.
msg={'jsonrpc':'2.0','id':1,'method':'tools/call','params':{'name':'backup_list','arguments':{'subscription_id':sub['id']}}}
r=subprocess.run([binary,'mcp'],input=json.dumps(msg)+'\n',text=True,capture_output=True,env=os.environ,check=True);reply=json.loads(r.stdout);assert 'result' in reply and not reply['result'].get('isError');print('PASS MCP stdio backup_list')
