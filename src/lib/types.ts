export type Settings = {
  workspace_root: string | null;
  preferred_terminal: string;
};

export type GitCheck = {
  present: boolean;
  version: string | null;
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
