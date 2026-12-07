//! The commands run from the palette, a menu or Ctrl+K's letters, kept
//! like a shell's history (their names only, never SQL): the palette lists
//! them first, newest first, so `Ctrl+K /` then `Enter` runs the last one
//! again. And a command reached without its key (a click, a menu item, the
//! palette) has its key said once in the status bar, to learn it.

use std::path::PathBuf;

use crate::app::commands::{Command, Here};
use crate::app::*;
use crate::config::keys::Action;

/// How many are kept.
const KEEP: usize = 100;

/// The commands run, oldest first, by name.
#[derive(Default)]
pub struct Recent {
    path: Option<PathBuf>,
    names: Vec<String>,
    /// Each name's place, newest first: asked for every entry the palette
    /// lists, on every frame.
    ranks: std::collections::HashMap<String, usize>,
    /// The last write failed: the file is behind what's run here.
    behind: bool,
}

/// A command's name in the file: none for one picked from a list by its
/// place (a tab, a project, a snapshot), which is another one next time.
fn name(command: Command) -> Option<String> {
    match command {
        Command::SwitchTab(_)
        | Command::GoToConnection(_)
        | Command::OpenDatabase(_)
        | Command::SwitchProject(_)
        | Command::OpenSaved(_)
        | Command::CompareSnapshot(_)
        | Command::CompareSchema(Some(_))
        | Command::CompareRows(Some(_))
        | Command::AllCommands
        | Command::Action(Action::Palette) => None,
        other => Some(format!("{other:?}")),
    }
}

/// The names in the file at `path`, oldest first: none with no file, and
/// `None` for one that couldn't be read (not to be written over).
fn read(path: &std::path::Path) -> Option<Vec<String>> {
    let text = match std::fs::read_to_string(path) {
        Ok(text) => text,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => String::new(),
        Err(_) => return None,
    };
    Some(text.lines().filter_map(|line| serde_json::from_str::<String>(line).ok()).collect())
}

impl Recent {
    /// The history in `path` (one JSON string a line), if any.
    pub fn load(path: Option<PathBuf>) -> Self {
        let names = path.as_deref().and_then(read).unwrap_or_default();
        let mut recent = Recent { path, names, ..Recent::default() };
        recent.rerank();
        recent
    }

    /// `command` run: the newest, once (an earlier run of it moves up).
    pub fn push(&mut self, command: Command) {
        let Some(name) = name(command) else { return };
        // What another window ran since is kept too (the file is read
        // again: it's a hundred short lines).
        // (Merged, not replaced, only when a write here failed: what this
        // window ran isn't in the file then. Else the file is newer, and
        // what it dropped stays dropped.)
        // One that can't be read is left alone: kept here, not written over.
        let mut readable = true;
        if let Some(path) = &self.path {
            match read(path) {
                Some(mut names) => {
                    if self.behind {
                        let ours: Vec<String> = self.names.drain(..).filter(|n| !names.contains(n)).collect();
                        names.extend(ours);
                    }
                    self.names = names;
                }
                None => readable = false,
            }
        }
        self.names.retain(|n| *n != name);
        self.names.push(name);
        let over = self.names.len().saturating_sub(KEEP);
        self.names.drain(..over);
        if let Some(path) = self.path.as_ref().filter(|_| readable) {
            let text: String =
                self.names.iter().filter_map(|n| serde_json::to_string(n).ok()).map(|n| n + "\n").collect();
            self.behind = crate::config::store::write_atomic(path, &text).is_err();
        } else if !readable {
            self.behind = true;
        }
        self.rerank();
    }

    fn rerank(&mut self) {
        self.ranks = self.names.iter().rev().enumerate().map(|(i, n)| (n.clone(), i)).collect();
    }

    /// Where `command` is in the history, newest first (`None`: not in it).
    pub fn rank(&self, command: Command) -> Option<usize> {
        self.ranks.get(&name(command)?).copied()
    }
}

impl App {
    /// A command reached without its key from a menu or the palette: run,
    /// its key said once in the status bar (as long as it has one), and
    /// kept in the history.
    pub(in crate::app) fn run_command_reached(&mut self, command: Command) {
        self.reach(command, true);
    }

    /// A click that runs `command`: its key said once, as from a menu, but
    /// not kept (the history is what was run from the palette, the menus
    /// and Ctrl+K's letters).
    pub(in crate::app) fn run_command_clicked(&mut self, command: Command) {
        self.reach(command, false);
    }

    fn reach(&mut self, command: Command, keep: bool) {
        // One picked from a list by its place has no key: the list's was
        // said when it opened. One refused says why, and isn't kept.
        if name(command).is_none() {
            return self.run_command(command);
        }
        let before = self.here();
        if !self.run_command_ran(command) {
            return;
        }
        if keep {
            self.recent.push(command);
        }
        self.notes.taught = self.key_to_learn(command, before).map(|key| (key, self.command_brief(command)));
    }

    /// A click that did what `command` does: its key said once.
    pub(in crate::app) fn teach(&mut self, command: Command) {
        self.notes.taught = self.key_to_learn(command, self.here()).map(|key| (key, self.command_brief(command)));
    }

    /// A click that did what `action` does: its key said once.
    pub(in crate::app) fn teach_action(&mut self, action: Action) {
        self.teach(Command::Action(action));
    }

    /// The key that does `command`: the pane's it was done in, or the one's
    /// it took the focus to, else its shortcut, with the pane it's for (a
    /// letter alone would do nothing, or type itself, elsewhere).
    fn key_to_learn(&self, command: Command, before: Here) -> Option<String> {
        let key = [before, self.here()].into_iter().map(|here| command.key_here(self, here)).find(|k| !k.is_empty());
        let key = key.unwrap_or_else(|| command.keys(self).split(" · ").next().unwrap_or_default().to_string());
        (!key.is_empty()).then_some(key)
    }

    /// A few words for `command`, beside its key.
    fn command_brief(&self, command: Command) -> String {
        match command {
            Command::Action(a) => a.brief().to_string(),
            other => other.label(self),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Newest first, once each; kept on disk as names (one a line); one
    /// picked from a list by its place isn't kept.
    #[test]
    fn the_history_keeps_names_newest_first_once_each() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("commands.jsonl");
        let mut recent = Recent::load(Some(path.clone()));
        recent.push(Command::ExportMenu);
        recent.push(Command::Action(Action::Watch));
        recent.push(Command::ExportMenu);
        recent.push(Command::SwitchTab(2));
        assert_eq!(recent.rank(Command::ExportMenu), Some(0));
        assert_eq!(recent.rank(Command::Action(Action::Watch)), Some(1));
        assert_eq!(recent.rank(Command::SwitchTab(2)), None);
        let again = Recent::load(Some(path.clone()));
        assert_eq!(again.rank(Command::ExportMenu), Some(0), "kept between sessions");
        let text = std::fs::read_to_string(&path).unwrap();
        assert_eq!(text.lines().count(), 2);
        // Another window's, run since, is kept by the next push here.
        let mut other = Recent::load(Some(path));
        other.push(Command::Chart);
        recent.push(Command::Sort);
        assert_eq!(recent.rank(Command::Chart), Some(1), "the other window's");
        // Another window's file dropped one: it stays dropped here.
        std::fs::write(dir.path().join("commands.jsonl"), "\"Sort\"\n").unwrap();
        recent.push(Command::FilterRows);
        assert_eq!(recent.rank(Command::Chart), None, "dropped by the newer file");
        // A write that failed (the file left behind): what's run here stays.
        recent.behind = true;
        std::fs::write(dir.path().join("commands.jsonl"), "\"Sort\"\n").unwrap();
        recent.push(Command::Chart);
        assert_eq!(recent.rank(Command::FilterRows), Some(1), "kept from memory");
        // A file that can't be read isn't written over.
        let file = dir.path().join("commands.jsonl");
        std::fs::remove_file(&file).unwrap();
        std::fs::create_dir(&file).unwrap();
        recent.push(Command::Vertical);
        assert!(file.is_dir(), "left alone");
        assert_eq!(recent.rank(Command::Vertical), Some(0), "kept here");
        std::fs::remove_dir(&file).unwrap();
        // Opening the palette's list isn't a command to run again.
        recent.push(Command::AllCommands);
        assert_eq!(recent.rank(Command::AllCommands), None);
        for _ in 0..KEEP + 5 {
            recent.push(Command::Sort);
            recent.push(Command::Chart);
        }
        assert!(recent.names.len() <= KEEP);
    }
}
