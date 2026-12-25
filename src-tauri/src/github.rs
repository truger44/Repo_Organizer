use crate::error::AppError;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RepoRef {
    pub owner: String,
    pub name: String,
    pub clone_url: String,
}

fn parse_err(message: impl Into<String>) -> AppError {
    AppError::new("INVALID_REPO", message)
}

/// Normalize input: trim, then strip trailing `/` and a trailing `.git` suffix.
fn normalize(input: &str) -> String {
    let mut s = input.trim().to_string();
    loop {
        let without_slash = s.trim_end_matches('/');
        let next = if without_slash.len() >= 4
            && without_slash[without_slash.len() - 4..].eq_ignore_ascii_case(".git")
        {
            &without_slash[..without_slash.len() - 4]
        } else {
            without_slash
        };
        if next == s {
            break;
        }
        s = next.to_string();
    }
    s
}

fn is_github_host(host: &str) -> bool {
    host.eq_ignore_ascii_case("github.com")
}

/// Strip a pasted GitHub website prefix, case-insensitive.
/// `https://github.com/owner/repo` and `github.com/owner/repo` become `owner/repo`.
fn strip_github_web_prefix(s: &str) -> &str {
    let lower = s.to_ascii_lowercase();
    const PREFIXES: [&str; 6] = [
        "https://www.github.com/",
        "http://www.github.com/",
        "https://github.com/",
        "http://github.com/",
        "www.github.com/",
        "github.com/",
    ];
    for prefix in PREFIXES {
        if lower.starts_with(prefix) {
            return &s[prefix.len()..];
        }
    }
    s
}

fn valid_segment(s: &str) -> bool {
    if s == "." || s == ".." {
        return false;
    }
    !s.is_empty()
        && s.chars()
            .all(|c| c.is_ascii_alphanumeric() || c == '_' || c == '.' || c == '-')
}

fn split_owner_name(path: &str) -> Result<(String, String), AppError> {
    let parts: Vec<&str> = path.split('/').filter(|p| !p.is_empty()).collect();
    if parts.len() != 2 {
        return Err(parse_err(
            "Expected owner/repo (extra path segments are not allowed)",
        ));
    }
    let owner = parts[0];
    let name = parts[1];
    if !valid_segment(owner) || !valid_segment(name) {
        return Err(parse_err("Owner and repo must match [A-Za-z0-9_.-]+"));
    }
    Ok((owner.to_string(), name.to_string()))
}

/// Extract (host, path) from http(s):// or ssh:// URLs.
fn host_and_path_from_url(s: &str) -> Result<(String, String), AppError> {
    let rest = if let Some(r) = s.strip_prefix("https://") {
        r
    } else if let Some(r) = s.strip_prefix("http://") {
        r
    } else if let Some(r) = s.strip_prefix("ssh://") {
        r
    } else {
        return Err(parse_err("Unsupported URL scheme"));
    };
    let rest = rest
        .split_once(['?', '#'])
        .map(|(head, _)| head)
        .unwrap_or(rest);
    let (authority, path) = rest
        .split_once('/')
        .ok_or_else(|| parse_err("URL is missing a path"))?;
    let hostport = authority
        .rsplit_once('@')
        .map(|(_, h)| h)
        .unwrap_or(authority);
    let host = hostport.split(':').next().unwrap_or(hostport);
    Ok((host.to_string(), path.to_string()))
}

pub fn parse_repo_input(input: &str) -> Result<RepoRef, AppError> {
    let s = normalize(input);
    let s = strip_github_web_prefix(&s);
    let s = s
        .split_once(['?', '#'])
        .map(|(head, _)| head)
        .unwrap_or(s)
        .to_string();
    if s.is_empty() {
        return Err(parse_err("Repository input is empty"));
    }

    let path = if s.starts_with("https://") || s.starts_with("http://") || s.starts_with("ssh://") {
        let (host, path) = host_and_path_from_url(&s)?;
        if !is_github_host(&host) {
            return Err(parse_err("Only GitHub hosts are supported"));
        }
        path
    } else if let Some(rest) = s.strip_prefix("git@") {
        let (host, path) = rest
            .split_once(':')
            .ok_or_else(|| parse_err("Invalid SSH GitHub URL"))?;
        if !is_github_host(host) {
            return Err(parse_err("Only GitHub hosts are supported"));
        }
        path.to_string()
    } else if s.contains("://") {
        return Err(parse_err("Only GitHub hosts are supported"));
    } else {
        s.clone()
    };

    let (owner, name) = split_owner_name(&path)?;
    let clone_url = format!("https://github.com/{owner}/{name}.git");
    Ok(RepoRef {
        owner,
        name,
        clone_url,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parse_repo_input_accepts_github_forms() {
        let cases = [
            ("https://github.com/owner/repo", "owner", "repo"),
            ("http://github.com/owner/repo", "owner", "repo"),
            ("git@github.com:owner/repo.git", "owner", "repo"),
            ("ssh://git@github.com/owner/repo.git", "owner", "repo"),
            ("owner/repo", "owner", "repo"),
            ("  owner/repo  ", "owner", "repo"),
            ("https://github.com/owner/repo/", "owner", "repo"),
            ("https://github.com/owner/repo.git", "owner", "repo"),
            (
                "https://github.com/octocat/Hello-World",
                "octocat",
                "Hello-World",
            ),
            (
                "git@github.com:octo_cat/Hello.World.git",
                "octo_cat",
                "Hello.World",
            ),
            ("github.com/owner/repo", "owner", "repo"),
            ("GitHub.com/owner/repo", "owner", "repo"),
            ("https://GitHub.com/owner/repo", "owner", "repo"),
            ("HTTPS://GITHUB.COM/owner/repo.git", "owner", "repo"),
            ("github.com/octocat/Hello-World", "octocat", "Hello-World"),
        ];
        for (input, owner, name) in cases {
            let r = parse_repo_input(input)
                .unwrap_or_else(|e| panic!("expected Ok for {input:?}: {e}"));
            assert_eq!(r.owner, owner, "owner for {input:?}");
            assert_eq!(r.name, name, "name for {input:?}");
            assert_eq!(
                r.clone_url,
                format!("https://github.com/{owner}/{name}.git"),
                "clone_url for {input:?}"
            );
        }
    }

    #[test]
    fn parse_repo_input_rejects_invalid() {
        let cases = [
            "",
            "   ",
            "https://gitlab.com/a/b",
            "not-a-repo",
            "owner/repo/extra",
            "owner/repo$",
            "https://github.com/owner/repo/issues",
            "git@gitlab.com:a/b.git",
            "octocat/.",
            "octocat/..",
            "octocat/foo\\bar",
            "./Hello-World",
        ];
        for input in cases {
            assert!(
                parse_repo_input(input).is_err(),
                "expected Err for {input:?}"
            );
        }
    }

    #[test]
    fn parse_repo_input_rejects_dot_and_dotdot_names() {
        for input in ["octocat/.", "octocat/..", "./repo", "../repo"] {
            let err = parse_repo_input(input).unwrap_err();
            assert_eq!(err.code, "INVALID_REPO", "{input}");
        }
    }
}
