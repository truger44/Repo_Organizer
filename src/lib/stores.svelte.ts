import {
  checkGit,
  getSettings,
  listCategories,
  setWorkspaceRoot,
  type Category,
  type GitCheck,
  type Settings,
} from "./api";

export const app = $state({
  settings: null as Settings | null,
  git: null as GitCheck | null,
  categories: [] as Category[],
  /** `null` is the virtual Uncategorized row. */
  selectedCategoryId: null as string | null,
});

export async function loadSettings(): Promise<void> {
  app.settings = await getSettings();
}

export async function loadGit(): Promise<void> {
  app.git = await checkGit();
}

export async function loadCategories(): Promise<void> {
  app.categories = await listCategories();
}

export async function loadApp(): Promise<void> {
  const settingsP = loadSettings().catch(() => {
    /* settings failure must not invent a GitCheck */
  });
  const gitP = loadGit().catch(() => {
    /* only a GitCheck payload may mark git missing */
  });
  const catsP = loadCategories().catch(() => {
    /* category list is optional until the pane is used */
  });
  await Promise.all([settingsP, gitP, catsP]);
}

export async function applyWorkspaceRoot(path: string): Promise<Settings> {
  const next = await setWorkspaceRoot(path);
  app.settings = next;
  return next;
}
