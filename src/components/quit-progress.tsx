import { useEffect, useState } from "react";
import { useTranslation } from "react-i18next";
import { Loader2 } from "lucide-react";
import { isTauri } from "@/lib/tauri";

export function QuitProgress() {
  const [stage, setStage] = useState("");
  const { t } = useTranslation();
  useEffect(() => {
    if (!isTauri()) return;
    const listener = import("@tauri-apps/api/event").then(({ listen }) =>
      listen<string>("quit-progress", e => setStage(e.payload)),
    );
    return () => { void listener.then(stop => stop()); };
  }, []);
  if (!stage) return null;
  return (
    <div className="fixed inset-0 z-[100] grid place-items-center bg-black/40">
      <div role="status" className="flex items-center gap-3 rounded-lg border bg-background p-5 text-foreground shadow-lg">
        <Loader2 aria-hidden className="h-5 w-5 animate-spin" />
        {stage === "checking" ? t("settings.quitChecking") :
          t("settings.quitWaiting", { service: stage === "apache" ? "Apache" : "MySQL" })}
      </div>
    </div>
  );
}
