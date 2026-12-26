import { Plug, Settings as SettingsIcon, HardDriveDownload } from "lucide-react";
import { useTranslation } from "react-i18next";
import { ServiceWorkspaceLayout } from "@/components/service-workspace-layout";
import { ServiceWorkspaceHeader } from "@/components/service-workspace-header";
import { ROUTES } from "@/lib/routes";
import { MCP_RELEASE_ENABLED } from "@/lib/release";

export function SettingsLayout() {
  const { t } = useTranslation();

  const tabs = [
    {
      to: ROUTES.settings.path,
      label: t("settings.tabs.general", "General"),
      icon: SettingsIcon,
      end: true,
    },
    {
      to: ROUTES.settingsBackup.path,
      label: t("navigation.backup", "Backup & Restore"),
      icon: HardDriveDownload,
    },
    {
      to: ROUTES.settingsXampp.path,
      label: t("navigation.xamppImport", "Import from XAMPP"),
      icon: HardDriveDownload,
    },
    // Withheld this release; the Rust commands refuse regardless.
    ...(MCP_RELEASE_ENABLED
      ? [{ to: ROUTES.settingsMcp.path, label: t("navigation.mcp"), icon: Plug }]
      : []),
  ];

  return (
    <ServiceWorkspaceLayout
      tabs={tabs}
      header={
        <ServiceWorkspaceHeader
          icon={SettingsIcon}
          title={t("navigation.settings", "Settings")}
          description={t(
            "localMcp.settings",
            "App preferences, backups, migration and AI access.",
          )}
        />
      }
    />
  );
}

export default SettingsLayout;
