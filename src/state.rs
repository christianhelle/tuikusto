//! What the app shows, and how keys and finished work change it.
//!
//! [`update`] takes an event and returns the background work to start next,
//! so all of this is tested without a terminal or a cluster.

use crossterm::event::{KeyCode, KeyEvent, KeyModifiers};

use crate::complete::suggest;
use crate::editor::Editor;
use crate::export;
use crate::grid::{Grid, cell_detail, column_widths, row_json};
use crate::kql::block_at;
use crate::kusto::{DataTable, QueryResponse};
use crate::management::Cluster;
use crate::schema::Schema;
use crate::tree::{ClusterNode, DatabaseNode, Load, Node, RowKind, Tree};
use crate::vim::{self, Outcome, Register, VimMode};

/// Background work for the runner to do.
#[derive(Debug, Clone, PartialEq)]
pub enum Effect {
    ListClusters,
    ListDatabases {
        cluster: String,
    },
    LoadSchema {
        cluster: String,
        database: String,
    },
    Run {
        id: u64,
        cluster: String,
        database: String,
        text: String,
    },
    Copy(String),
    Save {
        path: String,
        contents: String,
    },
}

/// Background work that finished.
#[derive(Debug, Clone, PartialEq)]
pub enum Msg {
    Clusters(Result<Vec<Cluster>, String>),
    Databases {
        cluster: String,
        result: Result<Vec<String>, String>,
    },
    Schema {
        cluster: String,
        database: String,
        result: Result<Schema, String>,
    },
    Ran {
        id: u64,
        result: Result<QueryResponse, String>,
    },
    Copied(Result<(), String>),
    Saved {
        path: String,
        result: Result<(), String>,
    },
}

/// Something that happened.
#[derive(Debug, Clone, PartialEq)]
pub enum Event {
    Key(KeyEvent),
    Mouse(Mouse),
    Msg(Msg),
}

/// A mouse action over a pane, with the row it is on counted from the pane's first inner row.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Mouse {
    pub action: MouseAction,
    pub pane: Focus,
    pub row: Option<u16>,
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub enum MouseAction {
    Click,
    ScrollUp,
    ScrollDown,
}

/// The pane keys go to.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum Focus {
    Tree,
    #[default]
    Editor,
    Results,
}

/// A window over the panes.
#[derive(Debug, Clone, PartialEq)]
pub enum Dialog {
    Help,
    Error(String),
    /// A cell or row spelled out in full.
    Detail {
        title: String,
        text: String,
        scroll: u16,
    },
    /// Asks for a file name.
    Prompt {
        purpose: Purpose,
        input: String,
    },
    /// Asks before closing a tab with unsaved changes.
    ConfirmClose,
}

/// What a file name is asked for.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Purpose {
    SaveResults,
    SaveQuery,
}

/// The line at the bottom.
#[derive(Debug, Clone, PartialEq, Default)]
pub enum Status {
    #[default]
    None,
    Info(String),
    Error(String),
}

/// Words offered for the cursor while typing.
#[derive(Debug, Clone, PartialEq)]
pub struct Completion {
    pub prefix: String,
    pub items: Vec<String>,
    pub selected: usize,
}

/// A query being written, the database it runs in and its results.
#[derive(Debug, Default)]
pub struct QueryTab {
    /// The URI of the cluster the query runs on.
    pub cluster: Option<String>,
    pub cluster_name: String,
    pub database: Option<String>,
    pub editor: Editor,
    /// Where the query was last saved.
    pub path: Option<String>,
    /// The text as last saved, to tell whether it changed since.
    pub saved: String,
    /// The query running, by its id.
    pub running: Option<u64>,
    pub response: Option<QueryResponse>,
    /// The result table shown.
    pub table: usize,
    /// Whether the query stats show instead of a table.
    pub stats: bool,
    pub grid: Grid,
}

impl QueryTab {
    /// The name shown on the tab.
    pub fn title(&self) -> String {
        let name = match (&self.path, &self.database) {
            (Some(path), _) => std::path::Path::new(path)
                .file_name()
                .map(|name| name.to_string_lossy().into_owned())
                .unwrap_or_else(|| path.clone()),
            (None, Some(database)) => format!("{}.{database}", self.cluster_name),
            (None, None) => "New query".into(),
        };
        match self.modified() {
            true => format!("{name} *"),
            false => name,
        }
    }

    /// Whether a saved query changed since it was saved.
    pub fn modified(&self) -> bool {
        self.path.is_some() && self.editor.text() != self.saved
    }

    /// Whether closing the tab would lose text that is in no file.
    pub fn unsaved(&self) -> bool {
        let text = self.editor.text();
        !text.trim().is_empty() && text != self.saved
    }

    /// The result table shown, if any.
    pub fn result(&self) -> Option<&DataTable> {
        self.response.as_ref()?.tables.get(self.table)
    }
}

/// How big the panes are, measured on the terminal before each event.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct View {
    pub tree_height: usize,
    pub editor_height: usize,
    pub grid_height: usize,
    pub grid_width: usize,
    pub detail_height: usize,
}

impl Default for View {
    fn default() -> Self {
        View {
            tree_height: 20,
            editor_height: 10,
            grid_height: 10,
            grid_width: 80,
            detail_height: 20,
        }
    }
}

/// Everything the app shows.
#[derive(Debug, Default)]
pub struct AppState {
    pub tree: Tree,
    pub tabs: Vec<QueryTab>,
    pub tab: usize,
    pub focus: Focus,
    pub dialog: Option<Dialog>,
    pub completion: Option<Completion>,
    pub status: Status,
    pub tree_hidden: bool,
    pub zoomed: bool,
    pub quit: bool,
    pub view: View,
    pub register: Register,
    /// Databases to open once their cluster lists them, by cluster URI, to
    /// show the tree as the last run left it.
    pub reopen: Vec<(String, String)>,
    next_id: u64,
    /// Whether a `g` waits for a second one, outside the editor.
    pending_g: bool,
}

impl AppState {
    /// The app as it starts: listing clusters with one empty query tab.
    #[cfg(test)]
    pub fn new() -> (Self, Vec<Effect>) {
        Self::with_clusters(None)
    }

    /// The app as it starts, showing clusters saved by the last run while
    /// they are listed again.
    pub fn with_clusters(cached: Option<Vec<Cluster>>) -> (Self, Vec<Effect>) {
        let mut state = AppState {
            tabs: vec![QueryTab::default()],
            ..AppState::default()
        };
        state.tree.clusters = match cached {
            Some(clusters) => Load::Loaded(clusters.into_iter().map(ClusterNode::new).collect()),
            None => Load::Loading,
        };
        (state, vec![Effect::ListClusters])
    }

    pub fn current(&self) -> &QueryTab {
        &self.tabs[self.tab]
    }

    pub fn current_mut(&mut self) -> &mut QueryTab {
        &mut self.tabs[self.tab]
    }

    /// The Vim mode of the editor while it has the focus.
    pub fn editing_mode(&self) -> Option<VimMode> {
        (self.focus == Focus::Editor && self.dialog.is_none())
            .then(|| self.current().editor.vim.mode)
    }

    /// The schema of the database the current tab runs in, if it is loaded.
    pub fn current_schema(&self) -> Option<&Schema> {
        let tab = self.current();
        let cluster = self.tree.cluster_by_uri(tab.cluster.as_deref()?)?;
        self.tree.clusters.loaded()?[cluster]
            .database(tab.database.as_deref()?)?
            .schema
            .loaded()
    }

    fn next_id(&mut self) -> u64 {
        self.next_id += 1;
        self.next_id
    }
}

/// Changes the state for an event, and returns the work to start.
pub fn update(state: &mut AppState, event: Event) -> Vec<Effect> {
    match event {
        Event::Key(key) => key_event(state, key),
        Event::Mouse(mouse) => mouse_event(state, mouse),
        Event::Msg(msg) => finished(state, msg),
    }
}

fn finished(state: &mut AppState, msg: Msg) -> Vec<Effect> {
    match msg {
        Msg::Clusters(Ok(clusters)) => clusters_listed(state, clusters),
        Msg::Clusters(Err(error)) => {
            // Clusters saved by the last run are better than none
            if state.tree.clusters.loaded().is_none() {
                state.tree.clusters = Load::Failed(error.clone());
            }
            state.status = Status::Error(error);
            Vec::new()
        }
        Msg::Databases { cluster, result } => databases_listed(state, &cluster, result),
        Msg::Schema {
            cluster,
            database,
            result,
        } => {
            let Some(c) = state.tree.cluster_by_uri(&cluster) else {
                return Vec::new();
            };
            if let Some(node) = state
                .tree
                .clusters
                .loaded_mut()
                .and_then(|all| all[c].database_mut(&database))
            {
                node.schema = match result {
                    Ok(schema) => Load::Loaded(schema),
                    Err(error) => Load::Failed(error),
                };
            }
            Vec::new()
        }
        Msg::Ran { id, result } => {
            let Some(tab) = state.tabs.iter_mut().find(|tab| tab.running == Some(id)) else {
                return Vec::new();
            };
            tab.running = None;
            match result {
                Ok(response) => {
                    state.status = Status::Info(summary(&response));
                    tab.response = Some(response);
                    tab.table = 0;
                    tab.stats = false;
                    tab.grid = Grid::default();
                }
                Err(error) => {
                    state.status = Status::Error("the query failed".into());
                    state.dialog = Some(Dialog::Error(error));
                }
            }
            Vec::new()
        }
        Msg::Copied(Ok(())) => {
            state.status = Status::Info("copied to the clipboard".into());
            Vec::new()
        }
        Msg::Copied(Err(error))
        | Msg::Saved {
            result: Err(error), ..
        } => {
            state.status = Status::Error(error);
            Vec::new()
        }
        Msg::Saved {
            path,
            result: Ok(()),
        } => {
            state.status = Status::Info(format!("saved {path}"));
            Vec::new()
        }
    }
}

/// What the status line says about a finished query.
fn summary(response: &QueryResponse) -> String {
    let rows: usize = response.tables.iter().map(|table| table.rows.len()).sum();
    let tables = match response.tables.len() {
        1 => String::new(),
        count => format!(" in {count} tables"),
    };
    format!(
        "{rows} rows{tables} in {:.3}s",
        response.duration.as_secs_f64()
    )
}

fn clusters_listed(state: &mut AppState, clusters: Vec<Cluster>) -> Vec<Effect> {
    let previous = match std::mem::take(&mut state.tree.clusters) {
        Load::Loaded(previous) => previous,
        _ => Vec::new(),
    };
    let mut effects = Vec::new();
    let nodes: Vec<ClusterNode> = clusters
        .into_iter()
        .map(|cluster| {
            // Clusters that were already shown keep what was open in them
            match previous.iter().find(|node| node.cluster.uri == cluster.uri) {
                Some(node) => ClusterNode {
                    cluster,
                    ..node.clone()
                },
                None => ClusterNode::new(cluster),
            }
        })
        .collect();
    for node in &nodes {
        let reopen = state.reopen.iter().any(|(uri, _)| *uri == node.cluster.uri);
        if reopen && node.databases == Load::NotLoaded {
            effects.push(Effect::ListDatabases {
                cluster: node.cluster.uri.clone(),
            });
        }
    }
    state.tree.clusters = Load::Loaded(nodes);
    for node in state.tree.clusters.loaded_mut().into_iter().flatten() {
        if effects.contains(&Effect::ListDatabases {
            cluster: node.cluster.uri.clone(),
        }) {
            node.open = true;
            node.databases = Load::Loading;
        }
    }
    clamp_tree(state);
    effects
}

fn databases_listed(
    state: &mut AppState,
    cluster: &str,
    result: Result<Vec<String>, String>,
) -> Vec<Effect> {
    let reopen: Vec<String> = state
        .reopen
        .iter()
        .filter(|(uri, _)| uri == cluster)
        .map(|(_, database)| database.clone())
        .collect();
    state.reopen.retain(|(uri, _)| uri != cluster);
    let Some(c) = state.tree.cluster_by_uri(cluster) else {
        return Vec::new();
    };
    let Some(node) = state.tree.cluster_mut(c) else {
        return Vec::new();
    };
    let mut effects = Vec::new();
    node.databases = match result {
        Ok(names) => {
            let previous = match std::mem::take(&mut node.databases) {
                Load::Loaded(previous) => previous,
                _ => Vec::new(),
            };
            Load::Loaded(
                names
                    .into_iter()
                    .map(|name| {
                        if let Some(old) = previous.iter().find(|db| db.name == name) {
                            return old.clone();
                        }
                        let mut database = DatabaseNode::new(name);
                        if reopen.contains(&database.name) {
                            database.open = true;
                            database.schema = Load::Loading;
                            effects.push(Effect::LoadSchema {
                                cluster: cluster.to_string(),
                                database: database.name.clone(),
                            });
                        }
                        database
                    })
                    .collect(),
            )
        }
        Err(error) => Load::Failed(error),
    };
    clamp_tree(state);
    effects
}

fn clamp_tree(state: &mut AppState) {
    let rows = state.tree.rows().len();
    state.tree.selected = state.tree.selected.min(rows.saturating_sub(1));
    follow_tree(state);
}

fn follow_tree(state: &mut AppState) {
    let height = state.view.tree_height.max(1);
    let tree = &mut state.tree;
    if tree.selected < tree.top {
        tree.top = tree.selected;
    } else if tree.selected >= tree.top + height {
        tree.top = tree.selected + 1 - height;
    }
}

fn ctrl(key: &KeyEvent, c: char) -> bool {
    // AltGr arrives as Ctrl and Alt together on Windows, and types a character
    key.modifiers.contains(KeyModifiers::CONTROL)
        && !key.modifiers.contains(KeyModifiers::ALT)
        && key.code == KeyCode::Char(c)
}

/// Whether the key runs the query: F5, Ctrl-R, Shift-, Ctrl- or Alt-Enter.
fn runs_query(key: &KeyEvent) -> bool {
    key.code == KeyCode::F(5)
        || ctrl(key, 'r')
        || key.code == KeyCode::Enter
            && key
                .modifiers
                .intersects(KeyModifiers::SHIFT | KeyModifiers::CONTROL | KeyModifiers::ALT)
}

fn key_event(state: &mut AppState, key: KeyEvent) -> Vec<Effect> {
    if let Some(dialog) = state.dialog.take() {
        return dialog_key(state, dialog, key);
    }
    if ctrl(&key, 'q') || ctrl(&key, 'c') {
        state.quit = true;
        return Vec::new();
    }
    if runs_query(&key) {
        state.completion = None;
        return run_query(state);
    }
    if let Some(effects) = tab_key(state, &key) {
        return effects;
    }
    match state.focus {
        Focus::Editor => editor_key(state, key),
        Focus::Tree => tree_key(state, key),
        Focus::Results => results_key(state, key),
    }
}

/// Keys that open, close and switch query tabs, in any pane.
fn tab_key(state: &mut AppState, key: &KeyEvent) -> Option<Vec<Effect>> {
    let alt = key.modifiers.contains(KeyModifiers::ALT);
    let ctrl_held = key.modifiers.contains(KeyModifiers::CONTROL);
    let count = state.tabs.len();
    if ctrl(key, 't') {
        let current = state.current();
        let tab = QueryTab {
            cluster: current.cluster.clone(),
            cluster_name: current.cluster_name.clone(),
            database: current.database.clone(),
            ..QueryTab::default()
        };
        state.tabs.push(tab);
        state.tab = state.tabs.len() - 1;
        state.focus = Focus::Editor;
    } else if ctrl(key, 'w') {
        if state.current().unsaved() {
            state.dialog = Some(Dialog::ConfirmClose);
        } else {
            close_tab(state);
        }
    } else if (alt && matches!(key.code, KeyCode::Right | KeyCode::Char('l')))
        || (ctrl_held && key.code == KeyCode::PageDown)
    {
        state.tab = (state.tab + 1) % count;
    } else if (alt && matches!(key.code, KeyCode::Left | KeyCode::Char('h')))
        || (ctrl_held && key.code == KeyCode::PageUp)
    {
        state.tab = (state.tab + count - 1) % count;
    } else {
        return None;
    }
    state.completion = None;
    Some(Vec::new())
}

fn close_tab(state: &mut AppState) {
    if state.tabs.len() == 1 {
        state.tabs[0] = QueryTab {
            cluster: state.tabs[0].cluster.clone(),
            cluster_name: state.tabs[0].cluster_name.clone(),
            database: state.tabs[0].database.clone(),
            ..QueryTab::default()
        };
        return;
    }
    state.tabs.remove(state.tab);
    state.tab = state.tab.min(state.tabs.len() - 1);
}

/// Keys every pane but the editor in insert mode shares.
fn pane_key(state: &mut AppState, key: KeyEvent) -> Vec<Effect> {
    match key.code {
        KeyCode::Char('q') => state.quit = true,
        KeyCode::Char('?') => state.dialog = Some(Dialog::Help),
        KeyCode::Tab => state.focus = next_focus(state, 1),
        KeyCode::BackTab => state.focus = next_focus(state, -1),
        KeyCode::Char('b') if key.modifiers.contains(KeyModifiers::CONTROL) => {
            state.tree_hidden = !state.tree_hidden;
            if state.tree_hidden && state.focus == Focus::Tree {
                state.focus = Focus::Editor;
            }
        }
        KeyCode::Char('z') => state.zoomed = !state.zoomed,
        _ => {}
    }
    Vec::new()
}

fn next_focus(state: &AppState, by: isize) -> Focus {
    let order: Vec<Focus> = [Focus::Tree, Focus::Editor, Focus::Results]
        .into_iter()
        .filter(|focus| !(state.tree_hidden && *focus == Focus::Tree))
        .collect();
    let at = order.iter().position(|f| *f == state.focus).unwrap_or(0);
    order[(at as isize + by).rem_euclid(order.len() as isize) as usize]
}

/// Runs the query under the cursor, or the text picked in visual mode.
fn run_query(state: &mut AppState) -> Vec<Effect> {
    let tab = state.current();
    let (Some(cluster), Some(database)) = (tab.cluster.clone(), tab.database.clone()) else {
        state.status = Status::Error("pick a database in the tree to run queries in".into());
        return Vec::new();
    };
    let editor = &tab.editor;
    let (row, column) = editor.cursor();
    let text = match editor.vim.selection((row, column)) {
        Some((from, to)) => {
            let to = (to.0, to.1.min(editor.line_len(to.0).saturating_sub(1)));
            editor.text_between(from, (to.0, to.1 + 1))
        }
        None => match block_at(editor.lines(), row) {
            Some((first, last)) => editor.lines()[first..=last].join("\n"),
            None => {
                state.status = Status::Error("no query under the cursor".into());
                return Vec::new();
            }
        },
    };
    if text.trim().is_empty() {
        state.status = Status::Error("no query under the cursor".into());
        return Vec::new();
    }
    let id = state.next_id();
    state.current_mut().running = Some(id);
    state.status = Status::Info("running…".into());
    vec![Effect::Run {
        id,
        cluster,
        database,
        text,
    }]
}

fn editor_key(state: &mut AppState, key: KeyEvent) -> Vec<Effect> {
    let insert = state.current().editor.vim.mode == VimMode::Insert;
    if state.completion.is_some() && insert && completion_key(state, &key) {
        return Vec::new();
    }
    if ctrl(&key, 's') {
        vim::to_normal(&mut state.current_mut().editor);
        return save_query(state);
    }
    if insert && (ctrl(&key, ' ') || ctrl(&key, 'n')) {
        open_completion(state, true);
        return Vec::new();
    }
    let page = state.view.editor_height;
    let tab = &mut state.tabs[state.tab];
    let outcome = vim::key(&mut tab.editor, key, page, &mut state.register);
    tab.editor.follow(page.max(1));
    let effects = match outcome {
        Outcome::Yanked(text) => vec![Effect::Copy(text)],
        Outcome::Leave => {
            state.focus = Focus::Results;
            Vec::new()
        }
        Outcome::Unhandled if state.current().editor.vim.mode == VimMode::Normal => {
            pane_key(state, key)
        }
        Outcome::Unhandled | Outcome::Handled => Vec::new(),
    };
    if state.current().editor.vim.mode != VimMode::Insert {
        state.completion = None;
    } else if state.completion.is_some()
        || key.code == KeyCode::Char(' ') && before_cursor(state).trim_end().ends_with('|')
    {
        open_completion(state, false);
    }
    effects
}

/// The text of the query under the cursor, up to the cursor.
fn before_cursor(state: &AppState) -> String {
    let editor = &state.current().editor;
    let (row, column) = editor.cursor();
    let first = block_at(editor.lines(), row).map_or(row, |(first, _)| first);
    editor.text_between((first, 0), (row, column))
}

/// Offers words for the cursor, or stops offering them when none fit.
/// Offering them again keeps the selection, and an empty word only gets
/// suggestions when asked for.
fn open_completion(state: &mut AppState, asked: bool) {
    let before = before_cursor(state);
    let editor = &state.current().editor;
    let row = editor.cursor().0;
    let query = match block_at(editor.lines(), row) {
        Some((first, last)) => editor.lines()[first..=last].join("\n"),
        None => before.clone(),
    };
    let suggestions = suggest(&before, &query, state.current_schema());
    let after_pipe = before.trim_end().ends_with('|');
    let wanted = asked || state.completion.is_some() || after_pipe;
    if suggestions.items.is_empty()
        || !wanted
        || (suggestions.prefix.is_empty() && !asked && !after_pipe)
    {
        state.completion = None;
        return;
    }
    let selected = state.completion.as_ref().map_or(0, |c| c.selected);
    state.completion = Some(Completion {
        selected: selected.min(suggestions.items.len() - 1),
        prefix: suggestions.prefix,
        items: suggestions.items,
    });
}

/// Keys for the suggestions, returning false for keys that go on to the editor.
fn completion_key(state: &mut AppState, key: &KeyEvent) -> bool {
    let Some(completion) = state.completion.as_mut() else {
        return false;
    };
    let count = completion.items.len();
    match key.code {
        KeyCode::Down => completion.selected = (completion.selected + 1) % count,
        KeyCode::Up => completion.selected = (completion.selected + count - 1) % count,
        KeyCode::Char('n') if key.modifiers.contains(KeyModifiers::CONTROL) => {
            completion.selected = (completion.selected + 1) % count
        }
        KeyCode::Char('p') if key.modifiers.contains(KeyModifiers::CONTROL) => {
            completion.selected = (completion.selected + count - 1) % count
        }
        KeyCode::Tab | KeyCode::Enter => {
            let completion = state.completion.take().expect("checked above");
            let word = &completion.items[completion.selected];
            let editor = &mut state.current_mut().editor;
            editor.checkpoint();
            for _ in completion.prefix.chars() {
                editor.backspace();
            }
            editor.insert_text(word);
        }
        KeyCode::Esc => state.completion = None,
        _ => return false,
    }
    true
}

fn save_query(state: &mut AppState) -> Vec<Effect> {
    match state.current().path.clone() {
        Some(path) => {
            let tab = state.current_mut();
            tab.saved = tab.editor.text();
            vec![Effect::Save {
                contents: tab.saved.clone(),
                path,
            }]
        }
        None => {
            state.dialog = Some(Dialog::Prompt {
                purpose: Purpose::SaveQuery,
                input: "query.kql".into(),
            });
            Vec::new()
        }
    }
}

/// A name as written in a query, in brackets when it is not a plain identifier.
fn quoted(name: &str) -> String {
    let plain = name.chars().all(|c| c.is_alphanumeric() || c == '_')
        && !name.starts_with(|c: char| c.is_ascii_digit());
    match plain {
        true => name.to_string(),
        false => format!("['{}']", name.replace('\'', "\\'")),
    }
}

fn tree_key(state: &mut AppState, key: KeyEvent) -> Vec<Effect> {
    let rows = state.tree.rows();
    let count = rows.len();
    let half = (state.view.tree_height / 2).max(1);
    let page = state.view.tree_height.max(1);
    let g = std::mem::take(&mut state.pending_g);
    let selected = state.tree.selected;
    let ctrl_held = key.modifiers.contains(KeyModifiers::CONTROL);
    let mut effects = Vec::new();
    match key.code {
        KeyCode::Down | KeyCode::Char('j') => {
            state.tree.selected = (selected + 1).min(count.saturating_sub(1))
        }
        KeyCode::Up | KeyCode::Char('k') => state.tree.selected = selected.saturating_sub(1),
        KeyCode::Char('d') if ctrl_held => {
            state.tree.selected = (selected + half).min(count.saturating_sub(1))
        }
        KeyCode::Char('u') if ctrl_held => state.tree.selected = selected.saturating_sub(half),
        KeyCode::PageDown => state.tree.selected = (selected + page).min(count.saturating_sub(1)),
        KeyCode::PageUp => state.tree.selected = selected.saturating_sub(page),
        KeyCode::Home => state.tree.selected = 0,
        KeyCode::Char('g') if g => state.tree.selected = 0,
        KeyCode::Char('g') => state.pending_g = true,
        KeyCode::End | KeyCode::Char('G') => state.tree.selected = count.saturating_sub(1),
        KeyCode::Enter => effects = toggle(state, true),
        KeyCode::Right | KeyCode::Char('l') => effects = open(state),
        KeyCode::Left | KeyCode::Char('h') => close_or_parent(state),
        KeyCode::Char('i') => insert_name(state),
        KeyCode::Char('r') => effects = refresh(state),
        _ => return pane_key(state, key),
    }
    follow_tree(state);
    set_context(state);
    effects
}

/// Makes the database of the selected row the one the current tab's queries run in.
fn set_context(state: &mut AppState) {
    let rows = state.tree.rows();
    let Some(row) = rows.get(state.tree.selected) else {
        return;
    };
    let Some((c, Some(d))) = row.node.place() else {
        return;
    };
    let (Some(cluster), Some(database)) = (state.tree.cluster(c), state.tree.database(c, d)) else {
        return;
    };
    let (uri, name, db) = (
        cluster.cluster.uri.clone(),
        cluster.cluster.name.clone(),
        database.name.clone(),
    );
    let tab = state.current_mut();
    if tab.running.is_none() {
        tab.cluster = Some(uri);
        tab.cluster_name = name;
        tab.database = Some(db);
    }
}

/// Opens or closes the selected row, or puts its name in the query when it does not open.
fn toggle(state: &mut AppState, insert: bool) -> Vec<Effect> {
    let rows = state.tree.rows();
    let Some(row) = rows.get(state.tree.selected) else {
        return Vec::new();
    };
    match row.open {
        Some(true) => {
            close(state, &row.node);
            Vec::new()
        }
        Some(false) => open(state),
        None if insert => {
            insert_name(state);
            Vec::new()
        }
        None => Vec::new(),
    }
}

fn open(state: &mut AppState) -> Vec<Effect> {
    let rows = state.tree.rows();
    let Some(row) = rows.get(state.tree.selected) else {
        return Vec::new();
    };
    if row.open == Some(true) {
        state.tree.selected = (state.tree.selected + 1).min(rows.len() - 1);
        return Vec::new();
    }
    match row.node.clone() {
        Node::Cluster(c) => {
            let Some(node) = state.tree.cluster_mut(c) else {
                return Vec::new();
            };
            node.open = true;
            if matches!(node.databases, Load::NotLoaded | Load::Failed(_)) {
                node.databases = Load::Loading;
                return vec![Effect::ListDatabases {
                    cluster: node.cluster.uri.clone(),
                }];
            }
        }
        Node::Database(c, d) => {
            let uri = state.tree.cluster(c).map(|n| n.cluster.uri.clone());
            let Some(database) = state.tree.database_mut(c, d) else {
                return Vec::new();
            };
            database.open = true;
            if matches!(database.schema, Load::NotLoaded | Load::Failed(_)) {
                database.schema = Load::Loading;
                return vec![Effect::LoadSchema {
                    cluster: uri.unwrap_or_default(),
                    database: database.name.clone(),
                }];
            }
        }
        Node::Folder(c, d, folder) => {
            if let Some(database) = state.tree.database_mut(c, d) {
                database.open_folders.insert(folder);
            }
        }
        Node::Entity(c, d, folder, _) => {
            if let Some(database) = state.tree.database_mut(c, d) {
                database.open_entities.insert((folder, row.label.clone()));
            }
        }
        _ => {}
    }
    Vec::new()
}

fn close(state: &mut AppState, node: &Node) {
    let label = state
        .tree
        .rows()
        .get(state.tree.selected)
        .map(|row| row.label.clone())
        .unwrap_or_default();
    match *node {
        Node::Cluster(c) => {
            if let Some(node) = state.tree.cluster_mut(c) {
                node.open = false;
            }
        }
        Node::Database(c, d) => {
            if let Some(database) = state.tree.database_mut(c, d) {
                database.open = false;
            }
        }
        Node::Folder(c, d, folder) => {
            if let Some(database) = state.tree.database_mut(c, d) {
                database.open_folders.remove(&folder);
            }
        }
        Node::Entity(c, d, folder, _) => {
            if let Some(database) = state.tree.database_mut(c, d) {
                database.open_entities.remove(&(folder, label));
            }
        }
        _ => {}
    }
}

fn close_or_parent(state: &mut AppState) {
    let rows = state.tree.rows();
    let Some(row) = rows.get(state.tree.selected) else {
        return;
    };
    if row.open == Some(true) {
        close(state, &row.node);
        return;
    }
    if let Some(parent) = (0..state.tree.selected)
        .rev()
        .find(|&index| rows[index].depth < row.depth)
    {
        state.tree.selected = parent;
    }
}

/// Puts the name of the selected table, view, column or function in the query.
fn insert_name(state: &mut AppState) {
    let rows = state.tree.rows();
    let Some(row) = rows.get(state.tree.selected) else {
        return;
    };
    if row.kind != RowKind::Name {
        return;
    }
    let name = quoted(&row.label);
    let editor = &mut state.current_mut().editor;
    editor.checkpoint();
    editor.insert_text(&name);
    state.focus = Focus::Editor;
}

/// Lists the selected cluster's databases or database's schema again, or all clusters.
fn refresh(state: &mut AppState) -> Vec<Effect> {
    let rows = state.tree.rows();
    let node = rows.get(state.tree.selected).map(|row| row.node.clone());
    match node.as_ref().and_then(Node::place) {
        Some((c, None)) => {
            let Some(node) = state.tree.cluster_mut(c) else {
                return Vec::new();
            };
            node.open = true;
            node.databases = Load::Loading;
            vec![Effect::ListDatabases {
                cluster: node.cluster.uri.clone(),
            }]
        }
        Some((c, Some(d))) => {
            let uri = state.tree.cluster(c).map(|n| n.cluster.uri.clone());
            let Some(database) = state.tree.database_mut(c, d) else {
                return Vec::new();
            };
            database.open = true;
            database.schema = Load::Loading;
            vec![Effect::LoadSchema {
                cluster: uri.unwrap_or_default(),
                database: database.name.clone(),
            }]
        }
        None => {
            if state.tree.clusters.loaded().is_none() {
                state.tree.clusters = Load::Loading;
            }
            vec![Effect::ListClusters]
        }
    }
}

fn results_key(state: &mut AppState, key: KeyEvent) -> Vec<Effect> {
    let g = std::mem::take(&mut state.pending_g);
    let view = state.view;
    let ctrl_held = key.modifiers.contains(KeyModifiers::CONTROL);
    let tab = &mut state.tabs[state.tab];
    let tables = tab.response.as_ref().map_or(0, |r| r.tables.len());
    match key.code {
        KeyCode::Char('s') if tab.response.is_some() => {
            tab.stats = !tab.stats;
            return Vec::new();
        }
        KeyCode::Char(']') if tables > 0 => {
            tab.table = (tab.table + 1) % tables;
            tab.grid = Grid::default();
            return Vec::new();
        }
        KeyCode::Char('[') if tables > 0 => {
            tab.table = (tab.table + tables - 1) % tables;
            tab.grid = Grid::default();
            return Vec::new();
        }
        _ => {}
    }
    let table = match (&tab.response, tab.stats) {
        (Some(response), false) => response.tables.get(tab.table),
        _ => None,
    };
    let Some(table) = table else {
        return pane_key(state, key);
    };
    let (rows, columns) = (table.rows.len(), table.columns.len());
    let grid = &mut tab.grid;
    let half = (view.grid_height / 2).max(1) as isize;
    let page = view.grid_height.max(1) as isize;
    match key.code {
        KeyCode::Down | KeyCode::Char('j') => grid.move_rows(1, rows),
        KeyCode::Up | KeyCode::Char('k') => grid.move_rows(-1, rows),
        KeyCode::Right | KeyCode::Char('l') => grid.move_columns(1, columns),
        KeyCode::Left | KeyCode::Char('h') => grid.move_columns(-1, columns),
        KeyCode::Char('d') if ctrl_held => grid.move_rows(half, rows),
        KeyCode::Char('u') if ctrl_held => grid.move_rows(-half, rows),
        KeyCode::PageDown => grid.move_rows(page, rows),
        KeyCode::PageUp => grid.move_rows(-page, rows),
        KeyCode::Char('g') if g => grid.row = 0,
        KeyCode::Char('g') => state.pending_g = true,
        KeyCode::Char('G') => grid.row = rows.saturating_sub(1),
        KeyCode::Home | KeyCode::Char('0') | KeyCode::Char('^') => grid.column = 0,
        KeyCode::End | KeyCode::Char('$') => grid.column = columns.saturating_sub(1),
        KeyCode::Enter if rows > 0 => {
            let value = &table.rows[grid.row][grid.column];
            state.dialog = Some(Dialog::Detail {
                title: table.columns[grid.column].name.clone(),
                text: cell_detail(value),
                scroll: 0,
            });
        }
        KeyCode::Char('v') if rows > 0 => {
            let json = serde_json::to_string_pretty(&row_json(table, grid.row)).unwrap_or_default();
            state.dialog = Some(Dialog::Detail {
                title: format!("Row {}", grid.row + 1),
                text: json,
                scroll: 0,
            });
        }
        KeyCode::Char('y') if rows > 0 => {
            let value = &table.rows[grid.row][grid.column];
            let text = match value {
                serde_json::Value::String(text) => text.clone(),
                serde_json::Value::Null => String::new(),
                other => other.to_string(),
            };
            return vec![Effect::Copy(text)];
        }
        KeyCode::Char('Y') => return vec![Effect::Copy(export::to_tsv(table))],
        KeyCode::Char('w') => {
            state.dialog = Some(Dialog::Prompt {
                purpose: Purpose::SaveResults,
                input: "results.csv".into(),
            });
        }
        _ => return pane_key(state, key),
    }
    let widths = column_widths(table);
    tab.grid.follow(view.grid_height, &widths, view.grid_width);
    Vec::new()
}

fn dialog_key(state: &mut AppState, dialog: Dialog, key: KeyEvent) -> Vec<Effect> {
    match dialog {
        Dialog::Help => {}
        Dialog::Error(error) => {
            if !matches!(key.code, KeyCode::Esc | KeyCode::Enter | KeyCode::Char('q')) {
                state.dialog = Some(Dialog::Error(error));
            }
        }
        Dialog::Detail {
            title,
            text,
            scroll,
        } => {
            let lines = text.lines().count() as u16;
            let page = state.view.detail_height.max(1) as u16;
            let last = lines.saturating_sub(page);
            let scroll = match key.code {
                KeyCode::Esc | KeyCode::Enter | KeyCode::Char('q') => return Vec::new(),
                KeyCode::Char('y') => return vec![Effect::Copy(text)],
                KeyCode::Down | KeyCode::Char('j') => (scroll + 1).min(last),
                KeyCode::Up | KeyCode::Char('k') => scroll.saturating_sub(1),
                KeyCode::PageDown | KeyCode::Char(' ') => (scroll + page).min(last),
                KeyCode::PageUp => scroll.saturating_sub(page),
                KeyCode::Char('g') | KeyCode::Home => 0,
                KeyCode::Char('G') | KeyCode::End => last,
                _ => scroll,
            };
            state.dialog = Some(Dialog::Detail {
                title,
                text,
                scroll,
            });
        }
        Dialog::Prompt { purpose, mut input } => match key.code {
            KeyCode::Esc => {}
            KeyCode::Enter if !input.trim().is_empty() => return save_to(state, purpose, input),
            KeyCode::Backspace => {
                input.pop();
                state.dialog = Some(Dialog::Prompt { purpose, input });
            }
            KeyCode::Char(c) if !key.modifiers.contains(KeyModifiers::CONTROL) => {
                input.push(c);
                state.dialog = Some(Dialog::Prompt { purpose, input });
            }
            _ => state.dialog = Some(Dialog::Prompt { purpose, input }),
        },
        Dialog::ConfirmClose => {
            if matches!(key.code, KeyCode::Char('y') | KeyCode::Enter) {
                close_tab(state);
            }
        }
    }
    Vec::new()
}

fn save_to(state: &mut AppState, purpose: Purpose, path: String) -> Vec<Effect> {
    let path = path.trim().to_string();
    match purpose {
        Purpose::SaveQuery => {
            state.current_mut().path = Some(path);
            save_query(state)
        }
        Purpose::SaveResults => match state.current().result() {
            Some(table) => vec![Effect::Save {
                contents: export::for_file(table, &path),
                path,
            }],
            None => {
                state.status = Status::Error("there are no results to save".into());
                Vec::new()
            }
        },
    }
}

fn mouse_event(state: &mut AppState, mouse: Mouse) -> Vec<Effect> {
    if state.dialog.is_some() {
        return Vec::new();
    }
    state.completion = None;
    let scroll = match mouse.action {
        MouseAction::ScrollUp => -3,
        MouseAction::ScrollDown => 3,
        MouseAction::Click => 0,
    };
    match (mouse.pane, mouse.action) {
        (Focus::Tree, MouseAction::Click) => {
            let focused = state.focus == Focus::Tree;
            state.focus = Focus::Tree;
            let Some(row) = mouse.row else {
                return Vec::new();
            };
            let index = state.tree.top + row as usize;
            if index >= state.tree.rows().len() {
                return Vec::new();
            }
            let again = focused && index == state.tree.selected;
            state.tree.selected = index;
            set_context(state);
            if again {
                return toggle(state, false);
            }
        }
        (Focus::Tree, _) => {
            let count = state.tree.rows().len();
            state.tree.selected = state
                .tree
                .selected
                .saturating_add_signed(scroll)
                .min(count.saturating_sub(1));
            follow_tree(state);
            set_context(state);
        }
        (Focus::Editor, MouseAction::Click) => state.focus = Focus::Editor,
        (Focus::Editor, _) => {
            let height = state.view.editor_height.max(1);
            let editor = &mut state.current_mut().editor;
            for _ in 0..scroll.unsigned_abs() {
                match scroll < 0 {
                    true => editor.up(),
                    false => editor.down(),
                }
            }
            editor.follow(height);
        }
        (Focus::Results, action) => {
            state.focus = Focus::Results;
            let view = state.view;
            let tab = state.current_mut();
            let Some(table) = tab.result() else {
                return Vec::new();
            };
            let rows = table.rows.len();
            let widths = column_widths(table);
            match (action, mouse.row) {
                // The first row is the header
                (MouseAction::Click, Some(row)) if row > 0 => {
                    let index = tab.grid.top + row as usize - 1;
                    if index < rows {
                        tab.grid.row = index;
                    }
                }
                (MouseAction::Click, _) => {}
                _ => tab.grid.move_rows(scroll, rows),
            }
            tab.grid.follow(view.grid_height, &widths, view.grid_width);
        }
    }
    Vec::new()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::kusto::Column;
    use crate::testing::{cluster, schema};
    use serde_json::json;
    use std::time::Duration;

    fn press(state: &mut AppState, code: KeyCode) -> Vec<Effect> {
        update(state, Event::Key(KeyEvent::new(code, KeyModifiers::NONE)))
    }

    fn press_with(state: &mut AppState, code: KeyCode, modifiers: KeyModifiers) -> Vec<Effect> {
        update(state, Event::Key(KeyEvent::new(code, modifiers)))
    }

    fn typed(state: &mut AppState, text: &str) {
        for c in text.chars() {
            match c {
                '\n' => press(state, KeyCode::Enter),
                c => press(state, KeyCode::Char(c)),
            };
        }
    }

    fn msg(state: &mut AppState, msg: Msg) -> Vec<Effect> {
        update(state, Event::Msg(msg))
    }

    /// The app with the `help` cluster listed, its `Samples` database open and the tree focused.
    fn browsing() -> AppState {
        let (mut state, _) = AppState::new();
        msg(&mut state, Msg::Clusters(Ok(vec![cluster("help")])));
        state.focus = Focus::Tree;
        press(&mut state, KeyCode::Enter);
        msg(
            &mut state,
            Msg::Databases {
                cluster: "https://help.kusto.windows.net".into(),
                result: Ok(vec!["Samples".into()]),
            },
        );
        press(&mut state, KeyCode::Char('j'));
        press(&mut state, KeyCode::Enter);
        msg(
            &mut state,
            Msg::Schema {
                cluster: "https://help.kusto.windows.net".into(),
                database: "Samples".into(),
                result: Ok(schema()),
            },
        );
        state
    }

    fn response(rows: usize) -> QueryResponse {
        QueryResponse {
            tables: vec![DataTable {
                name: "PrimaryResult".into(),
                columns: vec![
                    Column {
                        name: "State".into(),
                        kind: "string".into(),
                    },
                    Column {
                        name: "Payload".into(),
                        kind: "dynamic".into(),
                    },
                ],
                rows: (0..rows)
                    .map(|i| vec![json!(format!("S{i}")), json!({ "n": i })])
                    .collect(),
            }],
            duration: Duration::from_millis(250),
            ..QueryResponse::default()
        }
    }

    #[test]
    fn starts_listing_clusters() {
        let (state, effects) = AppState::new();
        assert_eq!(effects, vec![Effect::ListClusters]);
        assert_eq!(state.tree.clusters, Load::Loading);
        assert_eq!(state.tabs.len(), 1);
        assert_eq!(state.focus, Focus::Editor);
    }

    #[test]
    fn shows_saved_clusters_while_listing_them_again() {
        let (state, effects) = AppState::with_clusters(Some(vec![cluster("help")]));
        assert_eq!(effects, vec![Effect::ListClusters]);
        assert_eq!(state.tree.rows()[0].label, "help");
    }

    #[test]
    fn keeps_saved_clusters_when_listing_fails() {
        let (mut state, _) = AppState::with_clusters(Some(vec![cluster("help")]));
        msg(&mut state, Msg::Clusters(Err("az login".into())));
        assert_eq!(state.tree.rows()[0].label, "help");
        assert_eq!(state.status, Status::Error("az login".into()));
    }

    #[test]
    fn opening_a_cluster_lists_its_databases() {
        let (mut state, _) = AppState::new();
        msg(&mut state, Msg::Clusters(Ok(vec![cluster("help")])));
        state.focus = Focus::Tree;

        let effects = press(&mut state, KeyCode::Char('l'));

        assert_eq!(
            effects,
            vec![Effect::ListDatabases {
                cluster: "https://help.kusto.windows.net".into()
            }]
        );
        assert_eq!(state.tree.rows()[1].label, "loading…");
    }

    #[test]
    fn opening_a_database_loads_its_schema_and_runs_queries_there() {
        let state = browsing();

        let tab = state.current();
        assert_eq!(tab.database.as_deref(), Some("Samples"));
        assert_eq!(
            tab.cluster.as_deref(),
            Some("https://help.kusto.windows.net")
        );
        assert_eq!(tab.title(), "help.Samples");
        let labels: Vec<_> = state.tree.rows().iter().map(|r| r.label.clone()).collect();
        assert_eq!(
            labels,
            vec![
                "help",
                "Samples",
                "Tables",
                "Materialized Views",
                "Functions"
            ]
        );
    }

    #[test]
    fn opens_tables_to_show_columns_and_closes_them_again() {
        let mut state = browsing();
        press(&mut state, KeyCode::Char('j'));
        press(&mut state, KeyCode::Enter);
        press(&mut state, KeyCode::Char('j'));
        press(&mut state, KeyCode::Char('l'));

        let labels: Vec<_> = state.tree.rows().iter().map(|r| r.label.clone()).collect();
        assert_eq!(labels[3..6], ["StormEvents", "StartTime", "State"]);

        press(&mut state, KeyCode::Char('j'));
        press(&mut state, KeyCode::Char('h'));
        assert_eq!(state.tree.selected, 3);
        press(&mut state, KeyCode::Char('h'));
        assert_eq!(state.tree.rows().len(), 6);
    }

    #[test]
    fn puts_names_in_the_query() {
        let mut state = browsing();
        press(&mut state, KeyCode::Char('j'));
        press(&mut state, KeyCode::Enter);
        press(&mut state, KeyCode::Char('j'));
        press(&mut state, KeyCode::Char('i'));

        assert_eq!(state.current().editor.text(), "StormEvents");
        assert_eq!(state.focus, Focus::Editor);
    }

    #[test]
    fn brackets_names_that_are_not_identifiers() {
        assert_eq!(quoted("Storm Events"), "['Storm Events']");
        assert_eq!(quoted("1st"), "['1st']");
        assert_eq!(quoted("State"), "State");
    }

    #[test]
    fn runs_the_query_under_the_cursor() {
        let mut state = browsing();
        state.focus = Focus::Editor;
        press(&mut state, KeyCode::Char('i'));
        typed(&mut state, "A\n| take 1\n\nStormEvents\n| count");
        press(&mut state, KeyCode::Esc);

        let effects = press(&mut state, KeyCode::F(5));

        assert_eq!(
            effects,
            vec![Effect::Run {
                id: 1,
                cluster: "https://help.kusto.windows.net".into(),
                database: "Samples".into(),
                text: "StormEvents\n| count".into(),
            }]
        );
        assert_eq!(state.current().running, Some(1));
    }

    #[test]
    fn runs_with_shift_enter_and_ctrl_r() {
        let mut state = browsing();
        state.focus = Focus::Editor;
        press(&mut state, KeyCode::Char('i'));
        typed(&mut state, "print 1");

        assert_eq!(
            press_with(&mut state, KeyCode::Enter, KeyModifiers::SHIFT).len(),
            1
        );
        assert_eq!(
            press_with(&mut state, KeyCode::Char('r'), KeyModifiers::CONTROL).len(),
            1
        );
        assert_eq!(state.current().editor.text(), "print 1");
    }

    #[test]
    fn asks_for_a_database_before_running() {
        let (mut state, _) = AppState::new();
        press(&mut state, KeyCode::Char('i'));
        typed(&mut state, "print 1");

        assert!(press(&mut state, KeyCode::F(5)).is_empty());
        assert!(matches!(state.status, Status::Error(_)));
    }

    #[test]
    fn shows_the_results_of_a_query() {
        let mut state = browsing();
        state.focus = Focus::Editor;
        press(&mut state, KeyCode::Char('i'));
        typed(&mut state, "StormEvents");
        press(&mut state, KeyCode::F(5));

        msg(
            &mut state,
            Msg::Ran {
                id: 1,
                result: Ok(response(3)),
            },
        );

        let tab = state.current();
        assert_eq!(tab.running, None);
        assert_eq!(tab.result().unwrap().rows.len(), 3);
        assert_eq!(state.status, Status::Info("3 rows in 0.250s".into()));
    }

    #[test]
    fn explains_a_failed_query() {
        let mut state = browsing();
        state.focus = Focus::Editor;
        press(&mut state, KeyCode::Char('i'));
        typed(&mut state, "nope");
        press(&mut state, KeyCode::F(5));

        msg(
            &mut state,
            Msg::Ran {
                id: 1,
                result: Err("SEM0100: nope".into()),
            },
        );

        assert_eq!(state.dialog, Some(Dialog::Error("SEM0100: nope".into())));
        press(&mut state, KeyCode::Esc);
        assert_eq!(state.dialog, None);
    }

    fn with_results(rows: usize) -> AppState {
        let mut state = browsing();
        state.current_mut().response = Some(response(rows));
        state.focus = Focus::Results;
        state
    }

    #[test]
    fn moves_around_the_grid() {
        let mut state = with_results(30);
        press(&mut state, KeyCode::Char('j'));
        press(&mut state, KeyCode::Char('l'));
        assert_eq!(
            (state.current().grid.row, state.current().grid.column),
            (1, 1)
        );
        press(&mut state, KeyCode::Char('G'));
        assert_eq!(state.current().grid.row, 29);
        assert_eq!(state.current().grid.top, 20);
        press(&mut state, KeyCode::Char('g'));
        press(&mut state, KeyCode::Char('g'));
        assert_eq!(state.current().grid.row, 0);
        press(&mut state, KeyCode::Char('0'));
        assert_eq!(state.current().grid.column, 0);
    }

    #[test]
    fn spells_out_a_cell_and_a_row() {
        let mut state = with_results(2);
        press(&mut state, KeyCode::Char('l'));
        press(&mut state, KeyCode::Enter);
        assert_eq!(
            state.dialog,
            Some(Dialog::Detail {
                title: "Payload".into(),
                text: "{\n  \"n\": 0\n}".into(),
                scroll: 0
            })
        );
        press(&mut state, KeyCode::Esc);
        press(&mut state, KeyCode::Char('v'));
        assert!(matches!(&state.dialog, Some(Dialog::Detail { title, .. }) if title == "Row 1"));
    }

    #[test]
    fn copies_a_cell_and_the_table() {
        let mut state = with_results(1);
        assert_eq!(
            press(&mut state, KeyCode::Char('y')),
            vec![Effect::Copy("S0".into())]
        );
        assert_eq!(
            press(&mut state, KeyCode::Char('Y')),
            vec![Effect::Copy("State\tPayload\nS0\t{\"n\":0}".into())]
        );
    }

    #[test]
    fn saves_the_results_to_a_file() {
        let mut state = with_results(1);
        press(&mut state, KeyCode::Char('w'));
        for _ in 0.."results.csv".len() {
            press(&mut state, KeyCode::Backspace);
        }
        typed(&mut state, "out.json");

        let effects = press(&mut state, KeyCode::Enter);

        assert_eq!(effects.len(), 1);
        assert!(
            matches!(&effects[0], Effect::Save { path, contents } if path == "out.json" && contents.starts_with('['))
        );
    }

    #[test]
    fn shows_the_stats_instead_of_the_table() {
        let mut state = with_results(1);
        press(&mut state, KeyCode::Char('s'));
        assert!(state.current().stats);
    }

    #[test]
    fn saves_the_query_after_asking_for_a_name() {
        let (mut state, _) = AppState::new();
        press(&mut state, KeyCode::Char('i'));
        typed(&mut state, "print 1");
        press_with(&mut state, KeyCode::Char('s'), KeyModifiers::CONTROL);
        assert!(matches!(
            state.dialog,
            Some(Dialog::Prompt {
                purpose: Purpose::SaveQuery,
                ..
            })
        ));

        let effects = press(&mut state, KeyCode::Enter);

        assert_eq!(
            effects,
            vec![Effect::Save {
                path: "query.kql".into(),
                contents: "print 1".into()
            }]
        );
        assert_eq!(state.current().title(), "query.kql");
        assert_eq!(state.current().editor.vim.mode, VimMode::Normal);
    }

    #[test]
    fn opens_switches_and_closes_tabs() {
        let mut state = browsing();
        press_with(&mut state, KeyCode::Char('t'), KeyModifiers::CONTROL);
        assert_eq!(state.tabs.len(), 2);
        assert_eq!(state.tab, 1);
        assert_eq!(state.current().database.as_deref(), Some("Samples"));

        press_with(&mut state, KeyCode::Right, KeyModifiers::ALT);
        assert_eq!(state.tab, 0);
        press_with(&mut state, KeyCode::Left, KeyModifiers::ALT);
        assert_eq!(state.tab, 1);

        press_with(&mut state, KeyCode::Char('w'), KeyModifiers::CONTROL);
        assert_eq!(state.tabs.len(), 1);
    }

    #[test]
    fn asks_before_closing_a_query_that_was_never_saved() {
        let (mut state, _) = AppState::new();
        press_with(&mut state, KeyCode::Char('t'), KeyModifiers::CONTROL);
        press(&mut state, KeyCode::Char('i'));
        typed(&mut state, "StormEvents");

        press_with(&mut state, KeyCode::Char('w'), KeyModifiers::CONTROL);
        assert_eq!(state.dialog, Some(Dialog::ConfirmClose));
        press(&mut state, KeyCode::Esc);
        assert_eq!(state.tabs.len(), 2);
        assert_eq!(state.current().editor.text(), "StormEvents");
    }

    #[test]
    fn asks_before_closing_a_changed_saved_query() {
        let (mut state, _) = AppState::new();
        state.current_mut().path = Some("q.kql".into());
        press(&mut state, KeyCode::Char('i'));
        typed(&mut state, "x");

        press_with(&mut state, KeyCode::Char('w'), KeyModifiers::CONTROL);
        assert_eq!(state.dialog, Some(Dialog::ConfirmClose));
        press(&mut state, KeyCode::Char('y'));
        assert_eq!(state.current().editor.text(), "");
    }

    #[test]
    fn suggests_operators_after_a_pipe_and_accepts_one() {
        let mut state = browsing();
        state.focus = Focus::Editor;
        press(&mut state, KeyCode::Char('i'));
        typed(&mut state, "StormEvents | ");
        assert!(state.completion.is_some());
        typed(&mut state, "summ");
        assert_eq!(state.completion.as_ref().unwrap().items[0], "summarize");

        press(&mut state, KeyCode::Tab);

        assert_eq!(state.current().editor.text(), "StormEvents | summarize");
        assert_eq!(state.completion, None);
    }

    #[test]
    fn suggests_columns_when_asked() {
        let mut state = browsing();
        state.focus = Focus::Editor;
        press(&mut state, KeyCode::Char('i'));
        typed(&mut state, "StormEvents | where Stat");
        assert_eq!(state.completion, None);

        press_with(&mut state, KeyCode::Char(' '), KeyModifiers::CONTROL);
        press(&mut state, KeyCode::Enter);

        assert_eq!(state.current().editor.text(), "StormEvents | where State");
    }

    #[test]
    fn esc_leaves_suggestions_then_insert_mode() {
        let mut state = browsing();
        state.focus = Focus::Editor;
        press(&mut state, KeyCode::Char('i'));
        typed(&mut state, "T | ");
        press(&mut state, KeyCode::Esc);
        assert_eq!(state.completion, None);
        assert_eq!(state.current().editor.vim.mode, VimMode::Insert);
        press(&mut state, KeyCode::Esc);
        assert_eq!(state.current().editor.vim.mode, VimMode::Normal);
    }

    #[test]
    fn tab_moves_between_panes_and_q_quits() {
        let (mut state, _) = AppState::new();
        press(&mut state, KeyCode::Tab);
        assert_eq!(state.focus, Focus::Results);
        press(&mut state, KeyCode::Tab);
        assert_eq!(state.focus, Focus::Tree);
        press(&mut state, KeyCode::Char('q'));
        assert!(state.quit);
    }

    #[test]
    fn altgr_types_instead_of_running_a_shortcut() {
        let (mut state, _) = AppState::new();
        state.focus = Focus::Editor;
        press(&mut state, KeyCode::Char('i'));
        press_with(
            &mut state,
            KeyCode::Char('|'),
            KeyModifiers::CONTROL | KeyModifiers::ALT,
        );
        press_with(
            &mut state,
            KeyCode::Char('q'),
            KeyModifiers::CONTROL | KeyModifiers::ALT,
        );
        assert!(!state.quit);
        let text = state.current().editor.text();
        assert!(text.contains('|'));
        assert!(text.contains('q'));
    }

    #[test]
    fn reopens_the_databases_the_last_run_left_open() {
        let (mut state, _) = AppState::new();
        state.reopen = vec![("https://help.kusto.windows.net".into(), "Samples".into())];

        let effects = msg(&mut state, Msg::Clusters(Ok(vec![cluster("help")])));
        assert_eq!(
            effects,
            vec![Effect::ListDatabases {
                cluster: "https://help.kusto.windows.net".into()
            }]
        );
        let effects = msg(
            &mut state,
            Msg::Databases {
                cluster: "https://help.kusto.windows.net".into(),
                result: Ok(vec!["Other".into(), "Samples".into()]),
            },
        );
        assert_eq!(
            effects,
            vec![Effect::LoadSchema {
                cluster: "https://help.kusto.windows.net".into(),
                database: "Samples".into()
            }]
        );
        assert!(state.reopen.is_empty());
    }

    #[test]
    fn clicking_a_selected_tree_row_opens_it() {
        let (mut state, _) = AppState::new();
        msg(&mut state, Msg::Clusters(Ok(vec![cluster("help")])));
        let click = Mouse {
            action: MouseAction::Click,
            pane: Focus::Tree,
            row: Some(0),
        };
        update(&mut state, Event::Mouse(click));
        let effects = update(&mut state, Event::Mouse(click));
        assert_eq!(effects.len(), 1);
        assert_eq!(state.focus, Focus::Tree);
    }
}
