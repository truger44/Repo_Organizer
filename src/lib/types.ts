export type AppearingPosition = "left" | "centered" | "right";

export type Settings = {
  workspace_root: string | null;
  preferred_terminal: string;
  markdown_font_size: number;
  appearing_position: AppearingPosition;
};

export type EditorSource = "catalog" | "custom";

export type EditorInfo = {
  id: string;
  name: string;
  path: string;
  source: EditorSource;
};

export type CustomEditorView = {
  id: string;
  name: string;
  path: string;
  missing: boolean;
};

export type GitCheck = {
  present: boolean;
  version: string | null;
};

export type GitStatus = "clean" | "dirty" | "ahead" | "behind" | "unknown";

export type UpdateOutcome = "up_to_date" | "updated";

export type RepoUpdate = {
  outcome: UpdateOutcome;
  behind: number;
  files: string[];
  status: GitStatus;
};

export type AppError = {
  message: string;
  code: string;
};

export type Category = {
  id: string;
  parent_id: string | null;
  name: string;
  slug: string;
  color: string | null;
  icon: string | null;
  sort_order: number;
};

export type Repository = {
  id: string;
  category_id: string | null;
  name: string;
  owner: string;
  remote_url: string;
  local_path: string;
  notes: string;
  is_bookmarked: boolean;
  date_added: string;
  last_opened: string | null;
  last_modified: string | null;
  path_exists: boolean;
};

export type CloneProgress = {
  repo: string;
  line: string;
};
