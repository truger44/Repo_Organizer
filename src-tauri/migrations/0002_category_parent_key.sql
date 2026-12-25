-- COALESCE unique keys so root rows (parent_id IS NULL) are unique by name/slug.
ALTER TABLE categories ADD COLUMN parent_key TEXT GENERATED ALWAYS AS (COALESCE(parent_id, '')) VIRTUAL;

CREATE UNIQUE INDEX IF NOT EXISTS idx_categories_parent_key_name ON categories(parent_key, name);
CREATE UNIQUE INDEX IF NOT EXISTS idx_categories_parent_key_slug ON categories(parent_key, slug);
