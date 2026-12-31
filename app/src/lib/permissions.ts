import { invoke } from "@tauri-apps/api/core";
import { derived, writable } from "svelte/store";
import { isMac } from "./i18n";

export interface Permissions {
  microphone: boolean;
  accessibility: boolean;
}

export const permissions = writable<Permissions | null>(null);
export const captureReady = derived(
  permissions,
  (p) => !isMac || !!(p?.microphone && p.accessibility),
);

export function permissionStatus(): Promise<Permissions> {
  return invoke("permission_status");
}

export function configurePermission(
  permission: keyof Permissions,
  title: string,
  help: string,
): Promise<void> {
  return invoke("configure_permission", { permission, title, help });
}
