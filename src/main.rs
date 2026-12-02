mod arm;
mod cache;
mod clipboard;
mod complete;
mod credential;
mod demo;
mod editor;
mod effects;
mod export;
mod grid;
mod kql;
mod kusto;
mod management;
mod schema;
mod session;
mod state;
#[cfg(test)]
mod testing;
mod tree;
mod ui;
mod vim;

use std::io::stdout;
use std::process::ExitCode;
use std::rc::Rc;
use std::sync::Arc;

use azure_core::credentials::TokenCredential;
use azure_identity::DeveloperToolsCredential;
use clap::Parser;
use crossterm::cursor::SetCursorStyle;
use crossterm::event::{
    DisableMouseCapture, EnableMouseCapture, Event as TermEvent, EventStream, KeyEventKind,
    KeyboardEnhancementFlags, MouseButton, MouseEvent, MouseEventKind, PopKeyboardEnhancementFlags,
    PushKeyboardEnhancementFlags,
};
use crossterm::execute;
use crossterm::terminal::supports_keyboard_enhancement;
use futures::StreamExt;
use ratatui::DefaultTerminal;
use ratatui::layout::{Position, Size};
use tokio::sync::mpsc;

use crate::arm::Arm;
use crate::cache::{ClusterCache, SessionCache};
use crate::credential::{CachedCredential, MANAGEMENT_SCOPE, prefetch_tokens};
use crate::effects::Runner;
use crate::kusto::{DataPlane, Kusto};
use crate::management::Management;
use crate::state::{AppState, Effect, Event, Mouse, MouseAction, Msg, update};
use crate::vim::VimMode;

#[derive(Parser, Debug)]
#[command(
    name = "kusto",
    version,
    about = "Terminal user interface for Azure Data Explorer (Kusto)"
)]
struct Args {
    /// Only list clusters in this subscription id instead of every subscription you can access
    #[arg(long)]
    subscription: Option<String>,

    /// Browse built-in sample clusters and queries instead of signing in
    #[arg(long, conflicts_with = "subscription")]
    demo: bool,
}

type AppRunner<M, D> = Runner<M, D>;

fn main() -> ExitCode {
    let args = Args::parse();
    let result = tokio::runtime::Runtime::new()
        .map_err(anyhow::Error::from)
        .and_then(|runtime| {
            // The runner is shared with Rc, so background work stays on this thread
            let local = tokio::task::LocalSet::new();
            local.block_on(&runtime, run(args))
        });
    match result {
        Ok(()) => ExitCode::SUCCESS,
        Err(error) => {
            eprintln!("error: {error:#}");
            ExitCode::FAILURE
        }
    }
}

async fn run(args: Args) -> anyhow::Result<()> {
    if args.demo {
        return run_demo().await;
    }
    let credential: Arc<dyn TokenCredential> =
        Arc::new(CachedCredential::new(DeveloperToolsCredential::new(None)?));
    prefetch_tokens(&credential, vec![MANAGEMENT_SCOPE.to_string()]);
    let cache = ClusterCache::for_user(args.subscription.as_deref());
    let session = SessionCache::for_user(args.subscription.as_deref());
    let cached = cache.as_ref().and_then(ClusterCache::load);
    // The tabs and open databases of the last run show at once, or else just the clusters
    let start = match session.as_ref().and_then(SessionCache::load) {
        Some(snapshot) => AppState::restore(snapshot, cached),
        None => AppState::with_clusters(cached),
    };
    let mut runner = Runner::new(
        Arm::new(credential.clone()),
        Kusto::new(credential),
        args.subscription,
    );
    if let Some(cache) = cache {
        runner = runner.with_cluster_cache(cache);
    }
    show(runner, start, session).await
}

/// Browses the built-in sample cluster without Azure or a saved session.
async fn run_demo() -> anyhow::Result<()> {
    let runner = Runner::new(demo::DemoManagement, demo::DemoData, None);
    show(runner, demo::start(), None).await
}

/// Runs the terminal UI until the user quits, then restores the terminal
/// and saves the session for the next run.
async fn show<M: Management + 'static, D: DataPlane + 'static>(
    runner: AppRunner<M, D>,
    start: (AppState, Vec<Effect>),
    session: Option<SessionCache>,
) -> anyhow::Result<()> {
    let mut terminal = ratatui::init();
    // Terminals that support it tell Shift-Enter apart from Enter, to run the query
    let enhanced = supports_keyboard_enhancement().unwrap_or(false)
        && execute!(
            stdout(),
            PushKeyboardEnhancementFlags(KeyboardEnhancementFlags::DISAMBIGUATE_ESCAPE_CODES)
        )
        .is_ok();
    let result = match execute!(stdout(), EnableMouseCapture) {
        Ok(()) => event_loop(&mut terminal, Rc::new(runner), start).await,
        Err(error) => Err(error.into()),
    };
    // Restore the terminal even when the mouse could not be released
    let released = execute!(stdout(), DisableMouseCapture);
    let _ = execute!(stdout(), SetCursorStyle::DefaultUserShape);
    if enhanced {
        let _ = execute!(stdout(), PopKeyboardEnhancementFlags);
    }
    ratatui::restore();
    if let (Ok(state), Some(session)) = (&result, &session) {
        // A session that cannot be saved only costs the next run its head start
        let _ = session.save(&state.snapshot());
    }
    result.map(drop).and(released.map_err(Into::into))
}

/// Draws the state, then waits for a key, the mouse or finished work, until the user quits.
/// Returns the state as the user left it.
async fn event_loop<M: Management + 'static, D: DataPlane + 'static>(
    terminal: &mut DefaultTerminal,
    runner: Rc<AppRunner<M, D>>,
    (mut state, effects): (AppState, Vec<Effect>),
) -> anyhow::Result<AppState> {
    let (sender, mut finished) = mpsc::unbounded_channel();
    let mut keys = EventStream::new();
    let mut cursor_style = None;
    start(&runner, &sender, effects);
    while !state.quit {
        state.view = ui::measure(terminal.size()?, &state);
        terminal.draw(|frame| ui::draw(frame, &state))?;
        let style = match state.editing_mode() {
            Some(VimMode::Insert) => SetCursorStyle::SteadyBar,
            Some(_) => SetCursorStyle::SteadyBlock,
            None => SetCursorStyle::DefaultUserShape,
        };
        if cursor_style != Some(style) {
            // A terminal that cannot change the cursor keeps its own
            let _ = execute!(stdout(), style);
            cursor_style = Some(style);
        }
        let event = tokio::select! {
            Some(input) = keys.next() => match input? {
                // Windows also reports key releases
                TermEvent::Key(key) if key.kind != KeyEventKind::Release => Event::Key(key),
                TermEvent::Mouse(mouse) => match pane_mouse(terminal.size()?, mouse, &state) {
                    Some(mouse) => Event::Mouse(mouse),
                    None => continue,
                },
                _ => continue,
            },
            Some(msg) = finished.recv() => Event::Msg(msg),
        };
        let effects = update(&mut state, event);
        start(&runner, &sender, effects);
    }
    Ok(state)
}

/// A left click or turn of the wheel, in terms of the pane it is over.
fn pane_mouse(size: Size, mouse: MouseEvent, state: &AppState) -> Option<Mouse> {
    let action = match mouse.kind {
        MouseEventKind::Down(MouseButton::Left) => MouseAction::Click,
        MouseEventKind::ScrollUp => MouseAction::ScrollUp,
        MouseEventKind::ScrollDown => MouseAction::ScrollDown,
        _ => return None,
    };
    let (pane, row) = ui::pane_at(size, Position::new(mouse.column, mouse.row), state)?;
    Some(Mouse { action, pane, row })
}

/// Starts background work, which reports back through the sender when done.
fn start<M: Management + 'static, D: DataPlane + 'static>(
    runner: &Rc<AppRunner<M, D>>,
    sender: &mpsc::UnboundedSender<Msg>,
    effects: Vec<Effect>,
) {
    for effect in effects {
        let runner = runner.clone();
        let sender = sender.clone();
        tokio::task::spawn_local(async move {
            // The receiver only goes away when the app quits
            let _ = sender.send(runner.run(effect).await);
        });
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn demo_can_be_chosen() {
        let args = Args::try_parse_from(["kusto", "--demo"]).unwrap();
        assert!(args.demo);
        assert!(args.subscription.is_none());
    }

    #[test]
    fn demo_and_subscription_conflict() {
        assert!(Args::try_parse_from(["kusto", "--demo", "--subscription", "sub-1"]).is_err());
    }
}
