import { useEffect, useState, useCallback } from "react";
import { motion } from "framer-motion";
import { useTranslation } from "react-i18next";
import {
  Download,
  Check,
  Loader2,
  RefreshCw,
  PackageCheck,
  AlertTriangle,
} from "lucide-react";
import { Button } from "@/components/ui/button";
import { Badge } from "@/components/ui/badge";
import { Progress } from "@/components/ui/progress";
import {
  Card,
  CardContent,
  CardDescription,
  CardHeader,
  CardTitle,
} from "@/components/ui/card";
import { safeInvoke, isTauri } from "@/lib/tauri";
import { TAURI_COMMANDS } from "@/lib/commands";
import { useToast } from "@/hooks/use-toast";
import type { PHPVersionInfo } from "@/types/services";

// PHP 8.3 is bundled with the installer; all other branches are downloaded
// on demand. See docs/roadmap.mdx "Bundled vs downloadable".
const BUNDLED_DEFAULT_VERSION = "8.3";

// Static, user-facing context shown alongside each branch. Order matches the
// product roadmap (newest first). Backend ultimately controls which versions
// exist in `get_php_versions`.
const BRANCH_NOTES: Record<
  string,
  { description: string; features: string[] }
> = {
  "8.5": {
    description: "PHP 8.5 runtime",
    features: ["Latest stable branch", "On-demand download", "Switch from 8.3 anytime"],
  },
  "8.4": {
    description: "PHP 8.4 runtime",
    features: ["Property hooks", "Improved performance", "New array helpers"],
  },
  "8.3": {
    description:
      "Bundled runtime - enhanced type system and performance improvements",
    features: [
      "Typed class constants",
      "Anonymous readonly classes",
      "JSON validation",
    ],
  },
  "8.2": {
    description: "Readonly classes and enums - legacy projects only",
    features: [
      "Readonly classes",
      "Disjunctive Normal Form",
      "Random extension",
    ],
  },
};

// A project pinned to a PHP branch this build no longer offers. Surfaced so a
// retired pin can be reassigned without Apache having to start first.
interface UnsupportedPin {
  projectId: string;
  domain: string;
  enabled: boolean;
  branch: string;
  retiredOn: string | null;
  blocksApache: boolean;
  message: string;
}

interface DownloadProgressPayload {
  version: string;
  stage:
    | "resolving"
    | "downloading"
    | "extracting"
    | "configuring"
    | "complete"
    | "error";
  percent: number;
  downloaded: number;
  total: number;
  message?: string | null;
}

export function PhpVersionsPage() {
  const { t } = useTranslation();
  const { toast } = useToast();
  const [versions, setVersions] = useState<PHPVersionInfo[]>([]);
  const [loading, setLoading] = useState(false);
  const [progress, setProgress] = useState<
    Record<string, DownloadProgressPayload>
  >({});
  const [pins, setPins] = useState<UnsupportedPin[]>([]);
  const [repairing, setRepairing] = useState<string | null>(null);

  const loadPins = useCallback(async () => {
    if (!isTauri()) return;
    try {
      setPins(
        (await safeInvoke<UnsupportedPin[]>(
          TAURI_COMMANDS.php.listUnsupportedPins,
        )) ?? [],
      );
    } catch {
      // The repair banner is advisory; a failure here must not hide versions.
      setPins([]);
    }
  }, []);

  // Apache validates every enabled site when committing configuration.
  const blockers = pins.filter(pin => pin.blocksApache);
  const repairPin = useCallback(
    async (reviewed: UnsupportedPin[], version: string | null) => {
      const pin = reviewed[0];
      setRepairing(pin.projectId);
      try {
        await safeInvoke(TAURI_COMMANDS.php.repairPins, {
          reviewed: reviewed.map(({ projectId, domain, branch, enabled }) => ({ projectId, domain, branch, enabled })),
          version,
        });
        toast({
          title: t("php.pinRepaired", "Project PHP updated"),
          description: t(
            "php.pinRepairedBody",
            "{{domain}} now uses {{choice}}.",
            {
              domain: reviewed.map(p => p.domain).join(", "),
              choice: version
                ? `PHP ${version}`
                : t("php.inheritDefault", "the default PHP version"),
            },
          ),
        });
        await loadPins();
      } catch (e) {
        toast({
          variant: "destructive",
          title: t("php.pinRepairFailed", "Could not update project"),
          description: String(e),
        });
      } finally {
        setRepairing(null);
      }
    },
    [loadPins, t, toast],
  );

  const loadVersions = useCallback(async (fresh = false) => {
    setLoading(true);
    try {
      if (!isTauri()) {
        // Browser mode fallback - show static list with 8.3 as active.
        setVersions(
          ["8.5", "8.4", "8.3", "8.2"].map((v) => ({
            version: v,
            status: v === BUNDLED_DEFAULT_VERSION ? "installed" : "available",
            path: "",
            is_active: v === BUNDLED_DEFAULT_VERSION,
            installed: v === BUNDLED_DEFAULT_VERSION,
            download_url: "",
          })),
        );
        return;
      }
      const result = await safeInvoke<PHPVersionInfo[]>(
        TAURI_COMMANDS.php.getVersions, undefined, { fresh },
      );
      if (result) {
        // Show newest first.
        const sorted = result.filter(v => v.version !== "8.1").sort((a, b) =>
          b.version.localeCompare(a.version),
        );
        setVersions(sorted);
      }
    } catch (err) {
      toast({
        title: t("php.loadFailed", "Failed to load PHP versions"),
        description: String(err),
        variant: "destructive",
      });
    } finally {
      setLoading(false);
    }
  }, [t, toast]);

  // Load versions on mount.
  useEffect(() => {
    loadVersions();
    loadPins();
  }, [loadVersions, loadPins]);

  // Subscribe to backend download progress events while this page is mounted.
  useEffect(() => {
    if (!isTauri()) return;
    let unlisten: (() => void) | undefined;
    let cancelled = false;
    (async () => {
      try {
        const { listen } = await import("@tauri-apps/api/event");
        const handle = await listen<DownloadProgressPayload>(
          "php-download-progress",
          (event) => {
            setProgress((prev) => ({
              ...prev,
              [event.payload.version]: event.payload,
            }));
            // The command completion handler refreshes once after cache invalidation.
          },
        );
        if (cancelled) {
          handle();
        } else {
          unlisten = handle;
        }
      } catch (err) {
        console.error("Failed to subscribe to php-download-progress:", err);
      }
    })();
    return () => {
      cancelled = true;
      if (unlisten) unlisten();
    };
  }, [loadVersions]);

  const handleDownload = async (version: string) => {
    // Optimistic UI marker so the card shows progress immediately.
    setProgress((prev) => ({
      ...prev,
      [version]: {
        version,
        stage: "resolving",
        percent: 0,
        downloaded: 0,
        total: 0,
        message: t("php.starting", "Starting..."),
      },
    }));
    try {
      const ok = await safeInvoke<boolean>(TAURI_COMMANDS.php.downloadVersion, {
        version,
      });
      if (ok) {
        setProgress((prev) => ({ ...prev, [version]: { ...prev[version], stage: "complete", percent: 100 } }));
        window.dispatchEvent(new CustomEvent("devstackbox:php-version-changed", {
          detail: { version: versions.find(v => v.is_active)?.version ?? BUNDLED_DEFAULT_VERSION },
        }));
        toast({
          title: t("php.downloaded", "PHP {{version}} installed", { version }),
          description: t(
            "php.downloadedHint",
            "PHP is ready. Start Apache again if you stopped it for this update.",
          ),
        });
        loadVersions();
      }
    } catch (err) {
      setProgress((prev) => ({
        ...prev,
        [version]: {
          version,
          stage: "error",
          percent: 0,
          downloaded: 0,
          total: 0,
          message: String(err),
        },
      }));
      toast({
        title: t("php.downloadFailed", "PHP download failed"),
        description: String(err),
        variant: "destructive",
      });
    }
  };

  const handleActivate = async (version: string) => {
    try {
      if (isTauri()) {
        const ok = await safeInvoke<boolean>(TAURI_COMMANDS.php.switchVersion, {
          version,
        });
        if (!ok) {
          throw new Error("Switch returned false");
        }
      }
      // Notify App-level state so service card version badges update without a restart.
      window.dispatchEvent(
        new CustomEvent("devstackbox:php-version-changed", {
          detail: { version },
        }),
      );
      loadVersions();
      toast({
        title: t("php.activated", "PHP {{version}} is now the default", { version }),
      });
    } catch (err) {
      toast({
        title: t("php.activateFailed", "Failed to set PHP {{version}} as default", {
          version,
        }),
        description: String(err),
        variant: "destructive",
      });
    }
  };

  const isDownloadingStage = (p?: DownloadProgressPayload) =>
    !!p && p.stage !== "complete" && p.stage !== "error";

  // Derive current active version from backend state.
  const currentVersion =
    versions.find((v) => v.is_active)?.version ?? BUNDLED_DEFAULT_VERSION;
  const currentFullVersion = versions.find((v) => v.is_active)?.installed_version;
  const operationInProgress = Object.values(progress).some(isDownloadingStage);

  const renderStatusBadge = (v: PHPVersionInfo) => {
    const p = progress[v.version];
    if (isDownloadingStage(p)) {
      return (
        <Badge variant="outline" className="animate-pulse">
          {t("php.stage." + p!.stage, p!.stage)}
        </Badge>
      );
    }
    if (v.is_active) {
      return (
        <Badge className="bg-primary text-primary-foreground hover:bg-primary/90">
          {t("php.active", "Default")}
        </Badge>
      );
    }
    if (v.installed) {
      return (
        <Badge variant="secondary">
          <PackageCheck className="mr-1 h-3 w-3" />
          {t("php.installed", "Installed")}
        </Badge>
      );
    }
    // The end-of-life badge is rendered with the branch details below.
    if (v.end_of_life) return null;
    return <Badge variant="outline">{t("php.available", "Available")}</Badge>;
  };

  const renderAction = (v: PHPVersionInfo) => {
    const p = progress[v.version];
    if (isDownloadingStage(p)) {
      return (
        <Button disabled size="sm">
          <Loader2 className="w-3.5 h-3.5 mr-1.5 animate-spin" />
          {t("php.stage." + p!.stage, p!.stage)}
        </Button>
      );
    }
    if (v.update_available) {
      return (
        <Button size="sm" disabled={operationInProgress} onClick={() => handleDownload(v.version)}>
          <Download className="w-3.5 h-3.5 mr-1.5" />
          {t("php.updateTo", "Update to {{version}}", { version: v.latest_version })}
        </Button>
      );
    }
    if (v.security_update_required) {
      return <Button disabled size="sm" variant="outline">{t("php.updateRequired", "Update required")}</Button>;
    }
    if (v.is_active) {
      return (
        <Button disabled size="sm" variant="secondary">
          <Check className="w-3.5 h-3.5 mr-1.5" />
          {t("php.activeVersion", "Default")}
        </Button>
      );
    }
    if (v.installed) {
      return (
        <Button size="sm" disabled={operationInProgress} onClick={() => handleActivate(v.version)}>
          <Check className="w-3.5 h-3.5 mr-1.5" />
          {t("php.activate", "Set as default")}
        </Button>
      );
    }
    return (
      <Button
        variant="outline"
        size="sm"
        disabled={operationInProgress || !v.latest_version}
        onClick={() => handleDownload(v.version)}
      >
        <Download className="w-3.5 h-3.5 mr-1.5" />
        {v.latest_version ? t("php.downloadVersion", "Download {{version}}", { version: v.latest_version }) : t("php.releaseUnavailable", "Release unavailable")}
      </Button>
    );
  };

  return (
    <motion.div
      initial={{ opacity: 0, y: 8 }}
      animate={{ opacity: 1, y: 0 }}
      transition={{ duration: 0.2 }}
    >
      {pins.length > 0 && (
        <Card className="mb-4 border-destructive/50">
          <CardHeader>
            <CardTitle className="flex items-center gap-2 text-base">
              <AlertTriangle className="h-4 w-4 text-destructive" />
              {t("php.pinsTitle", "Projects need a supported PHP version")}
            </CardTitle>
            <CardDescription>
              {t(
                "php.pinsDescription",
                "These projects are pinned to a PHP branch this version no longer offers. An enabled project with an unsupported pin prevents Apache from starting for every site.",
              )}
            </CardDescription>
          </CardHeader>
          <CardContent className="space-y-3">
            {pins.map((pin) => (
              <div
                key={pin.projectId}
                className="flex flex-wrap items-center justify-between gap-2 rounded-md border p-3"
              >
                <div className="min-w-0">
                  <div className="flex items-center gap-2">
                    <span className="font-medium">{pin.domain}</span>
                    <Badge variant="outline" className="font-mono">
                      PHP {pin.branch}
                    </Badge>
                    {pin.blocksApache && (
                      <Badge variant="destructive">
                        {t("php.pinBlocksApache", "Blocks Apache")}
                      </Badge>
                    )}
                  </div>
                  <p className="mt-1 text-sm text-muted-foreground">
                    {pin.message}
                  </p>
                </div>
                {(blockers.length === 0 || (blockers.length === 1 && pin.blocksApache)) && <div className="flex shrink-0 gap-2">
                  <Button
                    size="sm"
                    disabled={repairing !== null}
                    onClick={() => repairPin([pin], BUNDLED_DEFAULT_VERSION)}
                  >
                    {repairing === pin.projectId && (
                      <Loader2 className="mr-1.5 h-3.5 w-3.5 animate-spin" />
                    )}
                    {t("php.pinUseBundled", "Use PHP {{version}}", {
                      version: BUNDLED_DEFAULT_VERSION,
                    })}
                  </Button>
                  <Button
                    size="sm"
                    variant="outline"
                    disabled={repairing !== null}
                    onClick={() => repairPin([pin], null)}
                  >
                    {t("php.pinInherit", "Inherit default")}
                  </Button>
                </div>}
              </div>
            ))}
            {blockers.length > 1 && (
              <Button disabled={repairing !== null} onClick={() => repairPin(blockers, BUNDLED_DEFAULT_VERSION)}>
                {t("php.repairBlockingPins", { count: blockers.length, version: BUNDLED_DEFAULT_VERSION })}
              </Button>
            )}
          </CardContent>
        </Card>
      )}
      <Card>
        <CardHeader>
          <div className="flex items-center justify-between">
            <div>
              <CardTitle className="flex items-center gap-2">
                {t("php.title", "PHP Version Manager")}
                {versions.length > 0 && <Badge variant="outline" className="font-mono">
                  {currentVersion}
                </Badge>}
                {currentFullVersion && <span className="text-sm font-normal text-muted-foreground">{currentFullVersion}</span>}
              </CardTitle>
              <CardDescription>
                {t(
                  "php.versionDescription",
                  "PHP 8.3 ships with DevStackBox. Other versions are downloaded on demand from downloads.php.net and installed alongside it.",
                )}
              </CardDescription>
            </div>
            <Button
              variant="outline"
              size="sm"
              onClick={() => { void loadVersions(true); void loadPins(); }}
              disabled={loading}
            >
              <RefreshCw
                className={`h-4 w-4 mr-2 ${loading ? "animate-spin" : ""}`}
              />
              {t("actions.refresh", "Refresh")}
            </Button>
          </div>
        </CardHeader>
        <CardContent>
          <p className="mb-3 text-sm text-muted-foreground">{t("php.defaultScope", "The default version is used by the PHP command and projects set to inherit it. Projects pinned to another installed version keep their selection.")}</p>
          <p className="mb-3 text-sm text-muted-foreground">
            {t("php.securityUpdateHint", "Keep every installed PHP branch updated, including versions pinned to projects. Stop Apache and close PHP terminals before updating; start Apache again afterward.")}
          </p>
          <div className="flex flex-col gap-1">
            {versions.map((v, index) => {
              const notes = BRANCH_NOTES[v.version];
              const p = progress[v.version];
              const isDownloading = isDownloadingStage(p);
              const vResolved = v;
              return (
                <motion.div
                  key={v.version}
                  initial={{ opacity: 0, x: -8 }}
                  animate={{ opacity: 1, x: 0 }}
                  transition={{ duration: 0.15, delay: index * 0.04 }}
                  className={`flex items-center gap-3 rounded-lg border px-3 py-2.5 ${
                    vResolved.is_active
                      ? "border-primary bg-primary/5"
                      : "bg-card"
                  }`}
                >
                  {/* Left: version + description */}
                  <div className="min-w-0 flex-1">
                    <div className="flex flex-wrap items-center gap-1.5">
                      <span className="font-semibold text-sm">
                        PHP {v.version}
                      </span>
                      {(v.installed_version || (!v.installed && v.latest_version)) && (
                        <Badge variant="outline" className="font-mono text-xs">
                          {v.installed_version ?? v.latest_version}
                        </Badge>
                      )}
                      {v.end_of_life && <Badge variant="destructive">{t("php.endOfLife", "End of life")}</Badge>}
                      {v.security_update_required && !v.end_of_life && <Badge variant="destructive">{t("php.securityUpdate", "Security update required")}</Badge>}
                      {v.version === BUNDLED_DEFAULT_VERSION && (
                        <Badge variant="outline" className="text-xs h-4 px-1">
                          {t("php.bundled", "Bundled")}
                        </Badge>
                      )}
                      {renderStatusBadge(vResolved)}
                    </div>
                    {notes && (
                      <p className="text-xs text-muted-foreground mt-0.5 leading-tight">
                        {notes.description}
                      </p>
                    )}
                    {v.installed && !v.installed_version && <p className="text-xs text-destructive mt-1">{t("php.versionUnknown", "Installed patch version could not be read.")}</p>}
                    {v.end_of_life && <p className="text-xs text-destructive mt-1">{t("php.endOfLifeHint", "This branch no longer receives upstream security releases. It stays available for legacy projects, but move projects to a supported branch when you can.")}</p>}
                    {v.release_error && <div className="text-xs text-muted-foreground mt-1"><p>{t("php.releaseCheckFailed", "Could not check for a patched release. Refresh to retry.")}</p><p className="mt-1 break-words select-text">{v.release_error}</p></div>}
                    {isDownloading && (
                      <div className="mt-1.5 space-y-0.5">
                        <Progress value={p?.percent ?? 0} className="h-1.5" />
                        <p className="text-xs text-muted-foreground">
                          {p?.message ?? t("php.stage." + p!.stage, p!.stage)}
                          {p?.total && p.total > 0 && p.stage === "downloading"
                            ? ` (${p.percent}%)`
                            : ""}
                        </p>
                      </div>
                    )}
                    {p?.stage === "error" && (
                      <p className="text-xs text-destructive mt-1">
                        {p.message}
                      </p>
                    )}
                  </div>

                  {/* Right: action button */}
                  <div className="shrink-0">{renderAction(vResolved)}</div>
                </motion.div>
              );
            })}
          </div>
        </CardContent>
      </Card>
    </motion.div>
  );
}

export default PhpVersionsPage;
