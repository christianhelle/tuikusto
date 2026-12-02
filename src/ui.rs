//! Draws the state on the terminal.

use ratatui::Frame;
use ratatui::layout::{Constraint, Layout, Margin, Position, Rect, Size};
use ratatui::style::{Color, Modifier, Style};
use ratatui::text::{Line, Span};
use ratatui::widgets::{
    Block, Cell, Clear, List, ListItem, ListState, Paragraph, Row, Scrollbar, ScrollbarOrientation,
    ScrollbarState, Table, Wrap,
};

use crate::editor::{Editor, Pos};
use crate::grid::{cell_text, column_widths, columns_that_fit};
use crate::kql::highlight_kql;
use crate::kusto::QueryStats;
use crate::state::{AppState, Dialog, Focus, Purpose, QueryTab, Status, View};
use crate::tree::RowKind;
use crate::vim::VimMode;

/// Where each part of the screen goes.
#[derive(Debug, Default, Clone, Copy)]
struct Panes {
    tree: Rect,
    tabs: Rect,
    editor: Rect,
    results: Rect,
    status: Rect,
}

/// Lays out the panes, leaving all the room to the focused pane when zoomed.
fn panes(area: Rect, tree_hidden: bool, zoomed: Option<Focus>) -> Panes {
    let [main, status] = Layout::vertical([Constraint::Fill(1), Constraint::Length(1)]).areas(area);
    let tree_width = if tree_hidden {
        Constraint::Length(0)
    } else {
        Constraint::Percentage(25)
    };
    let [tree, right] = Layout::horizontal([tree_width, Constraint::Fill(1)]).areas(main);
    let [tabs, editor, results] = Layout::vertical([
        Constraint::Length(1),
        Constraint::Percentage(40),
        Constraint::Fill(1),
    ])
    .areas(right);
    let mut panes = Panes {
        tree,
        tabs,
        editor,
        results,
        status,
    };
    if let Some(focus) = zoomed {
        let [tabs, rest] =
            Layout::vertical([Constraint::Length(1), Constraint::Fill(1)]).areas(main);
        panes = Panes {
            status,
            ..Panes::default()
        };
        match focus {
            Focus::Tree => panes.tree = main,
            Focus::Editor => (panes.tabs, panes.editor) = (tabs, rest),
            Focus::Results => (panes.tabs, panes.results) = (tabs, rest),
        }
    }
    panes
}

fn zoomed(state: &AppState) -> Option<Focus> {
    state.zoomed.then_some(state.focus)
}

/// How big the panes are on a terminal of this size.
pub fn measure(size: Size, state: &AppState) -> View {
    let panes = panes(
        Rect::from((Position::ORIGIN, size)),
        state.tree_hidden,
        zoomed(state),
    );
    let inner = |rect: Rect| usize::from(rect.height.saturating_sub(2));
    View {
        tree_height: inner(panes.tree),
        editor_height: inner(panes.editor),
        // Less the title row and the header
        grid_height: inner(panes.results).saturating_sub(1),
        grid_width: usize::from(panes.results.width.saturating_sub(2)),
        detail_height: usize::from(size.height.saturating_sub(6)),
    }
}

/// The pane at a point on a terminal of this size, with the row inside its
/// borders the point is on, or `None` for the row when it is on a border.
pub fn pane_at(size: Size, at: Position, state: &AppState) -> Option<(Focus, Option<u16>)> {
    let panes = panes(
        Rect::from((Position::ORIGIN, size)),
        state.tree_hidden,
        zoomed(state),
    );
    [
        (Focus::Tree, panes.tree),
        (Focus::Editor, panes.editor),
        (Focus::Results, panes.results),
    ]
    .into_iter()
    .find(|(_, area)| area.contains(at))
    .map(|(pane, area)| {
        let inner = area.inner(Margin::new(1, 1));
        let row = inner.contains(at).then(|| at.y - inner.y);
        (pane, row)
    })
}

pub fn draw(frame: &mut Frame, state: &AppState) {
    let panes = panes(frame.area(), state.tree_hidden, zoomed(state));
    draw_tree(frame, state, panes.tree);
    draw_tabs(frame, state, panes.tabs);
    draw_editor(frame, state, panes.editor);
    draw_results(frame, state, panes.results);
    draw_status(frame, state, panes.status);
    if state.completion.is_some() && state.focus == Focus::Editor {
        draw_completion(frame, state, panes.editor);
    }
    match &state.dialog {
        Some(Dialog::Help) => draw_help(frame),
        Some(Dialog::Error(error)) => draw_error(frame, error),
        Some(Dialog::Detail {
            title,
            text,
            scroll,
        }) => draw_detail(frame, title, text, *scroll),
        Some(Dialog::Prompt { purpose, input }) => draw_prompt(frame, *purpose, input),
        Some(Dialog::ConfirmClose) => draw_confirm_close(frame, state.current()),
        None => {}
    }
}

fn draw_tree(frame: &mut Frame, state: &AppState, area: Rect) {
    if area.is_empty() {
        return;
    }
    let rows = state.tree.rows();
    let items: Vec<ListItem> = rows
        .iter()
        .map(|row| {
            let marker = match row.open {
                Some(true) => "▾ ",
                Some(false) => "▸ ",
                None => "  ",
            };
            let indent = "  ".repeat(row.depth);
            let label_style = match row.kind {
                RowKind::Container if row.depth == 0 => Style::new().add_modifier(Modifier::BOLD),
                RowKind::Container | RowKind::Name => Style::new(),
                RowKind::Note => Style::new().fg(Color::DarkGray),
                RowKind::Error => Style::new().fg(Color::Red),
            };
            let mut spans = vec![
                Span::raw(format!("{indent}{marker}")),
                Span::styled(row.label.clone(), label_style),
            ];
            if !row.detail.is_empty() {
                spans.push(Span::styled(
                    format!(" {}", row.detail),
                    Style::new().fg(Color::DarkGray),
                ));
            }
            ListItem::new(Line::from(spans))
        })
        .collect();
    let list = List::new(items)
        .block(pane("Connections", state, Focus::Tree))
        .highlight_style(Style::new().add_modifier(Modifier::REVERSED));
    let mut list_state = ListState::default()
        .with_selected(Some(state.tree.selected))
        .with_offset(state.tree.top);
    frame.render_stateful_widget(list, area, &mut list_state);
    draw_scrollbar(
        frame,
        area.inner(Margin::new(0, 1)),
        rows.len(),
        list_state.offset(),
    );
}

/// The query tabs in a row, the current one picked out.
fn draw_tabs(frame: &mut Frame, state: &AppState, area: Rect) {
    if area.is_empty() {
        return;
    }
    let mut spans = Vec::new();
    for (index, tab) in state.tabs.iter().enumerate() {
        let running = if tab.running.is_some() { " ⟳" } else { "" };
        let text = format!(" {}{running} ", tab.title());
        let style = if index == state.tab {
            Style::new()
                .fg(Color::Black)
                .bg(Color::Cyan)
                .add_modifier(Modifier::BOLD)
        } else {
            Style::new().fg(Color::Gray)
        };
        spans.push(Span::styled(text, style));
        spans.push(Span::raw(" "));
    }
    frame.render_widget(Paragraph::new(Line::from(spans)), area);
}

fn draw_editor(frame: &mut Frame, state: &AppState, area: Rect) {
    if area.is_empty() {
        return;
    }
    let tab = state.current();
    let title = match (&tab.database, tab.cluster.is_some()) {
        (Some(database), true) => format!("Query: {}/{database}", tab.cluster_name),
        _ => "Query: pick a database in the connections".to_string(),
    };
    let focused = state.focus == Focus::Editor && state.dialog.is_none();
    let block = pane(title, state, Focus::Editor);
    draw_code(frame, &tab.editor, block, focused, area);
}

/// Draws text being edited with numbered, coloured lines, scrolled to show the
/// cursor, which shows while the pane has the focus.
fn draw_code(frame: &mut Frame, editor: &Editor, block: Block, focused: bool, area: Rect) {
    let lines = editor.lines();
    let gutter = editor.number_width();
    let (row, column) = editor.cursor();
    let numbered: Vec<Line> = lines
        .iter()
        .zip(gutter_numbers(editor, focused))
        .enumerate()
        .map(|(index, (line, number))| {
            // The cursor's own number is picked out while the cursor shows
            let style = match focused && index == row {
                true => Style::new().add_modifier(Modifier::BOLD),
                false => Style::new().fg(Color::DarkGray),
            };
            let mut spans = vec![Span::styled(number, style)];
            spans.extend(highlight_kql(line).spans);
            Line::from(spans)
        })
        .collect();
    let scroll = editor.scroll(usize::from(area.height.saturating_sub(2)));
    let block = if focused {
        block.title(mode_badge(editor.vim.mode).right_aligned())
    } else {
        block
    };
    let paragraph = Paragraph::new(numbered)
        .block(block)
        .scroll((u16::try_from(scroll).unwrap_or(u16::MAX), 0));
    frame.render_widget(paragraph, area);
    draw_scrollbar(frame, area.inner(Margin::new(0, 1)), lines.len(), scroll);
    if let Some(range) = editor.vim.selection(editor.cursor()) {
        let scroll = u16::try_from(scroll).unwrap_or(u16::MAX);
        draw_picked(
            frame,
            range,
            &line_widths(editor),
            scroll,
            code_area(editor, area),
        );
    }
    if focused {
        let x = area.x + 1 + u16::try_from(gutter + 1 + column).unwrap_or(u16::MAX);
        let y = area.y + 1 + u16::try_from(row - scroll).unwrap_or(u16::MAX);
        frame.set_cursor_position((x.min(area.right().saturating_sub(2)), y));
    }
}

/// The number down the left of an editor for one of its lines: its own number
/// on the cursor's line, and otherwise how many lines away from it.
fn line_number(editor: &Editor, row: usize) -> usize {
    let (cursor, _) = editor.cursor();
    match row {
        row if row == cursor => row + 1,
        row => row.abs_diff(cursor),
    }
}

/// The numbers down the left of an editor, relative to the cursor while the
/// pane has the focus, and otherwise every line's own number.
fn gutter_numbers(editor: &Editor, focused: bool) -> Vec<String> {
    let width = editor.number_width();
    (0..editor.lines().len())
        .map(|row| match focused {
            true => line_number(editor, row),
            false => row + 1,
        })
        .map(|number| format!("{number:>width$} "))
        .collect()
}

/// Where the text of a pane drawn by [`draw_code`] shows: inside its borders,
/// right of the line numbers.
fn code_area(editor: &Editor, area: Rect) -> Rect {
    let inner = area.inner(Margin::new(1, 1));
    let numbers = u16::try_from(editor.number_width() + 1).unwrap_or(u16::MAX);
    Rect {
        x: inner.x + numbers,
        width: inner.width.saturating_sub(numbers),
        ..inner
    }
}

fn line_widths(editor: &Editor) -> Vec<usize> {
    editor
        .lines()
        .iter()
        .map(|line| line.chars().count())
        .collect()
}

/// Reverses picked text, from its first to its last character as lines and
/// columns, as far as each line reaches, in the text shown in `inner`.
fn draw_picked(
    frame: &mut Frame,
    (start, end): (Pos, Pos),
    widths: &[usize],
    scroll: u16,
    inner: Rect,
) {
    for row in 0..inner.height {
        let line = usize::from(scroll) + usize::from(row);
        if line < start.0 || line > end.0 {
            continue;
        }
        let width = widths.get(line).copied().unwrap_or(0);
        let from = if line == start.0 { start.1 } else { 0 };
        let to = if line == end.0 {
            end.1.saturating_add(1).min(width)
        } else {
            width
        };
        for column in from..to.min(usize::from(inner.width)) {
            let x = inner.x + u16::try_from(column).unwrap_or(u16::MAX);
            if let Some(cell) = frame.buffer_mut().cell_mut((x, inner.y + row)) {
                cell.modifier.insert(Modifier::REVERSED);
            }
        }
    }
}

/// The title of the results: the result tables, then the stats, with the shown one picked out.
fn results_title(tab: &QueryTab) -> Line<'static> {
    let mut spans = vec![Span::raw("Results")];
    let Some(response) = &tab.response else {
        return Line::from(spans);
    };
    let picked = Style::new()
        .fg(Color::Black)
        .bg(Color::Cyan)
        .add_modifier(Modifier::BOLD);
    spans.push(Span::raw(" "));
    let many = response.tables.len() > 1;
    for (index, table) in response.tables.iter().enumerate() {
        let name = match many {
            true => format!(" {} {} ({}) ", table.name, index + 1, table.rows.len()),
            false => format!(" {} ({}) ", table.name, table.rows.len()),
        };
        let style = match !tab.stats && index == tab.table {
            true => picked,
            false => Style::new(),
        };
        spans.push(Span::styled(name, style));
    }
    let style = if tab.stats { picked } else { Style::new() };
    spans.push(Span::styled(" Stats ", style));
    Line::from(spans)
}

fn draw_results(frame: &mut Frame, state: &AppState, area: Rect) {
    if area.is_empty() {
        return;
    }
    let tab = state.current();
    let block = pane(results_title(tab), state, Focus::Results);
    let inner = block.inner(area);
    frame.render_widget(block, area);
    if tab.running.is_some() {
        let text = Line::styled("Running…", Style::new().fg(Color::DarkGray));
        frame.render_widget(Paragraph::new(text), inner);
        return;
    }
    let Some(response) = &tab.response else {
        let hint = Line::styled(
            "Write a query and press F5 to run the one under the cursor",
            Style::new().fg(Color::DarkGray),
        );
        frame.render_widget(Paragraph::new(hint), inner);
        return;
    };
    if tab.stats {
        draw_stats(frame, &response.stats, response.duration, inner);
        return;
    }
    let Some(table) = tab.result() else {
        let text = Line::styled(
            "The query returned no tables",
            Style::new().fg(Color::DarkGray),
        );
        frame.render_widget(Paragraph::new(text), inner);
        return;
    };
    let widths = column_widths(table);
    let grid = tab.grid;
    let shown = columns_that_fit(&widths, grid.left, usize::from(inner.width));
    let columns = grid.left..(grid.left + shown).min(table.columns.len());
    let focused = state.focus == Focus::Results;
    let header = Row::new(columns.clone().map(|c| {
        Cell::from(table.columns[c].name.clone())
            .style(Style::new().fg(Color::Cyan).add_modifier(Modifier::BOLD))
    }));
    let height = usize::from(inner.height.saturating_sub(1));
    let rows = table
        .rows
        .iter()
        .enumerate()
        .skip(grid.top)
        .take(height)
        .map(|(r, values)| {
            Row::new(columns.clone().map(|c| {
                let value = values.get(c).cloned().unwrap_or_default();
                let mut style = match value {
                    serde_json::Value::Null => Style::new().fg(Color::DarkGray),
                    serde_json::Value::Number(_) => Style::new().fg(Color::Yellow),
                    serde_json::Value::Bool(_) => Style::new().fg(Color::Magenta),
                    serde_json::Value::Object(_) | serde_json::Value::Array(_) => {
                        Style::new().fg(Color::Green)
                    }
                    serde_json::Value::String(_) => Style::new(),
                };
                if r == grid.row {
                    style = style.bg(Color::DarkGray);
                    if c == grid.column && focused {
                        style = style.add_modifier(Modifier::REVERSED);
                    }
                }
                Cell::from(cell_text(&value)).style(style)
            }))
        });
    let constraints: Vec<Constraint> = columns
        .clone()
        .map(|c| Constraint::Length(u16::try_from(widths[c]).unwrap_or(u16::MAX)))
        .collect();
    let table_widget = Table::new(rows, constraints)
        .header(header)
        .column_spacing(1);
    frame.render_widget(table_widget, inner);
    draw_scrollbar(
        frame,
        Rect {
            y: area.y + 2,
            height: area.height.saturating_sub(3),
            ..area
        },
        table.rows.len(),
        grid.top,
    );
}

fn draw_stats(frame: &mut Frame, stats: &QueryStats, duration: std::time::Duration, area: Rect) {
    let count = |value: Option<u64>| value.map_or("-".to_string(), |v| v.to_string());
    let of = |part: Option<u64>, whole: Option<u64>| format!("{} of {}", count(part), count(whole));
    let rows = vec![
        ("Client duration", format!("{:.3}s", duration.as_secs_f64())),
        (
            "Execution time",
            stats
                .execution_time
                .map_or("-".into(), |seconds| format!("{seconds:.3}s")),
        ),
        ("CPU time", stats.cpu.clone().unwrap_or_else(|| "-".into())),
        (
            "Peak memory per node",
            stats.peak_memory.map_or("-".into(), |bytes| {
                format!("{:.1} MB", bytes as f64 / 1_048_576.0)
            }),
        ),
        (
            "Extents scanned",
            of(stats.extents_scanned, stats.extents_total),
        ),
        ("Rows scanned", of(stats.rows_scanned, stats.rows_total)),
        (
            "Result size",
            stats
                .result_size
                .map_or("-".into(), |b| format!("{b} bytes")),
        ),
    ];
    let table = Table::new(
        rows.into_iter().map(|(name, value)| {
            Row::new([
                Cell::from(name).style(Style::new().fg(Color::Cyan)),
                Cell::from(value),
            ])
        }),
        [Constraint::Length(22), Constraint::Fill(1)],
    );
    frame.render_widget(table, area);
}

/// The words offered for the cursor, below it.
fn draw_completion(frame: &mut Frame, state: &AppState, editor_area: Rect) {
    let Some(completion) = &state.completion else {
        return;
    };
    let editor = &state.current().editor;
    let (row, column) = editor.cursor();
    let scroll = editor.scroll(usize::from(editor_area.height.saturating_sub(2)));
    let prefix = completion.prefix.chars().count();
    let x = editor_area.x
        + 1
        + u16::try_from(editor.number_width() + 1 + column.saturating_sub(prefix)).unwrap_or(0);
    let y = editor_area.y + 2 + u16::try_from(row - scroll).unwrap_or(0);
    let width = completion
        .items
        .iter()
        .map(|item| item.chars().count())
        .max()
        .unwrap_or(0)
        .clamp(10, 40) as u16
        + 2;
    let screen = frame.area();
    let height = (completion.items.len() as u16 + 2).min(10);
    let below = screen.height.saturating_sub(y + 1);
    let y = if below < height {
        y.saturating_sub(height + 1)
    } else {
        y
    };
    let area = Rect {
        x: x.min(screen.width.saturating_sub(width)),
        y,
        width,
        height,
    }
    .intersection(screen);
    let items: Vec<ListItem> = completion
        .items
        .iter()
        .map(|item| ListItem::new(item.as_str()))
        .collect();
    let list = List::new(items)
        .block(Block::bordered().border_style(Style::new().fg(Color::Cyan)))
        .highlight_style(Style::new().fg(Color::Black).bg(Color::Cyan));
    let mut list_state = ListState::default().with_selected(Some(completion.selected));
    frame.render_widget(Clear, area);
    frame.render_stateful_widget(list, area, &mut list_state);
}

/// Draws a scrollbar thumb on the right border of `area`, the rows that show
/// `total` lines from `offset` on, when they do not all fit.
fn draw_scrollbar(frame: &mut Frame, area: Rect, total: usize, offset: usize) {
    let viewport = usize::from(area.height);
    if total <= viewport {
        return;
    }
    // One position for each offset the rows can scroll to
    let mut scrollbar = ScrollbarState::new(total - viewport + 1)
        .position(offset)
        .viewport_content_length(viewport);
    let bar = Scrollbar::new(ScrollbarOrientation::VerticalRight)
        .begin_symbol(None)
        .end_symbol(None)
        .track_symbol(None);
    frame.render_stateful_widget(bar, area, &mut scrollbar);
}

/// A bordered pane, highlighted when it has focus.
fn pane<'a>(title: impl Into<Line<'a>>, state: &AppState, focus: Focus) -> Block<'a> {
    let colour = if state.focus == focus {
        Color::Cyan
    } else {
        Color::DarkGray
    };
    Block::bordered()
        .title(title)
        .border_style(Style::new().fg(colour))
}

/// The name of a Vim mode on a background of its own colour, like Vim's status line.
fn mode_badge(mode: VimMode) -> Line<'static> {
    let colour = match mode {
        VimMode::Normal => Color::Blue,
        VimMode::Insert => Color::Green,
        VimMode::Visual | VimMode::VisualLine => Color::Magenta,
    };
    let style = Style::new()
        .fg(Color::Black)
        .bg(colour)
        .add_modifier(Modifier::BOLD);
    Line::from(Span::styled(format!(" {} ", mode.label()), style))
}

fn draw_status(frame: &mut Frame, state: &AppState, area: Rect) {
    let hint = match state.focus {
        _ if state.zoomed => "z unzoom · Tab next pane · ? help · q quit",
        Focus::Tree => "Enter open · i insert name · r refresh · Tab next pane · ? help · q quit",
        Focus::Editor => "i insert · F5 run · Ctrl-T new tab · Ctrl-Space complete · ? help",
        Focus::Results => "Enter cell · y copy · Y copy table · w save · s stats · ? help",
    };
    let width = u16::try_from(hint.chars().count()).unwrap_or(u16::MAX);
    let [message, keys] =
        Layout::horizontal([Constraint::Fill(1), Constraint::Length(width)]).areas(area);
    let mut line = match &state.status {
        Status::None => Line::raw(""),
        Status::Info(text) => Line::raw(text.as_str()),
        Status::Error(text) => Line::styled(format!("error: {text}"), Style::new().fg(Color::Red)),
    };
    if let Some(mode) = state.editing_mode() {
        let mut spans = mode_badge(mode).spans;
        spans.push(Span::raw(" "));
        spans.append(&mut line.spans);
        line.spans = spans;
    }
    frame.render_widget(Paragraph::new(line), message);
    let hint = Line::styled(hint, Style::new().fg(Color::DarkGray));
    frame.render_widget(Paragraph::new(hint), keys);
}

/// What each key does, shown with `?`.
const HELP: [(&str, &str); 28] = [
    ("Tab / Shift-Tab", "Next pane / previous pane"),
    ("Ctrl-B", "Hide or show the connections"),
    ("z", "Zoom the pane, or show every pane again"),
    ("Ctrl-T  Ctrl-W", "New query tab, close the tab"),
    ("Alt-← →  Ctrl-PgUp PgDn", "Previous or next query tab"),
    ("", ""),
    ("↑ ↓  j k", "Move in the connections or the results"),
    ("→ ←  l h", "Open or close a node, or move between columns"),
    ("Enter", "Open or close a node, spell out a cell"),
    (
        "i",
        "Put the selected table, column or function in the query",
    ),
    ("r", "List the clusters, databases or schema again"),
    ("PgUp PgDn  Ctrl-U Ctrl-D", "Move a page or half a page"),
    ("g g  G  0  $", "First or last row, first or last column"),
    ("", ""),
    (
        "F5  Ctrl-R  Shift-Enter",
        "Run the query under the cursor, or the picked text",
    ),
    (
        "i a o, Esc",
        "Type the query vim style, back to normal mode",
    ),
    (
        "dd yy p u v V",
        "Edit vim style; Ctrl-R runs rather than redoes",
    ),
    (
        "Ctrl-Space  Ctrl-N",
        "Suggest tables, columns, operators, functions",
    ),
    ("Tab  Enter", "Take the picked suggestion"),
    ("Ctrl-S", "Save the query to a file"),
    ("", ""),
    ("[  ]", "Previous or next result table"),
    ("s", "Show the query stats or the results"),
    ("v", "Spell out the row as JSON"),
    (
        "y  Y",
        "Copy the cell, copy the table to paste in a spreadsheet",
    ),
    ("w", "Save the results as CSV, or JSON for a .json file"),
    ("?, q  Ctrl-Q", "Show this help, quit"),
    ("", "Press any key to close"),
];

fn draw_help(frame: &mut Frame) {
    let lines: Vec<Line> = HELP
        .iter()
        .map(|(keys, action)| {
            Line::from(vec![
                Span::styled(format!("{keys:<26}"), Style::new().fg(Color::Cyan)),
                Span::raw(*action),
            ])
        })
        .collect();
    let height = u16::try_from(lines.len()).unwrap_or(u16::MAX) + 2;
    let area = frame
        .area()
        .centered(Constraint::Length(86), Constraint::Length(height));
    frame.render_widget(Clear, area);
    frame.render_widget(
        Paragraph::new(lines).block(Block::bordered().title("Keys")),
        area,
    );
}

/// A dialog with why the query failed, wrapped to fit.
fn draw_error(frame: &mut Frame, error: &str) {
    let width = frame.area().width.saturating_sub(4).min(90);
    let inner = usize::from(width.saturating_sub(2)).max(1);
    let mut lines: Vec<Line> = error
        .lines()
        .map(|line| Line::raw(line.trim_end()))
        .collect();
    lines.push(Line::raw(""));
    lines.push(Line::styled(
        "Press Esc or Enter to close",
        Style::new().fg(Color::DarkGray),
    ));
    // Rows each line takes wrapped, with room for words that move to the next row
    let rows: usize = lines
        .iter()
        .map(|line| line.width().div_ceil(inner).max(1))
        .sum();
    let height = u16::try_from(rows + rows / 4 + 2).unwrap_or(u16::MAX);
    let area = frame
        .area()
        .centered(Constraint::Length(width), Constraint::Length(height));
    frame.render_widget(Clear, area);
    frame.render_widget(
        Paragraph::new(lines).wrap(Wrap { trim: false }).block(
            Block::bordered()
                .title("Query failed")
                .border_style(Style::new().fg(Color::Red)),
        ),
        area,
    );
}

/// A cell or row spelled out, scrolled.
fn draw_detail(frame: &mut Frame, title: &str, text: &str, scroll: u16) {
    let screen = frame.area();
    let area = screen.centered(
        Constraint::Length(screen.width.saturating_sub(8).min(120)),
        Constraint::Length(screen.height.saturating_sub(4)),
    );
    let lines: Vec<Line> = text
        .lines()
        .map(|line| Line::raw(line.to_string()))
        .collect();
    let total = lines.len();
    frame.render_widget(Clear, area);
    frame.render_widget(
        Paragraph::new(lines)
            .scroll((scroll, 0))
            .wrap(Wrap { trim: false })
            .block(
                Block::bordered()
                    .title(title.to_string())
                    .title_bottom(Line::styled(
                        " j k scroll · y copy · Esc close ",
                        Style::new().fg(Color::DarkGray),
                    ))
                    .border_style(Style::new().fg(Color::Cyan)),
            ),
        area,
    );
    draw_scrollbar(
        frame,
        area.inner(Margin::new(0, 1)),
        total,
        usize::from(scroll),
    );
}

/// A dialog asking where to save, with the cursor in the path.
fn draw_prompt(frame: &mut Frame, purpose: Purpose, input: &str) {
    let title = match purpose {
        Purpose::SaveQuery => "Save query",
        Purpose::SaveResults => "Save results (.csv or .json)",
    };
    let lines = vec![
        Line::raw(input.to_string()),
        Line::raw(""),
        Line::from(vec![
            Span::styled("Enter", Style::new().fg(Color::Cyan)),
            Span::raw(" save   "),
            Span::styled("Esc", Style::new().fg(Color::Cyan)),
            Span::raw(" cancel"),
        ]),
    ];
    let height = u16::try_from(lines.len()).unwrap_or(u16::MAX) + 2;
    let area = frame
        .area()
        .centered(Constraint::Length(60), Constraint::Length(height));
    frame.render_widget(Clear, area);
    frame.render_widget(
        Paragraph::new(lines).block(
            Block::bordered()
                .title(title)
                .border_style(Style::new().fg(Color::Cyan)),
        ),
        area,
    );
    let cursor = u16::try_from(input.chars().count()).unwrap_or(u16::MAX);
    let x = (area.x + 1 + cursor).min(area.right().saturating_sub(2));
    frame.set_cursor_position((x, area.y + 1));
}

/// A dialog asking whether to close a tab with unsaved changes.
fn draw_confirm_close(frame: &mut Frame, tab: &QueryTab) {
    let lines = vec![
        Line::raw(format!("Discard the changes to {}?", tab.title())),
        Line::raw(""),
        Line::from(vec![
            Span::styled("y / Enter", Style::new().fg(Color::Red)),
            Span::raw(" discard   "),
            Span::styled("Esc", Style::new().fg(Color::Cyan)),
            Span::raw(" or any other key keep editing"),
        ]),
    ];
    let height = u16::try_from(lines.len()).unwrap_or(u16::MAX) + 2;
    let area = frame
        .area()
        .centered(Constraint::Length(60), Constraint::Length(height));
    frame.render_widget(Clear, area);
    frame.render_widget(
        Paragraph::new(lines).wrap(Wrap { trim: false }).block(
            Block::bordered()
                .title("Close tab")
                .border_style(Style::new().fg(Color::Red)),
        ),
        area,
    );
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::kusto::{Column, DataTable, QueryResponse};
    use crate::state::{Event, Msg, update};
    use crate::testing::{cluster, schema};
    use crossterm::event::{KeyCode, KeyEvent, KeyModifiers};
    use ratatui::Terminal;
    use ratatui::backend::TestBackend;
    use serde_json::json;

    fn screen(state: &AppState) -> String {
        let mut terminal = Terminal::new(TestBackend::new(100, 30)).unwrap();
        terminal.draw(|frame| draw(frame, state)).unwrap();
        let buffer = terminal.backend().buffer().clone();
        (0..buffer.area.height)
            .map(|y| {
                (0..buffer.area.width)
                    .map(|x| buffer[(x, y)].symbol())
                    .collect::<String>()
            })
            .collect::<Vec<_>>()
            .join("\n")
    }

    fn press(state: &mut AppState, code: KeyCode) {
        update(state, Event::Key(KeyEvent::new(code, KeyModifiers::NONE)));
    }

    fn browsing() -> AppState {
        let (mut state, _) = AppState::new();
        update(
            &mut state,
            Event::Msg(Msg::Clusters(Ok(vec![cluster("help")]))),
        );
        state.focus = Focus::Tree;
        press(&mut state, KeyCode::Enter);
        update(
            &mut state,
            Event::Msg(Msg::Databases {
                cluster: "https://help.kusto.windows.net".into(),
                result: Ok(vec!["Samples".into()]),
            }),
        );
        press(&mut state, KeyCode::Char('j'));
        press(&mut state, KeyCode::Enter);
        update(
            &mut state,
            Event::Msg(Msg::Schema {
                cluster: "https://help.kusto.windows.net".into(),
                database: "Samples".into(),
                result: Ok(schema()),
            }),
        );
        state
    }

    #[test]
    fn draws_the_connections_query_and_results() {
        let state = browsing();
        let text = screen(&state);
        assert!(text.contains("Connections"));
        assert!(text.contains("▾ help"));
        assert!(text.contains("▾ Samples"));
        assert!(text.contains("▸ Tables 1"));
        assert!(text.contains("Query: help/Samples"));
        assert!(text.contains(" help.Samples "));
        assert!(text.contains("press F5"));
    }

    #[test]
    fn draws_the_results_grid() {
        let mut state = browsing();
        state.current_mut().response = Some(QueryResponse {
            tables: vec![DataTable {
                name: "PrimaryResult".into(),
                columns: vec![
                    Column {
                        name: "State".into(),
                        kind: "string".into(),
                    },
                    Column {
                        name: "Count".into(),
                        kind: "long".into(),
                    },
                ],
                rows: vec![vec![json!("TEXAS"), json!(4701)]],
            }],
            ..QueryResponse::default()
        });
        let text = screen(&state);
        assert!(text.contains("PrimaryResult (1)"));
        assert!(text.contains("State Count"));
        assert!(text.contains("TEXAS 4701"));
    }

    #[test]
    fn draws_the_mode_and_help() {
        let (mut state, _) = AppState::new();
        press(&mut state, KeyCode::Char('i'));
        assert!(screen(&state).contains(" INSERT "));
        press(&mut state, KeyCode::Esc);
        press(&mut state, KeyCode::Char('?'));
        assert!(screen(&state).contains("Run the query under the cursor"));
    }

    #[test]
    fn finds_the_pane_under_the_mouse() {
        let (state, _) = AppState::new();
        let size = Size::new(100, 30);
        assert_eq!(
            pane_at(size, Position::new(5, 3), &state),
            Some((Focus::Tree, Some(2)))
        );
        assert_eq!(
            pane_at(size, Position::new(50, 3), &state).map(|p| p.0),
            Some(Focus::Editor)
        );
        assert_eq!(
            pane_at(size, Position::new(50, 25), &state).map(|p| p.0),
            Some(Focus::Results)
        );
    }
}
