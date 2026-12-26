import { useSyncExternalStore } from "react";
import { useTranslation } from "react-i18next";
import { LoaderCircle } from "lucide-react";
import { Button } from "@/components/ui/button";
import { Badge } from "@/components/ui/badge";
import { safeInvoke } from "@/lib/tauri";

type Action = "version" | "validate" | "platform" | "audit" | "install";
type Job = { jobId: string; projectId?: string; action: Action; state: "running" | "cancelling" | "completed" | "failed"; message?: string };
let current: Job | null = null;
const listeners = new Set<() => void>();
function publish(job: Job) {
  current = job;
  listeners.forEach(listener => listener());
}
function subscribe(listener: () => void) {
  listeners.add(listener);
  return () => { listeners.delete(listener); };
}
const snapshot = () => current;

// `folder` and `pinned` come from the caller's already-loaded project, so the
// panel adds no native call. The confirmation dialog still reports the folder,
// PHP version and lockfile state authoritatively before an online command runs.
export function ComposerTools({projectId, disabled = false, folder, pinned}: {
  projectId?: string;
  disabled?: boolean;
  folder?: string;
  pinned?: string | null;
}) {
  const { t } = useTranslation();
  const job = useSyncExternalStore(subscribe, snapshot);
  const busy = job?.state === "running" || job?.state === "cancelling";
  const actions: Action[] = projectId ? ["validate","platform","audit","install"] : ["version"];
  async function run(action: Action) {
    if (current?.state === "running" || current?.state === "cancelling") return;
    const request = {jobId: crypto.randomUUID(), projectId, action};
    publish({...request, state: "running"});
    try {
      const message = await safeInvoke<string>("run_composer", request);
      if (!message) throw new Error(t("composer.unavailable"));
      publish({...request, state: "completed", message});
    } catch (e) {
      publish({...request, state: "failed", message: String(e)});
    }
  }
  return (
    <section className="space-y-3 rounded-lg border bg-card p-4">
      <div className="flex flex-wrap items-center gap-2">
        <h3 className="font-medium">Composer 2.11.4</h3>
        <Badge variant="secondary">{t("composer.bundled", "Bundled")}</Badge>
      </div>
      <p className="text-sm text-muted-foreground">{t(projectId ? "composer.project" : "composer.overview")}</p>
      {projectId && folder && (
        <dl className="grid gap-x-4 gap-y-1 text-sm sm:grid-cols-[auto_1fr]">
          <dt className="text-muted-foreground">{t("composer.folder", "Working folder")}</dt>
          <dd className="break-all font-mono text-xs">{folder}</dd>
          <dt className="text-muted-foreground">{t("composer.php", "PHP")}</dt>
          <dd>
            {pinned
              ? t("composer.phpPinned", "{{branch}} · project selection", { branch: pinned })
              : t("composer.phpDefault", "Default version")}
          </dd>
        </dl>
      )}
      <div className="flex flex-wrap gap-2">
        {actions.map(action => <Button key={action} type="button" size="sm" variant="outline"
          disabled={disabled || busy} onClick={() => void run(action)}>
          {t("composer." + action)}
        </Button>)}
      </div>
      {job && (busy || projectId === job.projectId) && (
        <div className="flex flex-wrap items-center gap-2 text-sm">
          {busy && <LoaderCircle aria-hidden className="size-4 motion-safe:animate-spin" />}
          <p role={job.state === "failed" ? "alert" : "status"} className="break-words">
            {t("composer." + job.action)} · {t("composer." + job.state)} {job.message}
          </p>
          {busy && projectId === job.projectId && <Button type="button" size="sm" variant="outline"
            disabled={job.state === "cancelling"} onClick={async () => {
              const waiting = {...job, state: "cancelling" as const};
              publish(waiting);
              try { await safeInvoke("cancel_composer", {jobId: job.jobId}); }
              catch { if (current === waiting) publish({...job, message: t("composer.cancelError")}); }
            }}>{t("composer.cancel")}</Button>}
        </div>
      )}
    </section>
  );
}
