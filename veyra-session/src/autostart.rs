//! Filtered XDG Autostart discovery with `fcitx5` supervision deduplication.

use std::{
    collections::BTreeSet,
    env, fs,
    path::{Path, PathBuf},
};

use tracing::debug;

/// Validated XDG `[Desktop Entry]` autostart target ready to spawn.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AutostartEntry {
    pub desktop_id: String,
    pub name: String,
    pub program: String,
    pub args: Vec<String>,
}

/// Resolve XDG autostart directories in priority order (`XDG_CONFIG_HOME` first).
pub fn default_autostart_dirs() -> Vec<PathBuf> {
    let mut dirs = Vec::new();
    let config_home = env::var_os("XDG_CONFIG_HOME")
        .filter(|v| !v.is_empty())
        .map(PathBuf::from)
        .or_else(|| env::var_os("HOME").map(|h| PathBuf::from(h).join(".config")));

    if let Some(home_cfg) = config_home {
        dirs.push(home_cfg.join("autostart"));
    }

    let config_dirs = env::var("XDG_CONFIG_DIRS")
        .ok()
        .filter(|v| !v.is_empty())
        .unwrap_or_else(|| "/etc/xdg".to_string());

    for dir in env::split_paths(&config_dirs) {
        dirs.push(dir.join("autostart"));
    }

    dirs
}

/// Discover runnable autostart entries across `dirs`, honoring overrides, `OnlyShowIn`,
/// `NotShowIn`, `Hidden`, `TryExec`, and optional `fcitx5` deduplication.
pub fn discover_autostart_entries(
    dirs: &[PathBuf],
    desktop_name: &str,
    skip_fcitx5: bool,
) -> Vec<AutostartEntry> {
    let mut seen_ids = BTreeSet::new();
    let mut result = Vec::new();

    for dir in dirs {
        let Ok(read_dir) = fs::read_dir(dir) else {
            continue;
        };
        let mut files: Vec<PathBuf> = read_dir
            .filter_map(|e| e.ok().map(|entry| entry.path()))
            .filter(|p| p.extension().and_then(|s| s.to_str()) == Some("desktop"))
            .collect();
        files.sort();

        for path in files {
            let Some(desktop_id) = path.file_name().and_then(|s| s.to_str()).map(String::from)
            else {
                continue;
            };
            // Higher-precedence XDG directory already defined or masked this desktop ID.
            if !seen_ids.insert(desktop_id.clone()) {
                continue;
            }
            let Ok(content) = fs::read_to_string(&path) else {
                continue;
            };
            if let Some(entry) =
                parse_desktop_entry(&desktop_id, &content, desktop_name, skip_fcitx5)
            {
                debug!(desktop_id = %entry.desktop_id, program = %entry.program, "Discovered autostart entry");
                result.push(entry);
            }
        }
    }

    result
}

fn parse_desktop_entry(
    desktop_id: &str,
    content: &str,
    desktop_name: &str,
    skip_fcitx5: bool,
) -> Option<AutostartEntry> {
    let mut in_main_section = false;
    let mut entry_type = String::new();
    let mut name = desktop_id.to_string();
    let mut hidden = false;
    let mut exec_raw = String::new();
    let mut try_exec = None;
    let mut only_show_in: Vec<String> = Vec::new();
    let mut not_show_in: Vec<String> = Vec::new();

    for raw_line in content.lines() {
        let line = raw_line.trim();
        if line.is_empty() || line.starts_with('#') {
            continue;
        }
        if line.starts_with('[') && line.ends_with(']') {
            in_main_section = line == "[Desktop Entry]";
            continue;
        }
        if !in_main_section {
            continue;
        }
        let Some((key, val)) = line.split_once('=') else {
            continue;
        };
        let key = key.trim();
        let val = val.trim();
        match key {
            "Type" => entry_type = val.to_string(),
            "Name" => name = val.to_string(),
            "Hidden" => hidden = val.eq_ignore_ascii_case("true"),
            "Exec" => exec_raw = val.to_string(),
            "TryExec" => try_exec = Some(val.to_string()),
            "OnlyShowIn" => only_show_in = split_semicolon_list(val),
            "NotShowIn" => not_show_in = split_semicolon_list(val),
            _ => {}
        }
    }

    if entry_type != "Application" || hidden || exec_raw.is_empty() {
        return None;
    }

    if !only_show_in.is_empty()
        && !only_show_in
            .iter()
            .any(|item| item.eq_ignore_ascii_case(desktop_name))
    {
        return None;
    }
    if not_show_in
        .iter()
        .any(|item| item.eq_ignore_ascii_case(desktop_name))
    {
        return None;
    }

    if let Some(te) = try_exec
        && !executable_exists(&te)
    {
        return None;
    }

    let tokens = parse_exec_tokens(&exec_raw);
    let program = tokens.first()?.clone();
    let args = tokens.into_iter().skip(1).collect();

    if skip_fcitx5 && is_fcitx_entry(desktop_id, &program) {
        debug!(
            desktop_id,
            program, "Skipping autostart fcitx5 because veyra-session supervises it"
        );
        return None;
    }

    Some(AutostartEntry {
        desktop_id: desktop_id.to_string(),
        name,
        program,
        args,
    })
}

fn split_semicolon_list(val: &str) -> Vec<String> {
    val.split(';')
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(String::from)
        .collect()
}

fn executable_exists(exec: &str) -> bool {
    let candidate = Path::new(exec);
    if candidate.is_absolute() || exec.contains('/') {
        return candidate.is_file();
    }
    let Some(path_var) = env::var_os("PATH") else {
        return false;
    };
    env::split_paths(&path_var).any(|dir| dir.join(exec).is_file())
}

fn is_fcitx_entry(desktop_id: &str, program: &str) -> bool {
    if desktop_id.to_ascii_lowercase().contains("fcitx") {
        return true;
    }
    let base = Path::new(program)
        .file_name()
        .and_then(|s| s.to_str())
        .unwrap_or(program);
    base.eq_ignore_ascii_case("fcitx5") || base.eq_ignore_ascii_case("fcitx")
}

/// Split an XDG `Exec=` string into `(program, args...)`, stripping field codes (`%u`, `%F`, ...).
pub fn parse_exec_tokens(raw: &str) -> Vec<String> {
    let mut tokens = Vec::new();
    let mut current = String::new();
    let mut in_token = false;
    let mut quote: Option<char> = None;
    let mut chars = raw.chars().peekable();

    while let Some(c) = chars.next() {
        match quote {
            Some(q) if c == q => {
                quote = None;
            }
            Some('"') if c == '\\' => {
                if let Some(next) = chars.next() {
                    current.push(next);
                }
            }
            Some(_) => {
                current.push(c);
            }
            None if c == '"' || c == '\'' => {
                quote = Some(c);
                in_token = true;
            }
            None if c == '\\' => {
                if let Some(next) = chars.next() {
                    current.push(next);
                    in_token = true;
                }
            }
            None if c.is_whitespace() => {
                if in_token {
                    push_filtered_token(&mut tokens, &current);
                    current.clear();
                    in_token = false;
                }
            }
            None => {
                current.push(c);
                in_token = true;
            }
        }
    }

    if in_token {
        push_filtered_token(&mut tokens, &current);
    }
    tokens
}

fn push_filtered_token(out: &mut Vec<String>, token: &str) {
    if token == "%%" {
        out.push("%".to_string());
        return;
    }
    if matches!(
        token,
        "%f" | "%F" | "%u" | "%U" | "%i" | "%c" | "%k" | "%d" | "%D" | "%n" | "%N" | "%v" | "%m"
    ) {
        return;
    }
    out.push(token.replace("%%", "%"));
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn autostart_honors_hidden_override_only_show_in_and_fcitx_dedup() -> anyhow::Result<()> {
        let temp = tempfile::tempdir()?;
        let user_dir = temp.path().join("user/autostart");
        let sys_dir = temp.path().join("sys/autostart");
        fs::create_dir_all(&user_dir)?;
        fs::create_dir_all(&sys_dir)?;

        // User disables foo.desktop present in sys_dir
        fs::write(
            user_dir.join("foo.desktop"),
            "[Desktop Entry]\nType=Application\nExec=/bin/true\nHidden=true\n",
        )?;
        fs::write(
            sys_dir.join("foo.desktop"),
            "[Desktop Entry]\nType=Application\nExec=/bin/echo foo\n",
        )?;

        // Dedicated fcitx5 autostart should be skipped when session supervises fcitx5
        fs::write(
            sys_dir.join("org.fcitx.Fcitx5.desktop"),
            "[Desktop Entry]\nType=Application\nName=Fcitx 5\nExec=/usr/bin/fcitx5\n",
        )?;

        // OnlyShowIn mismatch is skipped
        fs::write(
            sys_dir.join("gnome-only.desktop"),
            "[Desktop Entry]\nType=Application\nExec=/bin/true\nOnlyShowIn=GNOME;\n",
        )?;

        // Valid Veyra entry with quoted args and field code
        fs::write(
            sys_dir.join("nm-applet.desktop"),
            "[Desktop Entry]\nType=Application\nName=Network Applet\nExec=\"/bin/echo\" --flag \"hello world\" %U\nNotShowIn=KDE;\n",
        )?;

        let entries = discover_autostart_entries(&[user_dir, sys_dir], "Veyra", true);
        assert_eq!(entries.len(), 1);
        assert_eq!(entries[0].desktop_id, "nm-applet.desktop");
        assert_eq!(entries[0].program, "/bin/echo");
        assert_eq!(entries[0].args, vec!["--flag", "hello world"]);
        Ok(())
    }
}
