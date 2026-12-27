// Test a private copy of the release WebView and its stdio helper only.
import {spawn,execFileSync} from 'node:child_process';
import {mkdtempSync,copyFileSync,cpSync,mkdirSync,writeFileSync,readdirSync,readFileSync,statSync} from 'node:fs';
import {tmpdir} from 'node:os';
import {join} from 'node:path';
import {createInterface} from 'node:readline';
import {createServer} from 'node:net';
import {once} from 'node:events';
import {setTimeout as sleep} from 'node:timers/promises';
import assert from 'node:assert/strict';
const dir=mkdtempSync(join(tmpdir(),'dsb-actions-')),exe=join(dir,'devstackbox.exe');
copyFileSync(process.argv[2]||'src-tauri/target/release/devstackbox.exe',exe);
copyFileSync('desktop.owner',join(dir,'desktop.owner'));
const server=createServer().listen(0,'127.0.0.1');await once(server,'listening');
const port=server.address().port;server.close();
const env={...process.env,DEVSTACKBOX_DATA_DIR:join(dir,'profile'),WEBVIEW2_USER_DATA_FOLDER:join(dir,'wv'),WEBVIEW2_ADDITIONAL_BROWSER_ARGUMENTS:'--remote-debugging-address=127.0.0.1 --remote-debugging-port='+port};
const interruptDump=process.argv.includes('--interrupt-dump');
const recovery=process.argv.includes('--recovery') || interruptDump;
const payload=interruptDump || !recovery ? process.argv[3] : undefined;
async function wait(f){
 for(let i=0;i<100;i++){let v=await f();if(v)return v;await sleep(200)}
 throw Error('Timed out: '+String(f).slice(0,120))
}
let db, sql, shutdown;
if(payload){
 const base=join(dir,'mysql'),data=join(dir,'profile/mysql-data'),cfg=join(dir,'profile/config/my.cnf');
 cpSync(join(payload,'php'),join(dir,'php'),{recursive:true});
 cpSync(join(payload,'mysql'),base,{recursive:true});
 mkdirSync(join(dir,'profile/config'),{recursive:true});
 mkdirSync(data);
 writeFileSync(join(dir,'profile/config/php.ini'),'memory_limit=128M\n;extension=zip\n');
 const socket=createServer().listen(0,'127.0.0.1'); await once(socket,'listening');
 const tcp=socket.address().port;socket.close();
 writeFileSync(cfg,('[mysqld]\nport='+tcp+'\nbasedir='+base+'\ndatadir='+data+'\nbind-address=127.0.0.1\nmysqlx=0\n[client]\nport='+tcp+'\n').replaceAll('\\','/'));
 const serverExe=join(base,'bin/mysqld.exe');
 const opts={windowsHide:true,timeout:60000,encoding:'utf8',stdio:['ignore','pipe','pipe']};
 execFileSync(serverExe,['--no-defaults','--initialize-insecure','--basedir='+base,'--datadir='+data],opts);
 db=spawn(serverExe,['--defaults-file='+cfg],{windowsHide:true,stdio:'ignore'});
 const args=['--no-defaults','--protocol=TCP','-h127.0.0.1','-P'+tcp,'-uroot'];
 const query=statement=>execFileSync(join(base,'bin/mysql.exe'),[...args,'-NB','--raw','-e',statement],opts).trim();
 sql=statement=>{
   assert.equal(db.exitCode,null);
   assert.equal(query('SELECT @@datadir').replaceAll('/','\\').replace(/\\$/,''),data);
   return query(statement);
 };
 shutdown=()=>{if(db.exitCode===null){sql('SELECT 1');execFileSync(join(base,'bin/mysqladmin.exe'),[...args,'shutdown'],opts)}};
 await wait(()=>{try{return sql('SELECT 1')==='1'}catch{return false}});
}
let stale;
async function runSession(attempt) {
const app=spawn(exe,[],{env,cwd:dir,stdio:'ignore'});
let ws,client;
try{
 const page=await wait(async()=>{try{return (await (await fetch('http://127.0.0.1:'+port+'/json/list')).json()).find(p=>p.type==='page'&&p.url.includes('tauri.localhost'))}catch{return null}});
 ws=new WebSocket(page.webSocketDebuggerUrl);await once(ws,'open');
 let seq=0;
 const evaluate=expression=>new Promise((resolve,reject)=>{
  const id=++seq; ws.onmessage=e=>{const m=JSON.parse(e.data); if(m.id===id){ if(m.result?.exceptionDetails) reject(Error('UI evaluation failed'));else resolve(m.result?.result?.value)}};
  ws.send(JSON.stringify({id,method:'Runtime.evaluate',params:{expression,returnByValue:true}}))
 });
 await wait(()=>evaluate('document.readyState==="complete" && document.querySelectorAll("button").length>1'));
 await evaluate('location.hash="/settings"');
 await wait(()=>evaluate('Array.from(document.querySelectorAll("a,button")).some(el=>el.textContent.trim()==="Local MCP" && el.getBoundingClientRect().width>0 && (el.click(),true))'));
 await wait(()=>evaluate('location.hash.includes("/settings/mcp")'));
 console.log("PASS visible Settings > Local MCP tab");
 const click=label=>wait(()=>evaluate('Array.from(document.querySelectorAll("button")).some(b=>b.textContent.trim()==='+JSON.stringify(label)+'&&!b.disabled&&(b.click(),true))')).catch(()=>{throw Error('Missing button '+label)});
 if (process.argv.includes('--clients')) {
   for (const name of ['codex','claude']) {
     await click('Set up a connection');
     const invitation=JSON.parse(await wait(()=>evaluate('document.querySelector("textarea")?.value'))).mcpServers.devstackbox;
     assert.equal(invitation.command.toLowerCase(),exe.toLowerCase());
     console.log(execFileSync('python',['scripts/qualify-mcp-clients.py','--paired',name],
       {input:JSON.stringify(invitation),encoding:'utf8',timeout:90000}).trim());
     await wait(()=>evaluate('!document.querySelector("textarea") && !document.querySelector("form")'));
   }
 }
 await click('Set up a connection');
 const config=JSON.parse(await wait(()=>evaluate('document.querySelector("textarea")?.value'))).mcpServers.devstackbox;
 assert.equal(config.command.toLowerCase(),exe.toLowerCase());
 if(stale){
   assert.notDeepEqual(stale,config.args);
   const old=spawn(exe,stale,{env,cwd:dir,windowsHide:true});
   try {await wait(()=>old.exitCode!==null);assert.notEqual(old.exitCode,0);}
   finally {if(old.exitCode===null) old.kill();}
 }
 client=spawn(exe,config.args,{env,cwd:dir,windowsHide:true});
 const lines=createInterface({input:client.stdout})[Symbol.asyncIterator]();
 const send=(method,params,id)=>client.stdin.write(JSON.stringify({jsonrpc:'2.0',method,params,id})+'\n');
 const response=async()=>{
  let timer;
  try {return JSON.parse((await Promise.race([lines.next(),new Promise((_,reject)=>{timer=setTimeout(()=>reject(Error("MCP response timed out")),75000)})])).value).result;}
  finally {clearTimeout(timer)}
 };
 send('initialize',{protocolVersion:'2025-06-18'},1);await response();send('notifications/initialized',{});
 const rid=id=>id.toString(16).padStart(32,'0');
 const ask=id=>send('tools/call',{name:'request_local_action',arguments:{request_id:rid(id),action:'ports'}},id);
 ask(2);assert.equal((await response()).isError,true);
 for(const key of ['stack','actions','runtimes']) await wait(()=>evaluate('Array.from(document.querySelectorAll("input")).some(i=>i.name==="'+key+'"&&(i.click(),true))'));
 await click('Allow selected access');
 await wait(()=>evaluate('!!document.querySelector("form p") && !document.querySelector("input[name=actions]")'));
 if(recovery){
   const dumps=join(dir,'profile','backups','mysql');
   if(interruptDump && !attempt){
     sql("CREATE DATABASE mcp_probe; CREATE TABLE mcp_probe.sample(id INT PRIMARY KEY,b MEDIUMBLOB); INSERT INTO mcp_probe.sample WITH RECURSIVE ids AS (SELECT 1 n UNION ALL SELECT n+1 FROM ids WHERE n<128) SELECT n, REPEAT('a',524288) FROM ids");
   }
   const request_id=rid(90);
   const receipt=join(dir,'profile','mcp-receipts-v1',request_id);
   const request=()=>send('tools/call',{name:'request_local_action',arguments:{
     request_id,...(interruptDump ? {action:'backup_database',target:'mcp_probe'} : {action:'register_project',target:'dsb-interrupted.test'})
   }},3);
   if(!attempt){
     request();
     await click('Approve once');
     await wait(()=>{try{return readFileSync(receipt,'utf8')==='started\n'}catch{return false}});
     if(interruptDump){
       const end=Date.now()+20000;
       let size=0;
       while(Date.now()<end && !size){
         try {
           const part=readdirSync(dumps).find(n=>n.endsWith('.partial'));
           if(part)size=statSync(join(dumps,part)).size;
         }catch(e){if(e.code!=='ENOENT')throw e}
         if(!size)await sleep(5);
       }
       assert.ok(size>0,'No in-progress backup data observed');
       console.log('Observed partial bytes',size);
     }
     stale=config.args;
     const stopped=once(app,'exit');
     app.kill();
     await stopped;
     await wait(()=>client.exitCode!==null);
     await sleep(1200);
   }else{
     assert.equal(readFileSync(receipt,'utf8'),'started\n');
     request();
     const denied=await response();
     assert.equal(denied.isError,true);
     assert.match(denied.content[0].text,/outcome unknown/);
     assert.equal(readFileSync(receipt,'utf8'),'started\n');
     assert.equal(await evaluate('!!document.querySelector("form h4")'),false);
     await click('Disconnect');
     if(interruptDump){
       assert.equal(readdirSync(dumps).some(n=>n.endsWith('.sql')),false);
       assert.equal(sql('SELECT SUM(LENGTH(b)) FROM mcp_probe.sample'),'67108864');
       console.log('PASS interrupted backup, no completed dump, source intact, replay refused');
     }else console.log('PASS forced exit during approved folder selection, expired invitation, new grant required, incomplete action refused');
   }
   return;
 }
 ask(3);await click('Decline');assert.equal((await response()).isError,true);
 ask(4);await click('Approve once');
 const result=await response();assert.equal(result.isError,false);assert.ok(JSON.parse(result.content[0].text).mysql.port);
 ask(4);assert.equal((await response()).isError,true);
 ask(5);await click('Decline');assert.equal((await response()).isError,true);
 if(db){
   let n=20;
   const request=async(action,target="mcp_probe",value="")=>{
    send('tools/call',{name:'request_local_action',arguments:{request_id:rid(n+100),action,target,value}},++n);
    await click('Approve once');
    const r=await response();assert.equal(r.isError,false,action);
    return JSON.parse(r.content[0].text);
   };
   const limits=await request("php_limits","");
   assert.ok(limits.memory_limit);
   const extensions=await request("extensions","8.3");
   assert.ok(extensions.some(e=>e.name==="zip"));
   await request("extension_on","8.3","zip");
   assert.ok((await request("extensions","8.3")).some(e=>e.name==="zip" && e.enabled));
   await request("extension_off","8.3","zip");
   assert.ok((await request("extensions","8.3")).some(e=>e.name==="zip" && !e.enabled));
   console.log("PASS PHP limits and extension changes in disposable ini");
   await request("create_database");
   sql("CREATE TABLE mcp_probe.sample(id INT PRIMARY KEY); INSERT INTO mcp_probe.sample VALUES (73)");
   const schema=await request("database_schema");
   assert.equal(schema.objects[0].name,"sample");assert.equal(schema.access,undefined);
   await request("backup_database");
   const dump=readdirSync(join(dir,"profile"),{recursive:true}).find(f=>f.endsWith(".sql")&&f.includes("mcp_probe"));
   assert.ok(dump && readFileSync(join(dir,"profile",dump),"utf8").includes("(73)"));
   await request("stop","mysql");await wait(()=>db.exitCode===0);
   console.log("PASS approved database create, schema privacy, SQL backup and graceful MySQL stop");
 }
 for(const [i,args] of [{action:"log_summary",target:"apache"},{action:"open_workflow",target:"database_users"}].entries()){
   send('tools/call',{name:'request_local_action',arguments:{...args,request_id:rid(i+20)}},i+6);
   await click('Approve once');
   const reply=await response();
   assert.equal(reply.isError,false,args.action);
   if(i===0) {
     const summary=JSON.parse(reply.content[0].text);
     assert.equal(typeof summary.warning,'number');
     assert.equal(typeof summary.error_count,'number');
   }
 }
 await wait(()=>evaluate('location.hash.includes("/databases/users")'));
 console.log("PASS log summary and local account management handoff");
 await wait(()=>evaluate('document.readyState==="complete" && document.querySelectorAll("button").length>1'));
 await evaluate('location.hash="/settings/mcp"');
 await click('Disconnect');console.log('PASS embedded UI, stdio, permission denial, decline, approve once, second decline and disconnect');
}finally{client?.stdin.end();ws?.close();app.kill();}
}
try {
  await runSession(0);
  if (recovery) await runSession(1);
} finally { shutdown?.(); }
