import { invoke } from "@tauri-apps/api/core";
import type { GitCheck, Settings } from "./types";

export type { GitCheck, Settings } from "./types";

export function getSettings(): Promise<Settings> {
  return invoke("get_settings");
}

export function setWorkspaceRoot(path: string): Promise<Settings> {
  return invoke("set_workspace_root", { path });
}

export function setPreferredTerminal(cmd: string): Promise<Settings> {
  return invoke("set_preferred_terminal", { cmd });
}

export function checkGit(): Promise<GitCheck> {
  return invoke("check_git");
}
