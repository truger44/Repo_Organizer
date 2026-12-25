import { open } from "@tauri-apps/plugin-dialog";
import {
  checkGit,
  deleteFromDisk,
  getSettings,
  listCategories,
  listRepositories,
  moveRepository,
  gitStatus,
  openEditor,
  openFileManager,
  openRemote,
  openTerminal,
  readReadme,
  refreshPathExistence,
  removeFromLibrary,
  setBookmarked,
  setPreferredTerminal,
  setWorkspaceRoot,
  type Category,
  type GitCheck,
  type GitStatus,
  type Repository,
  type Settings,
} from "./api";

export const REPO_DRAG_MIME = "application/x-repoorganizer-repo";

export const app = $state({
  settings: null as Settings | null,
  git: null as GitCheck | null,
  categories: [] as Category[],
  repositories: [] as Repository[],
  /** `null` is the virtual Uncategorized row. */
  selectedCategoryId: null as string | null,
  selectedRepoId: null as string | null,
  searchQuery: "",
  readme: null as string | null,
  readmeLoading: false,
  terminalError: null as string | null,
  actionError: null as string | null,
  gitStatuses: {} as Record<string, GitStatus>,
  moveError: null as string | null,
  selectMode: false,
  selectedIds: [] as string[],
  deleteError: null as string | null,
  contextMenu: null as { repoId: string; x: number; y: number } | null,
});

export function openRepoContextMenu(repoId: string, x: number, y: number): void {
  app.contextMenu = { repoId, x, y };
}

export function closeRepoContextMenu(): void {
  app.contextMenu = null;
}

function messageOf(e: unknown): string {
  if (e && typeof e === "object" && "message" in e) {
    const msg = (e as { message: unknown }).message;
    if (typeof msg === "string") return msg;
  }
  return String(e);
}

let readmeSeq = 0;

export async function loadSettings(): Promise<void> {
  app.settings = await getSettings();
}

export async function loadGit(): Promise<void> {
  app.git = await checkGit();
}

export async function loadCategories(): Promise<void> {
  app.categories = await listCategories();
}

export async function loadRepositories(): Promise<void> {
  app.repositories = await listRepositories();
}

const gitStatusInflight = new Set<string>();

export async function loadGitStatus(id: string): Promise<void> {
  if (gitStatusInflight.has(id)) return;
  if (Object.hasOwn(app.gitStatuses, id)) return;
  gitStatusInflight.add(id);
  try {
    app.gitStatuses[id] = await gitStatus(id);
  } catch {
    app.gitStatuses[id] = "unknown";
  } finally {
    gitStatusInflight.delete(id);
  }
}

export async function loadPathExistence(): Promise<void> {
  app.repositories = await refreshPathExistence();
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
  const reposP = loadRepositories().catch(() => {
    /* repo list is optional until the pane is used */
  });
  await Promise.all([settingsP, gitP, catsP, reposP]);
  await loadPathExistence().catch(() => {
    /* path_exists batch refresh is best-effort */
  });
}

export async function selectRepository(id: string): Promise<void> {
  app.selectedRepoId = id;
  app.terminalError = null;
  const seq = ++readmeSeq;
  app.readmeLoading = true;
  app.readme = null;
  try {
    const text = await readReadme(id);
    if (seq !== readmeSeq) return;
    app.readme = text;
    await loadRepositories().catch(() => {
      /* path_exists refresh is best-effort */
    });
  } catch {
    if (seq !== readmeSeq) return;
    app.readme = null;
  } finally {
    if (seq === readmeSeq) app.readmeLoading = false;
  }
}

export async function applyWorkspaceRoot(path: string): Promise<Settings> {
  const next = await setWorkspaceRoot(path);
  app.settings = next;
  return next;
}

/** Folder picker; no-op if the user cancels. */
export async function chooseWorkspaceFolder(): Promise<Settings | null> {
  const selected = await open({ directory: true, multiple: false });
  if (typeof selected !== "string" || selected === "") return null;
  return applyWorkspaceRoot(selected);
}

export async function applyPreferredTerminal(cmd: string): Promise<Settings> {
  const next = await setPreferredTerminal(cmd);
  app.settings = next;
  return next;
}

export async function openRepoTerminal(id: string): Promise<void> {
  app.terminalError = null;
  app.actionError = null;
  try {
    await openTerminal(id);
    await loadRepositories().catch(() => {
      /* last_opened refresh is best-effort */
    });
  } catch (e) {
    app.terminalError = messageOf(e);
  }
}

async function runOpener(id: string, fn: (id: string) => Promise<void>): Promise<void> {
  app.actionError = null;
  app.terminalError = null;
  try {
    await fn(id);
  } catch (e) {
    app.actionError = messageOf(e);
  }
}

export async function openRepoFileManager(id: string): Promise<void> {
  await runOpener(id, openFileManager);
}

export async function openRepoEditor(id: string): Promise<void> {
  await runOpener(id, openEditor);
}

export async function openRepoRemote(id: string): Promise<void> {
  await runOpener(id, openRemote);
}

function replaceRepo(updated: Repository): void {
  const i = app.repositories.findIndex((r) => r.id === updated.id);
  if (i >= 0) {
    app.repositories[i] = updated;
  } else {
    app.repositories.push(updated);
  }
}

const bookmarkInFlight = new Map<string, Promise<void>>();

export async function setRepoBookmarked(id: string, bookmarked: boolean): Promise<void> {
  const existing = bookmarkInFlight.get(id);
  if (existing) return existing;
  const work = persistBookmark(id, bookmarked).finally(() => {
    if (bookmarkInFlight.get(id) === work) bookmarkInFlight.delete(id);
  });
  bookmarkInFlight.set(id, work);
  return work;
}

async function persistBookmark(id: string, bookmarked: boolean): Promise<void> {
  const i = app.repositories.findIndex((r) => r.id === id);
  const prev = i >= 0 ? app.repositories[i].is_bookmarked : null;
  if (i >= 0) {
    app.repositories[i] = { ...app.repositories[i], is_bookmarked: bookmarked };
  }
  try {
    replaceRepo(await setBookmarked(id, bookmarked));
  } catch (e) {
    if (i >= 0 && prev !== null) {
      const j = app.repositories.findIndex((r) => r.id === id);
      if (j >= 0) {
        app.repositories[j] = { ...app.repositories[j], is_bookmarked: prev };
      }
    }
    throw e;
  }
}

export async function moveRepoToCategory(
  id: string,
  categoryId: string | null,
): Promise<Repository> {
  app.moveError = null;
  try {
    const updated = await moveRepository(id, categoryId);
    replaceRepo(updated);
    return updated;
  } catch (e) {
    app.moveError = messageOf(e);
    throw e;
  }
}

export function enterSelectMode(): void {
  app.selectMode = true;
  app.selectedIds = [];
  app.deleteError = null;
}

export function exitSelectMode(): void {
  app.selectMode = false;
  app.selectedIds = [];
  app.deleteError = null;
}

export function toggleRepoSelected(id: string): void {
  if (app.selectedIds.includes(id)) {
    app.selectedIds = app.selectedIds.filter((x) => x !== id);
  } else {
    app.selectedIds = [...app.selectedIds, id];
  }
}

function succeededOf(e: unknown): string[] {
  if (e && typeof e === "object" && "succeeded" in e) {
    const ids = (e as { succeeded: unknown }).succeeded;
    if (Array.isArray(ids)) return ids.filter((x): x is string => typeof x === "string");
  }
  return [];
}

function dropDeleted(ids: string[]): void {
  const gone = new Set(ids);
  app.repositories = app.repositories.filter((r) => !gone.has(r.id));
  app.selectedIds = app.selectedIds.filter((id) => !gone.has(id));
  if (app.selectedRepoId && gone.has(app.selectedRepoId)) {
    app.selectedRepoId = null;
    app.readme = null;
    app.readmeLoading = false;
  }
}

async function afterBulkDelete(ids: string[]): Promise<void> {
  dropDeleted(ids);
  await loadRepositories().catch(() => {
    /* list refresh is best-effort after local drop */
  });
}

export async function removeReposFromLibrary(ids: string[]): Promise<string[]> {
  app.deleteError = null;
  const succeeded = await removeFromLibrary(ids);
  await afterBulkDelete(succeeded);
  exitSelectMode();
  return succeeded;
}

export async function deleteReposFromDisk(ids: string[]): Promise<string[]> {
  app.deleteError = null;
  try {
    const succeeded = await deleteFromDisk(ids);
    await afterBulkDelete(succeeded);
    exitSelectMode();
    return succeeded;
  } catch (e) {
    const succeeded = succeededOf(e);
    if (succeeded.length) {
      await afterBulkDelete(succeeded);
    }
    app.deleteError = messageOf(e);
    throw e;
  }
}
