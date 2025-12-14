//! The main program runner.

use crate::command::{Command, CommandKind};
use crate::event::{Event, MouseButton, MouseEvent, MouseEventKind};
use crate::key::{Key, KeyModifiers};
use crate::model::Model;
use crate::renderer::Renderer;

use crossterm::{
    cursor,
    event::{self, DisableMouseCapture, EnableMouseCapture, Event as CrosstermEvent, KeyEvent},
    execute,
    terminal::{self, EnterAlternateScreen, LeaveAlternateScreen},
};
use std::io::{self, stdout};
use std::time::Duration;

/// Options for configuring the program.
#[derive(Debug, Clone)]
pub struct ProgramOptions {
    /// Use alternate screen buffer.
    pub alternate_screen: bool,
    /// Enable mouse support.
    pub mouse: bool,
    /// Enable bracketed paste mode.
    pub bracketed_paste: bool,
    /// Poll timeout in milliseconds.
    pub poll_timeout_ms: u64,
    /// Hide the cursor.
    pub hide_cursor: bool,
}

impl Default for ProgramOptions {
    fn default() -> Self {
        Self {
            alternate_screen: true,
            mouse: false,
            bracketed_paste: false,
            poll_timeout_ms: 100,
            hide_cursor: true,
        }
    }
}

impl ProgramOptions {
    /// Create options with alternate screen enabled.
    #[must_use]
    pub fn with_alternate_screen(mut self) -> Self {
        self.alternate_screen = true;
        self
    }

    /// Create options with mouse support enabled.
    #[must_use]
    pub fn with_mouse(mut self) -> Self {
        self.mouse = true;
        self
    }

    /// Create options without alternate screen (inline mode).
    #[must_use]
    pub fn inline(mut self) -> Self {
        self.alternate_screen = false;
        self
    }
}

/// The main program that runs the TUI application.
pub struct Program<M: Model> {
    model: M,
    options: ProgramOptions,
}

impl<M: Model> Program<M> {
    /// Create a new program with default options.
    pub fn new(model: M) -> Self {
        Self {
            model,
            options: ProgramOptions::default(),
        }
    }

    /// Create a new program with custom options.
    pub fn with_options(model: M, options: ProgramOptions) -> Self {
        Self { model, options }
    }

    /// Run the program.
    pub fn run(mut self) -> io::Result<()> {
        // Setup terminal
        terminal::enable_raw_mode()?;
        let mut stdout = stdout();

        if self.options.alternate_screen {
            execute!(stdout, EnterAlternateScreen)?;
        }

        if self.options.mouse {
            execute!(stdout, EnableMouseCapture)?;
        }

        if self.options.hide_cursor {
            execute!(stdout, cursor::Hide)?;
        }

        // Initialize model
        let init_cmd = self.model.init();
        self.handle_command(init_cmd);

        // Create renderer
        let mut renderer = Renderer::new();

        // Main loop
        let result = self.main_loop(&mut renderer);

        // Cleanup
        self.model.on_quit();

        if self.options.hide_cursor {
            execute!(stdout, cursor::Show)?;
        }

        if self.options.mouse {
            execute!(stdout, DisableMouseCapture)?;
        }

        if self.options.alternate_screen {
            execute!(stdout, LeaveAlternateScreen)?;
        }

        terminal::disable_raw_mode()?;

        result
    }

    fn main_loop(&mut self, renderer: &mut Renderer) -> io::Result<()> {
        loop {
            // Render
            let view = self.model.view();
            renderer.render(&view)?;

            // Poll for events
            if event::poll(Duration::from_millis(self.options.poll_timeout_ms))? {
                let crossterm_event = event::read()?;

                if let Some(event) = self.convert_event(crossterm_event) {
                    // Handle resize
                    if let Event::Resize(w, h) = event {
                        self.model.on_resize(w, h);
                        continue;
                    }

                    // Convert event to message
                    if let Some(msg) = self.model.handle_event(event) {
                        let cmd = self.model.update(msg);
                        if self.handle_command(cmd) {
                            break;
                        }
                    }
                }
            }
        }

        Ok(())
    }

    fn convert_event(&self, event: CrosstermEvent) -> Option<Event> {
        match event {
            CrosstermEvent::Key(KeyEvent {
                code, modifiers, ..
            }) => {
                let key = Key::from(code);
                let mods = KeyModifiers::from(modifiers);
                if mods.none() {
                    Some(Event::Key(key))
                } else {
                    Some(Event::KeyWithModifiers(key, mods))
                }
            }
            CrosstermEvent::Mouse(mouse) => {
                let kind = match mouse.kind {
                    event::MouseEventKind::Down(btn) => {
                        MouseEventKind::Down(convert_mouse_button(btn))
                    }
                    event::MouseEventKind::Up(btn) => MouseEventKind::Up(convert_mouse_button(btn)),
                    event::MouseEventKind::Drag(btn) => {
                        MouseEventKind::Drag(convert_mouse_button(btn))
                    }
                    event::MouseEventKind::Moved => MouseEventKind::Moved,
                    event::MouseEventKind::ScrollUp => MouseEventKind::ScrollUp,
                    event::MouseEventKind::ScrollDown => MouseEventKind::ScrollDown,
                    event::MouseEventKind::ScrollLeft => MouseEventKind::ScrollLeft,
                    event::MouseEventKind::ScrollRight => MouseEventKind::ScrollRight,
                };

                Some(Event::Mouse(MouseEvent {
                    kind,
                    column: mouse.column,
                    row: mouse.row,
                    modifiers: KeyModifiers::from(mouse.modifiers),
                }))
            }
            CrosstermEvent::Resize(w, h) => Some(Event::Resize(w, h)),
            CrosstermEvent::FocusGained => Some(Event::FocusGained),
            CrosstermEvent::FocusLost => Some(Event::FocusLost),
            CrosstermEvent::Paste(s) => Some(Event::Paste(s)),
        }
    }

    /// Handle a command, returns true if should quit.
    fn handle_command(&mut self, cmd: Command<M::Message>) -> bool {
        match cmd.kind {
            CommandKind::None => false,
            CommandKind::Quit => true,
            CommandKind::Message(msg) => {
                let new_cmd = self.model.update(msg);
                self.handle_command(new_cmd)
            }
            CommandKind::Batch(commands) => {
                for cmd in commands {
                    if self.handle_command(cmd) {
                        return true;
                    }
                }
                false
            }
            CommandKind::Task(_) => {
                // TODO: Spawn async task
                false
            }
        }
    }
}

fn convert_mouse_button(btn: event::MouseButton) -> MouseButton {
    match btn {
        event::MouseButton::Left => MouseButton::Left,
        event::MouseButton::Right => MouseButton::Right,
        event::MouseButton::Middle => MouseButton::Middle,
    }
}
