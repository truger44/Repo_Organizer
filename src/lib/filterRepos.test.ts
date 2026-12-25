import { describe, expect, it } from "vitest";
import { filterRepos } from "./filterRepos";
import type { Category, Repository } from "./types";

function repo(partial: Partial<Repository> & Pick<Repository, "id" | "name">): Repository {
  return {
    category_id: null,
    owner: "octocat",
    remote_url: "https://github.com/octocat/Hello-World.git",
    local_path: "C:\\ws\\Hello-World",
    notes: "",
    is_bookmarked: false,
    date_added: "2026-01-01T00:00:00Z",
    last_opened: null,
    last_modified: null,
    path_exists: true,
    ...partial,
  };
}

const cats: Category[] = [
  {
    id: "c1",
    parent_id: null,
    name: "Game Development",
    slug: "Game-Development",
    color: null,
    icon: null,
    sort_order: 0,
  },
  {
    id: "c2",
    parent_id: "c1",
    name: "Texturing",
    slug: "Texturing",
    color: null,
    icon: null,
    sort_order: 0,
  },
];

const repos: Repository[] = [
  repo({ id: "r1", name: "Hello-World", notes: "sample notes here" }),
  repo({
    id: "r2",
    name: "SvelteKit",
    owner: "sveltejs",
    remote_url: "https://github.com/sveltejs/kit.git",
    category_id: "c2",
  }),
  repo({
    id: "r3",
    name: "hidden",
    owner: "other",
    remote_url: "https://github.com/other/hidden.git",
    category_id: "c1",
  }),
];

describe("filterRepos", () => {
  it("returns all repos when query is empty or whitespace", () => {
    expect(filterRepos(repos, "", cats)).toEqual(repos);
    expect(filterRepos(repos, "   ", cats)).toEqual(repos);
  });

  it("matches name case-insensitively", () => {
    expect(filterRepos(repos, "hello", cats).map((r) => r.id)).toEqual(["r1"]);
    expect(filterRepos(repos, "HELLO-world", cats).map((r) => r.id)).toEqual(["r1"]);
  });

  it("matches owner", () => {
    expect(filterRepos(repos, "sveltejs", cats).map((r) => r.id)).toEqual(["r2"]);
  });

  it("matches remote_url", () => {
    expect(filterRepos(repos, "other/hidden", cats).map((r) => r.id)).toEqual(["r3"]);
  });

  it("matches notes", () => {
    expect(filterRepos(repos, "SAMPLE NOTES", cats).map((r) => r.id)).toEqual(["r1"]);
  });

  it("matches category name", () => {
    expect(filterRepos(repos, "texturing", cats).map((r) => r.id)).toEqual(["r2"]);
  });

  it("matches parent category name for nested repos", () => {
    expect(filterRepos(repos, "game development", cats).map((r) => r.id)).toEqual(["r2", "r3"]);
  });

  it("matches Uncategorized label", () => {
    expect(filterRepos(repos, "uncategorized", cats).map((r) => r.id)).toEqual(["r1"]);
  });
});
