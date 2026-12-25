import type { Category, Repository } from "./types";

const UNCATEGORIZED = "Uncategorized";

export function categoryPath(categories: Category[], categoryId: string | null): string {
  if (!categoryId) return UNCATEGORIZED;
  const byId = new Map(categories.map((c) => [c.id, c]));
  const parts: string[] = [];
  const seen = new Set<string>();
  let cur: string | null = categoryId;
  while (cur && !seen.has(cur)) {
    seen.add(cur);
    const c = byId.get(cur);
    if (!c) break;
    parts.unshift(c.name);
    cur = c.parent_id;
  }
  return parts.length ? parts.join(" / ") : UNCATEGORIZED;
}

export function filterRepos(
  repos: Repository[],
  query: string,
  categories: Category[],
): Repository[] {
  const q = query.trim().toLowerCase();
  if (!q) return repos;
  return repos.filter((r) => {
    const cat = categoryPath(categories, r.category_id).toLowerCase();
    return (
      r.name.toLowerCase().includes(q) ||
      r.owner.toLowerCase().includes(q) ||
      r.remote_url.toLowerCase().includes(q) ||
      r.notes.toLowerCase().includes(q) ||
      cat.includes(q)
    );
  });
}
