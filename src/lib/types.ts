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
