//! The project a folder belongs to. See docs/DESIGN.md, section 2.

use std::fs;
use std::path::{Path, PathBuf};

/// Sessions in the home folder or in a throw-away folder do not belong to a project.
pub const NONE: &str = "no project";

/// The repository's first remote, such as `github.com/owner/name`, or else the name of the folder.
pub fn name(folder: &Path) -> String {
    let Some((root, git)) = repository(folder) else { return plain(folder, std::env::home_dir().as_deref()) };
    let config = fs::read_to_string(git.join("config")).unwrap_or_default();
    first_remote(&config).unwrap_or_else(|| last(&root))
}

/// The main folder of the repository around `folder`, and its git folder.
fn repository(folder: &Path) -> Option<(PathBuf, PathBuf)> {
    // Some people keep their settings in a repository that is their whole home folder.
    let home = std::env::home_dir();
    let mut inside = folder.ancestors().take_while(|folder| Some(*folder) != home.as_deref());
    let root = inside.find(|folder| folder.join(".git").exists())?;
    let git = root.join(".git");
    if git.is_dir() {
        return Some((root.to_path_buf(), git));
    }
    // In a worktree or a submodule `.git` is a file that says where the git folder is.
    let link = fs::read_to_string(&git).ok()?;
    let git = root.join(link.trim().strip_prefix("gitdir:")?.trim());
    // A worktree's git folder says where the shared one is, which is in the main folder.
    let Ok(common) = fs::read_to_string(git.join("commondir")) else { return Some((root.to_path_buf(), git)) };
    let common = git.join(common.trim()).canonicalize().ok()?;
    let main = if common.ends_with(".git") { common.parent()? } else { &common };
    Some((main.to_path_buf(), common))
}

fn first_remote(config: &str) -> Option<String> {
    let mut in_remote = false;
    for line in config.lines().map(str::trim) {
        if line.starts_with('[') {
            in_remote = line.to_ascii_lowercase().starts_with("[remote ");
        } else if let Some((key, url)) = line.split_once('=')
            && in_remote
            && key.trim().eq_ignore_ascii_case("url")
            && let Some(name) = remote(value(url))
        {
            return Some(name);
        }
    }
    None
}

/// A value in git's settings, without its quotes or the comment after it.
fn value(text: &str) -> &str {
    let text = text.trim();
    match text.strip_prefix('"') {
        Some(quoted) => quoted.split('"').next().unwrap_or_default(),
        None => text.split(['#', ';']).next().unwrap_or_default().trim_end(),
    }
}

/// `https://user:token@Host:443/Owner/Name.git` and `git@host:owner/name.git` as `host/owner/name`. In lower case,
/// because people write one repository in different ways. A remote that is a folder on this computer means nothing on
/// another one.
fn remote(url: &str) -> Option<String> {
    // A Windows drive letter and colon look like an SSH host.
    if Path::new(url).is_absolute() {
        return None;
    }
    let (host, path) = match url.split_once("://") {
        Some(("file", _)) => return None,
        Some((_, rest)) => rest.split_once('/')?,
        None => url.split_once(':').filter(|(host, _)| !host.contains('/'))?,
    };
    let host = host.rsplit('@').next()?.split(':').next()?;
    let path = path.trim_matches('/');
    let path = path.strip_suffix(".git").unwrap_or(path);
    (!host.is_empty() && !path.is_empty()).then(|| format!("{host}/{path}").to_lowercase())
}

/// The name of a folder that is in no repository, or no longer is.
fn plain(folder: &Path, home: Option<&Path>) -> String {
    let parts: Vec<_> = folder.iter().map(|part| part.to_string_lossy()).collect();
    // T3 Code makes a folder for each chat without a project, and one for each branch: `worktrees/<project>/<branch>`.
    if let Some(at) = parts.iter().position(|part| part == ".t3" || part == ".vixi") {
        return match (parts.get(at + 1).map(|part| part.as_ref()), parts.get(at + 2)) {
            (Some("worktrees"), Some(project)) => project.to_string(),
            _ => NONE.into(),
        };
    }
    // So do Codex, `Codex/2026-12-27/<first words>`, and the Claude app.
    let is_chat = parts
        .windows(2)
        .any(|two| two[0] == "scratch-workspaces" || two[0] == "Codex" && two[1].parse::<jiff::civil::Date>().is_ok());
    let is_temporary =
        ["/tmp", "/private/tmp", "/var/folders", "/private/var/folders"].iter().any(|top| folder.starts_with(top));
    if Some(folder) == home || is_chat || is_temporary || folder.starts_with(std::env::temp_dir()) {
        NONE.into()
    } else {
        last(folder)
    }
}

fn last(folder: &Path) -> String {
    folder.file_name().unwrap_or(folder.as_os_str()).to_string_lossy().into_owned()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_remote_has_one_name_however_it_is_written() {
        for url in [
            "https://github.com/Owner/name.git",
            "https://user:token@GitHub.com/owner/Name",
            "git@github.com:owner/Name.git",
            "ssh://git@github.com:22/owner/Name.git/",
            "github.com:owner/Name",
        ] {
            assert_eq!(remote(url).as_deref(), Some("github.com/owner/name"), "{url}");
        }
        for url in ["/srv/git/name.git", "../name", "file:///srv/name.git", "https://github.com"] {
            assert_eq!(remote(url), None, "{url}");
        }
        let local = std::env::current_dir().unwrap().join("name.git");
        assert_eq!(remote(&local.to_string_lossy()), None);
    }

    #[test]
    fn a_folder_is_named_by_its_repository() {
        let home = tempfile::tempdir().unwrap();
        let write = |path: &str, text: &str| {
            let path = home.path().join(path);
            fs::create_dir_all(path.parent().unwrap()).unwrap();
            fs::write(path, text).unwrap();
        };
        let name = |path: &str| name(&home.path().join(path));
        let config = "[core]\n\turl = no\n[remote \"local\"]\n\turl = /srv/x.git\n[remote \"up\"]\n\tURL = git@h.org:a/b.git # mine\n\
                      [remote \"origin\"]\n\turl = https://h.org/c/d\n";
        write("app/.git/config", config);
        write("app/src/main.rs", "");
        write("app/.git/worktrees/w/commondir", "../..\n");
        write("trees/w/.git", &format!("gitdir: {}/app/.git/worktrees/w\n", home.path().display()));
        write("app/lib/.git", "gitdir: ../.git/modules/lib\n");
        write("app/.git/modules/lib/config", "[remote \"origin\"]\nurl = https://h.org/lib\n");
        write("alone/.git/config", "[core]\n");
        write("alone/.git/worktrees/w/commondir", "../..");
        write("trees/x/.git", &format!("gitdir: {}/alone/.git/worktrees/w", home.path().display()));
        write("plain/notes.txt", "");

        assert_eq!(name("app"), "h.org/a/b");
        assert_eq!(name("app/src"), "h.org/a/b");
        assert_eq!(name("trees/w"), "h.org/a/b");
        assert_eq!(name("app/lib"), "h.org/lib");
        assert_eq!(name("alone"), "alone");
        assert_eq!(name("trees/x"), "alone");
        assert_eq!(name("app/deleted"), "h.org/a/b", "a folder that is gone still belongs to the repository around it");
    }

    #[test]
    fn folders_without_a_repository() {
        let plain = |folder: &str| plain(Path::new(folder), Some(Path::new("/home/me")));
        assert_eq!(plain("/home/me/thesis"), "thesis");
        assert_eq!(plain("/home/me/.t3/worktrees/shop/fix-login"), "shop");
        let chats = [
            "/home/me/.t3/scratch/2026-12-27-a-question",
            "/home/me/Documents/Codex/2026-12-27/a-question",
            "/home/me/Claude/scratch-workspaces/1/2/scratch-2026-12-27",
        ];
        for none in ["/home/me", "/tmp/x"].iter().chain(&chats) {
            assert_eq!(plain(none), NONE);
        }
    }
}
