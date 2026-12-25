import { checkGit, getSettings, setWorkspaceRoot, type GitCheck, type Settings } from "./api";

export const app = $state({
  settings: null as Settings | null,
  git: null as GitCheck | null,
});

export async function loadSettings(): Promise<void> {
  app.settings = await getSettings();
}

export async function loadGit(): Promise<void> {
  app.git = await checkGit();
}

export async function loadApp(): Promise<void> {
  const settingsP = loadSettings().catch(() => {
    /* settings failure must not invent a GitCheck */
  });
  const gitP = loadGit().catch(() => {
    /* only a GitCheck payload may mark git missing */
  });
  await Promise.all([settingsP, gitP]);
}

export async function applyWorkspaceRoot(path: string): Promise<Settings> {
  const next = await setWorkspaceRoot(path);
  app.settings = next;
  return next;
}
