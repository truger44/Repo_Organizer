import { describe, expect, it } from "vitest";
import { stripGithubWebPrefix } from "./githubInput";

describe("stripGithubWebPrefix", () => {
  it("removes github.com/ and https://github.com/ prefixes", () => {
    expect(stripGithubWebPrefix("github.com/LocalMaxxer/LocalMaxxer")).toBe(
      "LocalMaxxer/LocalMaxxer",
    );
    expect(stripGithubWebPrefix("https://github.com/LocalMaxxer/LocalMaxxer")).toBe(
      "LocalMaxxer/LocalMaxxer",
    );
    expect(stripGithubWebPrefix("GitHub.com/owner/repo")).toBe("owner/repo");
    expect(stripGithubWebPrefix("HTTPS://GITHUB.COM/owner/repo.git")).toBe("owner/repo.git");
    expect(stripGithubWebPrefix("owner/repo")).toBe("owner/repo");
  });
});
