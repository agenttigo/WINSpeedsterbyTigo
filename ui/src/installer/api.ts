import { invoke } from "@tauri-apps/api/core";
import { listen, type UnlistenFn } from "@tauri-apps/api/event";

export type InstallerMode = "clean" | "upgrade" | "repair" | "downgrade";
export type InstallerAction = "install" | "upgrade" | "repair" | "downgrade" | "uninstall";

export interface InstallerState {
  targetVersion: string;
  installedVersion: string | null;
  mode: InstallerMode;
  installDir: string;
  canUninstall: boolean;
  helperRunning: boolean;
  payloadEmbedded: boolean;
  isWindows: boolean;
  isMockMode: boolean;
  requiresElevation: boolean;
  isElevated: boolean;
}

export interface InstallerProgressEvent {
  stage: string;
  messageHu: string;
  messageEn: string;
  percent: number;
}

export interface InstallerRunResult {
  success: boolean;
  exitCode: number;
  action: InstallerAction;
  cancelled: boolean;
  messageHu: string;
  messageEn: string;
}

const isTauri =
  typeof window !== "undefined" &&
  ("__TAURI_INTERNALS__" in window || "__TAURI__" in window);

const mockState: InstallerState = {
  targetVersion: "1.0.2",
  installedVersion: "0.5.0",
  mode: "upgrade",
  installDir: "C:\\Program Files\\WINSpeedster",
  canUninstall: true,
  helperRunning: false,
  payloadEmbedded: false,
  isWindows: false,
  isMockMode: true,
  requiresElevation: false,
  isElevated: false,
};

export const installerApi = {
  isTauri,

  async getState(): Promise<InstallerState> {
    if (!isTauri) return { ...mockState };
    return invoke<InstallerState>("get_installer_state");
  },

  async runAction(
    action: InstallerAction,
    promptVaultDelete = false
  ): Promise<InstallerRunResult> {
    if (!isTauri) {
      return {
        success: true,
        exitCode: 0,
        action,
        cancelled: false,
        messageHu: "Előnézeti mód: a művelet szimulálva sikeresen lefutott.",
        messageEn: "Preview mode: action completed in simulation.",
      };
    }
    return invoke<InstallerRunResult>("run_installer_action", {
      action,
      promptVaultDelete,
    });
  },

  async onProgress(
    handler: (evt: InstallerProgressEvent) => void
  ): Promise<UnlistenFn> {
    if (!isTauri) return () => {};
    return listen<InstallerProgressEvent>("ws-installer://progress", (event) => {
      handler(event.payload);
    });
  },

  async launchApp(): Promise<void> {
    if (!isTauri) return;
    await invoke("launch_installed_app");
  },

  async close(): Promise<void> {
    if (!isTauri) return;
    await invoke("close_installer");
  },
};
