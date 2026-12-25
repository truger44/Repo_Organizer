import { invoke } from "@tauri-apps/api/core";
import type {
  AppearingPosition,
  Category,
  CustomEditorView,
  EditorInfo,
  GitCheck,
  GitStatus,
  RepoUpdate,
  Repository,
  Settings,
} from "./types";

export type {
  AppearingPosition,
  Category,
  CustomEditorView,
  EditorInfo,
  GitCheck,
  GitStatus,
  RepoUpdate,
  Repository,
  Settings,
} from "./types";

export function getSettings(): Promise<Settings> {
  return invoke("get_settings");
}

export function setWorkspaceRoot(path: string): Promise<Settings> {
  return invoke("set_workspace_root", { path });
}

export function setPreferredTerminal(cmd: string): Promise<Settings> {
  return invoke("set_preferred_terminal", { cmd });
}

export function setMarkdownFontSize(size: number): Promise<Settings> {
  return invoke("set_markdown_font_size", { size });
}

export function setAppearingPosition(position: AppearingPosition): Promise<Settings> {
  return invoke("set_appearing_position", { position });
}

export function checkGit(): Promise<GitCheck> {
  return invoke("check_git");
}

export function listCategories(): Promise<Category[]> {
  return invoke("list_categories");
}

export function createCategory(
  parentId: string | null,
  name: string,
  color?: string | null,
  icon?: string | null,
): Promise<Category> {
  return invoke("create_category", { parentId, name, color: color ?? null, icon: icon ?? null });
}

export function renameCategory(id: string, name: string): Promise<Category> {
  return invoke("rename_category", { id, name });
}

export function recolorCategory(id: string, color: string | null): Promise<Category> {
  return invoke("recolor_category", { id, color });
}

export function setCategoryIcon(id: string, icon: string | null): Promise<Category> {
  return invoke("set_category_icon", { id, icon });
}

export function reorderCategories(parentId: string | null, orderedIds: string[]): Promise<void> {
  return invoke("reorder_categories", { parentId, orderedIds });
}

export function deleteCategory(id: string): Promise<void> {
  return invoke("delete_category", { id });
}

export function addRepository(
  input: string,
  categoryId: string | null,
): Promise<Repository> {
  return invoke("add_repository", { input, categoryId });
}

export function cancelClone(): Promise<void> {
  return invoke("cancel_clone");
}

export function listRepositories(): Promise<Repository[]> {
  return invoke("list_repositories");
}

export function refreshPathExistence(): Promise<Repository[]> {
  return invoke("refresh_path_existence");
}

export function readReadme(id: string): Promise<string | null> {
  return invoke("read_readme", { id });
}

export function openTerminal(id: string): Promise<void> {
  return invoke("open_terminal", { id });
}

export function gitStatus(id: string): Promise<GitStatus> {
  return invoke("git_status", { id });
}

export function checkForUpdate(id: string): Promise<RepoUpdate> {
  return invoke("check_for_update", { id });
}

export function openFileManager(id: string): Promise<void> {
  return invoke("open_file_manager", { id });
}

export function openEditor(id: string, editorId: string): Promise<void> {
  return invoke("open_editor", { id, editorId });
}

export function listEditors(): Promise<EditorInfo[]> {
  return invoke("list_editors");
}

export function listCustomEditors(): Promise<CustomEditorView[]> {
  return invoke("list_custom_editors");
}

export function addCustomEditor(path: string, name?: string | null): Promise<CustomEditorView> {
  return invoke("add_custom_editor", { path, name: name ?? null });
}

export function removeCustomEditor(id: string): Promise<void> {
  return invoke("remove_custom_editor", { id });
}

export function openRemote(id: string): Promise<void> {
  return invoke("open_remote", { id });
}

export function recordOpened(id: string): Promise<Repository> {
  return invoke("record_opened", { id });
}

export function setBookmarked(id: string, bookmarked: boolean): Promise<Repository> {
  return invoke("set_bookmarked", { id, bookmarked });
}

export function moveRepository(
  id: string,
  categoryId: string | null,
): Promise<Repository> {
  return invoke("move_repository", { id, categoryId });
}

export function removeFromLibrary(ids: string[]): Promise<string[]> {
  return invoke("remove_from_library", { ids });
}

export function deleteFromDisk(ids: string[]): Promise<string[]> {
  return invoke("delete_from_disk", { ids });
}
