# Reuse only a marked disposable environment created by qualify-backup.py.
import pathlib,sys,os,subprocess,json,time,zipfile,shutil
root=pathlib.Path(sys.argv[1]).resolve();install=root/'install';profile=root/'profile'
repo=pathlib.Path(__file__).resolve().parents[1]
assert root.parent==repo/'review-artifacts' and (install/'qualification.marker').exists() and (profile/'qualification.marker').exists()
desktop = '--desktop' in sys.argv[2:]
if desktop:
 shutil.copy2(repo/'desktop.owner',install/'desktop.owner')
 shutil.copy2(repo/'src-tauri/target/release/devstackbox.exe',install/'devstackbox.exe')

def check_desktop_restart():
 import ctypes
 from ctypes import wintypes
 env=dict(os.environ, DEVSTACKBOX_DATA_DIR=str(profile), WEBVIEW2_USER_DATA_FOLDER=str(root/'desktop-webview'))
 app=subprocess.Popen([str(install/'devstackbox.exe')],cwd=install,env=env,creationflags=flags)
 try:
  user32=ctypes.windll.user32
  seen=set()
  @ctypes.WINFUNCTYPE(wintypes.BOOL,wintypes.HWND,wintypes.LPARAM)
  def observe(hwnd,_):
   pid=wintypes.DWORD()
   user32.GetWindowThreadProcessId(hwnd,ctypes.byref(pid))
   if pid.value==app.pid:
    name=ctypes.create_unicode_buffer(128)
    user32.GetClassNameW(hwnd,name,len(name))
    seen.add(name.value)
   return True
  for _ in range(150):
   user32.EnumWindows(observe,0)
   if {'Tauri Window','tray_icon_app'}<=seen: break
   assert app.poll() is None
   time.sleep(.1)
  else: raise RuntimeError('Desktop startup not observed')
  time.sleep(3)
  assert app.poll() is None and fixture_server()
  assert query("SELECT value FROM qual.sentinel")=="partial"
  assert query("SELECT COUNT(*) FROM information_schema.PROCESSLIST WHERE ID<>CONNECTION_ID() AND INFO LIKE '%SLEEP(12)%'")=="0"
  return app.pid
 finally:
  if app.poll() is None: app.terminate()
  app.wait(timeout=10)
# Cargo examples do not inherit the desktop executable's Common Controls manifest.
shutil.copy2(repo/'scripts/backup-qualification.manifest',install/'backup_qualification.exe.manifest')
shutil.copy2(repo/'src-tauri/target/release/examples/backup_qualification.exe',install/'backup_qualification.exe')
port=next(l.split('=')[1] for l in (profile/'config/my.cnf').read_text().splitlines() if l.startswith('port='))
flags=subprocess.CREATE_NO_WINDOW
server=subprocess.Popen([str(install/'mysql/bin/mysqld.exe'),f'--defaults-file={profile/"config/my.cnf"}'],stdout=subprocess.DEVNULL,stderr=subprocess.DEVNULL,creationflags=flags)
def fixture_server():
    try:
        return pathlib.Path(query('SELECT @@datadir').replace(chr(92)*2,chr(92))).resolve() == (profile/'mysql-data').resolve()
    except (RuntimeError, OSError, subprocess.TimeoutExpired):
        return False

def query(sql):
 r=subprocess.run([str(install/'mysql/bin/mysql.exe'),'--no-defaults','-h','127.0.0.1','--protocol=TCP','-P',port,'-u','root','-N','-B','--unbuffered','--skip-reconnect'],input=sql.rstrip().rstrip(';')+";\nSELECT 'dsb_fixture_done';\n" ,text=True,capture_output=True,creationflags=flags,timeout=30)
 if r.returncode:raise RuntimeError(r.stderr)
 if not r.stdout.endswith("dsb_fixture_done\n"): raise RuntimeError("Incomplete MySQL fixture response")
 return r.stdout.removesuffix("dsb_fixture_done\n").strip()
def launch(mode,archive='',action=''):
 env=os.environ.copy();env.update(DEVSTACKBOX_DATA_DIR=str(profile),QUAL_MODE=mode,QUAL_PHASE='restoring_mysql',QUAL_ACTION=action,QUAL_ARCHIVE=str(archive))
 (profile/'result.json').unlink(missing_ok=True)
 return subprocess.Popen([str(install/'backup_qualification.exe')],env=env,stdout=subprocess.DEVNULL,stderr=subprocess.DEVNULL,creationflags=flags)
results=[]
try:
 for i in range(100):
  try:
   assert query('SELECT 1')=='1' and server.poll() is None
   break
  except Exception:time.sleep(.2)
 else: raise RuntimeError('Disposable MySQL server did not start')
 if not fixture_server(): raise RuntimeError('Unexpected MySQL data directory')
 archive=profile/'backups/full/mid-import.zip'
 with zipfile.ZipFile(archive,'w') as z:
  z.writestr('manifest.json',json.dumps(dict(app_version='test',created_at_secs=0,contents=['config','www','mysql'])))
  z.writestr('mysql/all-databases.sql',"UPDATE qual.sentinel SET value='partial'; SELECT SLEEP(12); UPDATE qual.sentinel SET value='late';")
  z.writestr('www/sentinel.txt','late')
 for action in ['cancel-delay','external-kill']:
  query("UPDATE qual.sentinel SET value='original';");(install/'www/sentinel.txt').write_text('original')
  before=set((profile/'backups/full').glob('*.recovery.json'))
  child=launch('restore',archive,action)
  reached=False
  for _ in range(300):
   # Polling MySQL during preflight can itself trigger the server-idle guard.
   if set((profile/'backups/full').glob('*.recovery.json'))-before:
    if query('SELECT value FROM qual.sentinel')=='partial':reached=True;break
   if child.poll() is not None:break
   time.sleep(.05)
  assert reached,'SQL phase not reached'
  if action=='external-kill':child.kill()
  child.wait(timeout=30)
  value=query('SELECT value FROM qual.sentinel')
  # Wait beyond SQL sleep to detect a child surviving the parent kill.
  time.sleep(13)
  later=query('SELECT value FROM qual.sentinel')
  for _ in range(2):
   restart=launch('restart');restart.wait(timeout=20)
   assert restart.returncode==0 and query('SELECT value FROM qual.sentinel')==later
  desktop_pids=[check_desktop_restart() for _ in range(2)] if desktop else []
  after_restart=query('SELECT value FROM qual.sentinel')
  records=set((profile/'backups/full').glob('*.recovery.json'))-before
  assert len(records)==1
  record=next(iter(records));recovery=json.loads(record.read_text())['recovery_backup']
  restore=launch('restore',recovery);restore.wait(timeout=60)
  outcome=json.loads((profile/'result.json').read_text())
  restored=query('SELECT value FROM qual.sentinel')=='original' and (install/'www/sentinel.txt').read_text()=='original'
  result=dict(action=action,desktop_pids=desktop_pids,partial_observed=True,after_exit=value,after_child_wait=later,after_restart=after_restart,recovery_result=outcome,recovery_restored_original=restored,record=str(record))
  results.append(result);(root/('desktop-restart-results.json' if desktop else 'mid-import-results.json')).write_text(json.dumps(results,indent=2));print(json.dumps(result),flush=True)
  assert value == later == after_restart == 'partial',result
  assert restart.returncode == 0 and restore.returncode == 0 and 'Ok' in outcome,result
  assert restored
finally:
 if server.poll() is None and fixture_server(): subprocess.run([str(install/'mysql/bin/mysqladmin.exe'),'--no-defaults','-h','127.0.0.1','--protocol=TCP','-P',port,'-u','root','shutdown'],capture_output=True,creationflags=flags,timeout=20)
 try:server.wait(timeout=15)
 except subprocess.TimeoutExpired:server.kill();server.wait()
