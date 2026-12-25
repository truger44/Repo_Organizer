const GITHUB_WEB_PREFIX = /^(?:https?:\/\/)?(?:www\.)?github\.com\//i;

/** Strip a pasted GitHub website prefix so the field keeps owner/repo. */
export function stripGithubWebPrefix(raw: string): string {
  return raw.trim().replace(GITHUB_WEB_PREFIX, "");
}
