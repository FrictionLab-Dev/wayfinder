mod app;
mod fs;
mod global_search;
mod input;
mod ui;

use std::fs as std_fs;
use std::{
    env,
    error::Error,
    io::{self, Stdout},
    path::PathBuf,
    process::Command,
    time::Duration,
};

use app::{App, ExitAction};
use crossterm::{
    event::{self, Event},
    execute,
    terminal::{EnterAlternateScreen, LeaveAlternateScreen, disable_raw_mode, enable_raw_mode},
};
use ratatui::{Terminal, backend::CrosstermBackend};

type CrosstermTerminal = Terminal<CrosstermBackend<Stdout>>;

fn main() -> Result<(), Box<dyn Error>> {
    let start_path = env::args_os().nth(1).map(PathBuf::from);

    let mut app = match start_path {
        Some(path) => App::new(path)?,
        None => App::new(default_start_path()).or_else(|_| App::new(PathBuf::from(".")))?,
    };
    {
        let mut terminal = TerminalSession::enter()?;
        run_app(terminal.terminal_mut(), &mut app)?;
    }

    if let Some(exit_action) = app.exit_action {
        handle_exit_action(exit_action)?;
    }

    Ok(())
}

fn init_terminal() -> Result<CrosstermTerminal, Box<dyn Error>> {
    enable_raw_mode()?;
    let mut stdout = io::stdout();
    execute!(stdout, EnterAlternateScreen)?;
    let backend = CrosstermBackend::new(stdout);
    Ok(Terminal::new(backend)?)
}

fn restore_terminal(terminal: &mut CrosstermTerminal) -> Result<(), Box<dyn Error>> {
    disable_raw_mode()?;
    execute!(terminal.backend_mut(), LeaveAlternateScreen)?;
    terminal.show_cursor()?;
    Ok(())
}

struct TerminalSession {
    terminal: CrosstermTerminal,
}

impl TerminalSession {
    fn enter() -> Result<Self, Box<dyn Error>> {
        Ok(Self {
            terminal: init_terminal()?,
        })
    }

    fn terminal_mut(&mut self) -> &mut CrosstermTerminal {
        &mut self.terminal
    }
}

impl Drop for TerminalSession {
    fn drop(&mut self) {
        let _ = restore_terminal(&mut self.terminal);
    }
}

fn run_app(terminal: &mut CrosstermTerminal, app: &mut App) -> Result<(), Box<dyn Error>> {
    loop {
        terminal.draw(|frame| ui::render(frame, app))?;

        if app.exit_action.is_some() {
            break;
        }

        let poll_timeout = if app.is_global_scan_in_progress() {
            Duration::from_millis(16)
        } else {
            Duration::from_millis(250)
        };

        if event::poll(poll_timeout)?
            && let Event::Key(key) = event::read()?
            && input::handle_key(app, key)
        {
            break;
        }

        if app.is_global_scan_in_progress() {
            app.advance_global_search_scan(256);
        }
    }

    Ok(())
}

fn handle_exit_action(exit_action: ExitAction) -> Result<(), Box<dyn Error>> {
    match exit_action {
        ExitAction::Emit(result) => emit_result(result),
        ExitAction::OpenFile(path) => {
            let status = Command::new("open").arg(&path).status()?;
            if status.success() {
                Ok(())
            } else {
                Err(io::Error::other(format!("failed to open {}", path.display())).into())
            }
        }
        ExitAction::RevealInFinder(path) => {
            let status = Command::new("open").arg("-R").arg(&path).status()?;
            if status.success() {
                Ok(())
            } else {
                Err(
                    io::Error::other(format!("failed to reveal {} in Finder", path.display()))
                        .into(),
                )
            }
        }
    }
}

fn emit_result(result: String) -> Result<(), Box<dyn Error>> {
    if let Some(result_file) = env::var_os("WAY_RESULT_FILE") {
        std_fs::write(&result_file, result)?;
    } else {
        println!("{}", result);
    }

    Ok(())
}

fn default_start_path() -> PathBuf {
    env::var_os("HOME")
        .map(PathBuf::from)
        .map(|home| home.join("Desktop"))
        .unwrap_or_else(|| PathBuf::from("."))
}
