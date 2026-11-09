"""HTTP adapter and failure-notification checks against the disposable server."""
import json, pathlib, urllib.request, urllib.error, http.cookiejar
p=pathlib.Path('/tmp/backups-e2e');env=json.loads((p/'env.json').read_text());state=json.loads((p/'state.json').read_text());base='http://'+env['METRIAL_BIND']
client=urllib.request.build_opener(urllib.request.HTTPCookieProcessor(http.cookiejar.CookieJar()))
def api(path,method='GET',data=None,expected=200,raw=False):
 request=urllib.request.Request(base+'/api'+path,method=method,data=json.dumps(data).encode() if data is not None else None,headers={'Content-Type':'application/json'})
 try:response=client.open(request)
 except urllib.error.HTTPError as e:response=e
 assert response.status==expected,(path,response.status,response.read().decode())
 body=response.read();return (response.headers,body) if raw else json.loads(body)
api('/auth/login','POST',{'email':'backups@example.test','password':'Backups-Test-2026!'})
sid=state['sub']['id'];home=pathlib.Path(env['METRIAL_VHOSTS_ROOT'])/state['sub']['domain']
schedule=api('/backup-schedules/'+str(sid));assert schedule['scope']==0
schedule['scope']=sid;schedule['enabled']=False;api('/backup-schedules/'+str(sid),'PUT',schedule)
backup=api('/backups','POST',{'subscription_id':sid,'target':'local'})
headers,body=api(f'/backups/{backup["id"]}/download',raw=True)
assert 'attachment' in headers['Content-Disposition'] and headers['X-Content-Type-Options']=='nosniff'
assert body==(pathlib.Path(env['METRIAL_BACKUP_DIR'])/(str(backup['id'])+'.tar.zst')).read_bytes()
original=(home/'httpdocs/index.html').read_bytes();(home/'httpdocs/index.html').write_text('changed')
request={'id':backup['id'],'subscription_id':sid,'confirm':'wrong.test','path':'httpdocs/index.html'}
api('/backups/restore','POST',request,expected=400)
assert (home/'httpdocs/index.html').read_text()=='changed'
request['confirm']=state['sub']['domain'];api('/backups/restore','POST',request)
assert (home/'httpdocs/index.html').read_bytes()==original
api(f'/backups/{backup["id"]}','DELETE',{'confirm':True})
link=home/'escape';link.symlink_to('/etc')
try:
 api('/backups','POST',{'subscription_id':sid},expected=400)
 assert any(n['kind']=='backup.failed' for n in api('/notifications')['items'])
finally:link.unlink()
print('PASS HTTP create/download/restore/delete/schedule, confirmation prevents writes, failed backup notification')
