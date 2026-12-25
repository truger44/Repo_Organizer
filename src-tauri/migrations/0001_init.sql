CREATE TABLE IF NOT EXISTS settings (
  key TEXT PRIMARY KEY,
  value TEXT NOT NULL
);

CREATE TABLE IF NOT EXISTS categories (
  id TEXT PRIMARY KEY,
  parent_id TEXT NULL REFERENCES categories(id) ON DELETE RESTRICT,
  name TEXT NOT NULL,
  slug TEXT NOT NULL,
  color TEXT NULL,
  icon TEXT NULL,
  sort_order INTEGER NOT NULL DEFAULT 0,
  UNIQUE(parent_id, name),
  UNIQUE(parent_id, slug)
);

CREATE TABLE IF NOT EXISTS repositories (
  id TEXT PRIMARY KEY,
  category_id TEXT NULL REFERENCES categories(id) ON DELETE SET NULL,
  name TEXT NOT NULL,
  owner TEXT NOT NULL,
  remote_url TEXT NOT NULL,
  local_path TEXT NOT NULL UNIQUE,
  notes TEXT NOT NULL DEFAULT '',
  is_bookmarked INTEGER NOT NULL DEFAULT 0,
  date_added TEXT NOT NULL,
  last_opened TEXT NULL,
  last_modified TEXT NULL,
  path_exists INTEGER NOT NULL DEFAULT 1
);

CREATE INDEX IF NOT EXISTS idx_repos_category ON repositories(category_id);
CREATE INDEX IF NOT EXISTS idx_repos_bookmark ON repositories(is_bookmarked);
