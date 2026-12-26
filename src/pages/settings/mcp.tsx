import { useCallback, useEffect, useRef, useState } from "react";
import { useTranslation } from "react-i18next";
import { listen } from "@tauri-apps/api/event";
import { Button } from "@/components/ui/button";
import { isTauri, safeInvoke } from "@/lib/tauri";

const workflows: Record<string,string> = {
  projects:"/projects", https:"/services/apache/ssl", php_ini:"/services/php/config",
  database_users:"/databases/users", import:"/databases/import-export",
  export:"/databases/import-export", restore:"/databases/import-export",
};
type Pending = { token:string; action:string; target:string; value:string; hostname?:string; folder?:string };
type Session = { actions:boolean; pending?:Pending; id: string; pid: number | null; approved: boolean; stack: boolean; runtimes: boolean; projects: string[] | null };
type State = { sessions: Session[]; projects: {id: string; domain: string}[] };
type Config = { mcpServers: {devstackbox: {command: string; args: string[]}} };

export function McpPage() {
  const {t} = useTranslation();
  const [state, setState] = useState<State>();
  const [busy, setBusy] = useState(false);
  const [notice,setNotice] = useState("");
  const [error, setError] = useState("");
  const [config, setConfig] = useState<Config>();
  const sequence = useRef(0);
  const refresh = useCallback(async () => {
    const request = ++sequence.current;
    try {
      const next = await safeInvoke<State>("mcp_state", {}, {fresh:true});
      if (!next) throw new Error(t("localMcp.desktop"));
      if (sequence.current !== request) return;
      setState(next);
      setConfig(old => next.sessions.some(s => !s.pid && s.id === old?.mcpServers.devstackbox.args[1]) ? old : undefined);
    } catch (e) { setError(String(e)); }
  }, [t]);
  useEffect(() => {
    void refresh();
    if (!isTauri()) return;
    const events = listen("mcp-changed", () => void refresh());
    return () => { void events.then(off => off()); };
  }, [refresh]);

  async function act(command: string, args: Record<string,unknown> = {}) {
    setBusy(true);
    setError("");
    try {
      const data = await safeInvoke<Config>(command,args);
      if (command === "mcp_invite" && data) setConfig(data);
    } catch (e) { setError(String(e)); }
    finally { await refresh(); setBusy(false); }
  }
  async function decide(id:string, request:Pending, approve:boolean) {
    setBusy(true);
    setError("");
    setNotice(t("localMcp.processing"));
    try {
      await safeInvoke("mcp_decide",{id,token:request.token,approve});
      setNotice(t(approve ? "localMcp.done":"localMcp.declined"));
      if (approve && request.action==="open_workflow" && Object.prototype.hasOwnProperty.call(workflows,request.target))
        window.location.hash = workflows[request.target];
    } catch(e) { setNotice(""); setError(String(e)); }
    finally { await refresh(); setBusy(false); }
  }
  return <section className="space-y-4 rounded-lg border bg-card p-5">
    {notice && <p role="status">{notice}</p>}
    <h2 className="text-lg font-semibold">{t("navigation.mcp")} · {t("localMcp.read")}</h2>
    <p className="text-sm text-muted-foreground">{t("localMcp.detail")}</p>
    <div className="flex flex-wrap gap-2">
      <Button disabled={busy || !state || state.sessions.length >= 4} onClick={() => void act("mcp_invite")}>{t("localMcp.create")}</Button>
      <Button variant="outline" disabled={busy} onClick={() => void refresh()}>{t("localMcp.refresh")}</Button>
      <Button variant="outline" disabled={busy} onClick={() => void act("mcp_revoke",{id:null})}>{t("localMcp.off")}</Button>
    </div>
    {error && <p role="alert">{error}</p>}
    {config && <label className="block text-sm">{t("localMcp.setup")}
      <textarea className="mt-2 block w-full rounded border bg-background p-3 font-mono text-xs" rows={8} readOnly onFocus={e=>e.target.select()} value={JSON.stringify(config,null,2)} />
    </label>}
    {state?.sessions.length === 0 && <p role="status">{t("localMcp.disabled")}</p>}
    {state?.sessions.map(s => <form key={s.id} className="space-y-3 rounded-md border p-4 text-sm"
      onSubmit={e=>{
        e.preventDefault();
        const data = new FormData(e.currentTarget);
        const selected = Object.fromEntries(state.projects.filter(p => data.getAll("project").includes(p.id)).map(p=>[p.id,p.domain]));
        void act("mcp_review",{id:s.id,stack:data.has("stack"),runtimes:data.has("runtimes"),actions:data.has("actions"),selected});
      }}>
      <h3 className="font-medium">{s.id.slice(-8)} · {s.pid ? "PID " + s.pid : t("localMcp.waiting")}</h3>
      {s.approved && <p>{t("localMcp.connected")} · {[s.actions && t("localMcp.actions"),s.stack && t("localMcp.stack"), s.runtimes && t("localMcp.runtimes"), ...(s.projects || [])].filter(Boolean).join(", ")}</p>}
      {s.pending && <div className="space-y-3 rounded border border-amber-500 p-4">
        <h4 className="font-semibold">{t("localMcp.review")}</h4>
        <code className="block break-all">{[s.pending.action,s.pending.target,s.pending.value].filter(Boolean).join(" · ")}</code>
        {s.pending.hostname && <p className="break-all">{s.pending.hostname} · {s.pending.folder}</p>}
        {s.pending.action==="apply_import_limits" && <p>php.ini · upload_max_filesize 512M · post_max_size 544M · memory_limit 512M · max_execution_time 600 · max_input_time 600</p>}
        <p>{t("localMcp.risk")}</p>
        <Button type="button" variant="outline" disabled={busy} onClick={()=>void decide(s.id,s.pending!,false)}>{t("localMcp.deny")}</Button>
        <Button className="ml-2" type="button" disabled={busy} onClick={()=>void decide(s.id,s.pending!,true)}>{t("localMcp.once")}</Button>
      </div>}
      {s.pid && !s.approved && <>
        <p>{t("localMcp.warning")}</p>
        <label className="block"><input type="checkbox" name="stack" /> {t("localMcp.stack")}</label>
        <label className="block"><input type="checkbox" name="runtimes" /> {t("localMcp.runtimes")}</label>
        <label className="block"><input type="checkbox" name="actions" /> {t("localMcp.actions")}</label>
        {state.projects.map(p=><label key={p.id} className="block break-all"><input type="checkbox" name="project" value={p.id}/> {p.domain}</label>)}
        <Button className="mr-2" disabled={busy} type="submit">{t("localMcp.approve")}</Button>
      </>}
      <Button type="button" variant="outline" disabled={busy} onClick={()=>void act("mcp_revoke",{id:s.id})}>{t(s.approved ? "localMcp.disconnect":"localMcp.deny")}</Button>
    </form>)}
  </section>;
}
