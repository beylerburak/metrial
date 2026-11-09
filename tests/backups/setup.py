import os,json,subprocess,pathlib,secrets,socket
p=pathlib.Path('/tmp/backups-e2e'); p.chmod(0o700)
import shutil
for name in ['vhosts','nginx','php','systemd','archives']:shutil.rmtree(p/name,ignore_errors=True)
user=subprocess.check_output(['docker','exec','metrial-postgres','printenv','POSTGRES_USER'],text=True).strip()
password=subprocess.check_output(['docker','exec','metrial-postgres','printenv','POSTGRES_PASSWORD'],text=True).strip()
subprocess.run(['docker','exec','metrial-postgres','createdb','-U',user,'metrial_backups'],check=True)
def port():
 s=socket.socket();s.bind(('127.0.0.1',0)); n=s.getsockname()[1];s.close();return n
pwd=secrets.token_hex(16)
e={'DATABASE_URL':f'postgres://{user}:{password}@127.0.0.1:5460/metrial_backups','METRIAL_BIND':f'127.0.0.1:{port()}','METRIAL_SYSTEM':'0','METRIAL_NGINX_RELOAD':'0','METRIAL_VHOSTS_ROOT':str(p/'vhosts'),'METRIAL_NGINX_SITES':str(p/'nginx'),'METRIAL_PHP_POOL_DIR':str(p/'php'),'METRIAL_BACKUP_DIR':str(p/'archives'),'METRIAL_TLS_DIR':str(p/'tls'),'METRIAL_SYSTEMD_DIR':str(p/'systemd'),'METRIAL_PG_ADMIN_URL':f'postgres://postgres:{pwd}@127.0.0.1:{port()}/postgres','METRIAL_MYSQL_ADMIN_URL':f'mysql://root:{pwd}@127.0.0.1:{port()}/','METRIAL_MYSQL_USER_HOST':'%','METRIAL_BACKUP_S3_ENDPOINT':f'http://127.0.0.1:{port()}','METRIAL_BACKUP_S3_BUCKET':'backups','METRIAL_BACKUP_S3_ACCESS_KEY':'test-backups','METRIAL_BACKUP_S3_SECRET_KEY':pwd,'METRIAL_BACKUP_S3_PREFIX':'site backups/ü','METRIAL_BACKUP_S3_REGION':'us-east-1'}
(p/'env.json').write_text(json.dumps(e));(p/'env.json').chmod(0o600)
for k in ['METRIAL_VHOSTS_ROOT','METRIAL_NGINX_SITES','METRIAL_PHP_POOL_DIR','METRIAL_SYSTEMD_DIR']:pathlib.Path(e[k]).mkdir(exist_ok=True)
from urllib.parse import urlsplit
subprocess.run(['docker','run','-d','--name','mt-backups-postgres','-e',f'POSTGRES_PASSWORD={pwd}','-p',f'127.0.0.1:{urlsplit(e["METRIAL_PG_ADMIN_URL"]).port}:5432','postgres:17-alpine'],check=True,stdout=subprocess.DEVNULL)
subprocess.run(['docker','run','-d','--name','mt-backups-mariadb','-e',f'MARIADB_ROOT_PASSWORD={pwd}','-p',f'127.0.0.1:{urlsplit(e["METRIAL_MYSQL_ADMIN_URL"]).port}:3306','mariadb:11'],check=True,stdout=subprocess.DEVNULL)
# DB clients run inside test containers, not the shared panel DB container.
for filename,container,client in [('mysql','mt-backups-mariadb','mariadb'),('mysqldump','mt-backups-mariadb','mariadb-dump'),('pg_dump','mt-backups-postgres','pg_dump'),('psql','mt-backups-postgres','psql')]:
 script=p/filename
 script.write_text('#!/usr/bin/env python3\nimport os,sys,subprocess\nargs=sys.argv[1:]\nfor flag in ["-h","-p","-P"]:\n if flag in args:\n  i=args.index(flag);del args[i:i+2]\ncmd=["docker","exec","-i"]\nfor key in ["MYSQL_PWD","PGPASSWORD"]:\n if key in os.environ:cmd += ["-e",key+"="+os.environ[key]]\nsys.exit(subprocess.call(cmd+['+repr(container)+','+repr(client)+']+args))\n')
 script.chmod(0o700)
e.update({'METRIAL_MYSQL_CLI':str(p/'mysql'),'METRIAL_MYSQLDUMP':str(p/'mysqldump'),'METRIAL_PG_DUMP':str(p/'pg_dump'),'METRIAL_PSQL':str(p/'psql')})
(p/'env.json').write_text(json.dumps(e))
print('Isolated panel DB and two customer DB test containers created.')
