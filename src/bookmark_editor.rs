use std::{
    io::{self, IsTerminal},
    path::PathBuf,
};

use anyhow::{Context, Result, bail};
use crossterm::event::{self, Event, KeyCode, KeyEvent, KeyEventKind, KeyModifiers};
use ratatui::{
    Frame,
    layout::{Alignment, Constraint, Layout, Rect},
    style::{Color, Style},
    text::{Line, Span, Text},
    widgets::{
        Block, BorderType, Borders, Clear, List, ListItem, ListState, Padding, Paragraph, Wrap,
    },
};

use crate::{
    bookmarks::{self, BookmarkStore},
    path_utils,
};

const ACCENT: Color = Color::Cyan;

pub fn edit(store: &mut BookmarkStore) -> Result<()> {
    if !io::stdin().is_terminal() || !io::stdout().is_terminal() {
        bail!("bookmark editor requires an interactive terminal");
    }

    let mut terminal = ratatui::try_init().context("could not initialize bookmark editor")?;
    let result = EditorApp::new(store).run(&mut terminal);
    let restore = ratatui::try_restore();

    result.context("bookmark editor failed")?;
    restore.context("could not restore terminal after bookmark editor")?;
    store.save()
}

enum Mode {
    Browse,
    Input(InputState),
    ConfirmDelete,
}

struct InputState {
    kind: InputKind,
    label: &'static str,
    value: String,
}

enum InputKind {
    Add { path: PathBuf },
    Rename,
    Path,
}

struct EditorApp<'a> {
    store: &'a mut BookmarkStore,
    selected: usize,
    mode: Mode,
    status: String,
}

impl<'a> EditorApp<'a> {
    fn new(store: &'a mut BookmarkStore) -> Self {
        Self {
            store,
            selected: 0,
            mode: Mode::Browse,
            status: "Changes are saved when you close the editor".to_owned(),
        }
    }

    fn run(&mut self, terminal: &mut ratatui::DefaultTerminal) -> io::Result<()> {
        loop {
            terminal.draw(|frame| self.render(frame))?;
            match event::read()? {
                Event::Key(key) if key.kind == KeyEventKind::Press && self.handle_key(key) => {
                    return Ok(());
                }
                Event::Resize(_, _) => {}
                _ => {}
            }
        }
    }

    fn handle_key(&mut self, key: KeyEvent) -> bool {
        if key.modifiers.contains(KeyModifiers::CONTROL) && key.code == KeyCode::Char('c') {
            return true;
        }

        match &mut self.mode {
            Mode::Browse => self.handle_browse_key(key),
            Mode::Input(_) => {
                self.handle_input_key(key);
                false
            }
            Mode::ConfirmDelete => {
                self.handle_delete_key(key);
                false
            }
        }
    }

    fn handle_browse_key(&mut self, key: KeyEvent) -> bool {
        match key.code {
            KeyCode::Esc | KeyCode::Char('q') => return true,
            KeyCode::Up | KeyCode::Char('k') => {
                self.selected = self.selected.saturating_sub(1);
            }
            KeyCode::Down | KeyCode::Char('j') => {
                self.selected = self
                    .selected
                    .saturating_add(1)
                    .min(self.store.bookmarks().len().saturating_sub(1));
            }
            KeyCode::Home | KeyCode::Char('g') => self.selected = 0,
            KeyCode::End | KeyCode::Char('G') => {
                self.selected = self.store.bookmarks().len().saturating_sub(1);
            }
            KeyCode::Char('a') => self.begin_add(),
            KeyCode::Char('r') => self.begin_rename(),
            KeyCode::Char('p') => self.begin_path_edit(),
            KeyCode::Char('d') if self.current().is_some() => {
                self.mode = Mode::ConfirmDelete;
            }
            KeyCode::Char('c') => self.copy_current(),
            KeyCode::Char('o') => self.open_current(),
            _ => {}
        }
        false
    }

    fn handle_input_key(&mut self, key: KeyEvent) {
        match key.code {
            KeyCode::Esc => self.mode = Mode::Browse,
            KeyCode::Enter => self.commit_input(),
            KeyCode::Backspace => {
                if let Mode::Input(input) = &mut self.mode {
                    input.value.pop();
                }
            }
            KeyCode::Char(character) if !character.is_control() => {
                if let Mode::Input(input) = &mut self.mode {
                    input.value.push(character);
                }
            }
            _ => {}
        }
    }

    fn handle_delete_key(&mut self, key: KeyEvent) {
        match key.code {
            KeyCode::Char('y') | KeyCode::Char('Y') => {
                if let Ok(removed) = self.store.remove(self.selected) {
                    self.status = format!("Deleted {}", removed.name);
                    self.selected = self
                        .selected
                        .min(self.store.bookmarks().len().saturating_sub(1));
                }
                self.mode = Mode::Browse;
            }
            KeyCode::Char('n') | KeyCode::Char('N') | KeyCode::Esc => {
                self.mode = Mode::Browse;
            }
            _ => {}
        }
    }

    fn begin_add(&mut self) {
        match std::env::current_dir()
            .context("could not read current directory")
            .and_then(|path| path_utils::lexical_absolute(&path))
        {
            Ok(path) => {
                let value = bookmarks::default_name(&path);
                self.mode = Mode::Input(InputState {
                    kind: InputKind::Add { path },
                    label: "Name for current directory",
                    value,
                });
            }
            Err(error) => self.status = error.to_string(),
        }
    }

    fn begin_rename(&mut self) {
        if let Some(bookmark) = self.current() {
            self.mode = Mode::Input(InputState {
                kind: InputKind::Rename,
                label: "New bookmark name",
                value: bookmark.name.clone(),
            });
        }
    }

    fn begin_path_edit(&mut self) {
        if let Some(bookmark) = self.current() {
            self.mode = Mode::Input(InputState {
                kind: InputKind::Path,
                label: "New directory path",
                value: bookmark.path.to_string_lossy().into_owned(),
            });
        }
    }

    fn commit_input(&mut self) {
        let Mode::Input(input) = std::mem::replace(&mut self.mode, Mode::Browse) else {
            return;
        };
        let value = input.value.trim().to_owned();
        let renamed = matches!(&input.kind, InputKind::Rename);
        let result = match &input.kind {
            InputKind::Add { path } => self.store.add(value.clone(), path.clone()),
            InputKind::Rename => self.store.rename(self.selected, value.clone()),
            InputKind::Path => path_utils::existing_path(PathBuf::from(&value).as_path())
                .and_then(|path| self.store.update_path(self.selected, path)),
        };

        match result {
            Ok(()) => {
                self.status = "Updated bookmarks".to_owned();
                if renamed
                    && let Some(index) = self
                        .store
                        .bookmarks()
                        .iter()
                        .position(|bookmark| bookmark.name == value)
                {
                    self.selected = index;
                }
            }
            Err(error) => {
                self.status = error.to_string();
                self.mode = Mode::Input(input);
            }
        }
    }

    fn copy_current(&mut self) {
        let Some(bookmark) = self.current().cloned() else {
            return;
        };
        let result = arboard::Clipboard::new()
            .context("clipboard is unavailable")
            .and_then(|mut clipboard| {
                clipboard
                    .set_text(bookmark.path.to_string_lossy().into_owned())
                    .context("could not write to clipboard")
            });
        self.status = match result {
            Ok(()) => format!("Copied {}", bookmark.path.display()),
            Err(error) => error.to_string(),
        };
    }

    fn open_current(&mut self) {
        let Some(bookmark) = self.current().cloned() else {
            return;
        };
        self.status = match open::that_detached(&bookmark.path) {
            Ok(()) => format!("Opened {}", bookmark.path.display()),
            Err(error) => format!("Could not open {}: {error}", bookmark.path.display()),
        };
    }

    fn current(&self) -> Option<&crate::bookmarks::Bookmark> {
        self.store.bookmarks().get(self.selected)
    }

    fn render(&self, frame: &mut Frame<'_>) {
        let area = frame.area();
        frame.render_widget(
            Block::new().style(Style::default().bg(Color::Rgb(8, 12, 20))),
            area,
        );

        if area.width < 44 || area.height < 12 {
            frame.render_widget(
                Paragraph::new("DIRP MARK EDIT\n\nResize to at least 44×12.\nq / Esc to close")
                    .alignment(Alignment::Center)
                    .block(Block::bordered().border_type(BorderType::Rounded)),
                area,
            );
            return;
        }

        let vertical = Layout::vertical([
            Constraint::Length(3),
            Constraint::Min(5),
            Constraint::Length(2),
        ])
        .split(area);
        self.render_header(frame, vertical[0]);

        if area.width >= 78 {
            let horizontal =
                Layout::horizontal([Constraint::Percentage(38), Constraint::Percentage(62)])
                    .spacing(1)
                    .split(vertical[1]);
            self.render_list(frame, horizontal[0]);
            self.render_details(frame, horizontal[1]);
        } else {
            self.render_list(frame, vertical[1]);
        }
        self.render_footer(frame, vertical[2]);

        match &self.mode {
            Mode::Input(input) => self.render_input(frame, area, input),
            Mode::ConfirmDelete => self.render_delete_confirmation(frame, area),
            Mode::Browse => {}
        }
    }

    fn render_header(&self, frame: &mut Frame<'_>, area: Rect) {
        let title = Line::from(vec![
            Span::styled(
                " DIRP MARK EDIT ",
                Style::default().fg(Color::Black).bg(ACCENT).bold(),
            ),
            Span::styled(
                format!("  {} bookmark(s)", self.store.bookmarks().len()),
                Style::default().fg(Color::Gray),
            ),
        ]);
        let status = Line::from(self.status.as_str()).style(Style::default().fg(Color::DarkGray));
        frame.render_widget(Paragraph::new(vec![title, status]), area);
    }

    fn render_list(&self, frame: &mut Frame<'_>, area: Rect) {
        let items: Vec<ListItem<'_>> = if self.store.bookmarks().is_empty() {
            vec![ListItem::new(
                "No bookmarks — press a to add the current directory",
            )]
        } else {
            self.store
                .bookmarks()
                .iter()
                .map(|bookmark| {
                    let available = bookmark.path.is_dir();
                    ListItem::new(Line::from(vec![
                        Span::styled(
                            if available { "● " } else { "! " },
                            Style::default().fg(if available { Color::Green } else { Color::Red }),
                        ),
                        Span::raw(&bookmark.name),
                    ]))
                })
                .collect()
        };
        let list = List::new(items)
            .block(
                Block::new()
                    .title(" Bookmarks ")
                    .borders(Borders::ALL)
                    .border_type(BorderType::Rounded)
                    .border_style(Style::default().fg(Color::DarkGray))
                    .padding(Padding::vertical(1)),
            )
            .highlight_symbol("▸ ")
            .highlight_style(Style::default().fg(Color::Black).bg(ACCENT).bold());
        let selected = (!self.store.bookmarks().is_empty()).then_some(self.selected);
        let mut state = ListState::default().with_selected(selected);
        frame.render_stateful_widget(list, area, &mut state);
    }

    fn render_details(&self, frame: &mut Frame<'_>, area: Rect) {
        let text = match self.current() {
            Some(bookmark) => Text::from(vec![
                Line::from(vec![
                    Span::styled("Name    ", Style::default().fg(Color::DarkGray)),
                    Span::styled(&bookmark.name, Style::default().fg(Color::White).bold()),
                ]),
                Line::from(""),
                Line::from(vec![
                    Span::styled("Path    ", Style::default().fg(Color::DarkGray)),
                    Span::raw(bookmark.path.to_string_lossy()),
                ]),
                Line::from(""),
                Line::from(vec![
                    Span::styled("Status  ", Style::default().fg(Color::DarkGray)),
                    Span::styled(
                        if bookmark.path.is_dir() {
                            "available"
                        } else {
                            "missing"
                        },
                        Style::default().fg(if bookmark.path.is_dir() {
                            Color::Green
                        } else {
                            Color::Red
                        }),
                    ),
                ]),
                Line::from(""),
                Line::from(vec![
                    Span::styled("Store   ", Style::default().fg(Color::DarkGray)),
                    Span::raw(self.store.file_path().to_string_lossy()),
                ]),
            ]),
            None => Text::from("Add the current directory with a."),
        };
        frame.render_widget(
            Paragraph::new(text).wrap(Wrap { trim: false }).block(
                Block::new()
                    .title(" Details ")
                    .borders(Borders::ALL)
                    .border_type(BorderType::Rounded)
                    .border_style(Style::default().fg(Color::DarkGray))
                    .padding(Padding::new(1, 1, 1, 0)),
            ),
            area,
        );
    }

    fn render_footer(&self, frame: &mut Frame<'_>, area: Rect) {
        let line = match self.mode {
            Mode::Browse => Line::from(" ↑↓/jk move   a add cwd   r rename   p path   d delete   c copy   o open   q close "),
            Mode::Input(_) => Line::from(" Enter apply   Esc cancel   Backspace delete "),
            Mode::ConfirmDelete => Line::from(" y delete   n/Esc cancel "),
        }
        .centered()
        .style(Style::default().fg(Color::Gray));
        frame.render_widget(Paragraph::new(line), area);
    }

    fn render_input(&self, frame: &mut Frame<'_>, area: Rect, input: &InputState) {
        let popup = centered_rect(area, 72.min(area.width.saturating_sub(4)), 7);
        frame.render_widget(Clear, popup);
        frame.render_widget(
            Paragraph::new(vec![
                Line::from(input.label).style(Style::default().fg(ACCENT).bold()),
                Line::from(""),
                Line::from(vec![
                    Span::raw(&input.value),
                    Span::styled("█", Style::default().fg(ACCENT)),
                ]),
            ])
            .wrap(Wrap { trim: false })
            .block(
                Block::new()
                    .title(" Edit ")
                    .borders(Borders::ALL)
                    .border_type(BorderType::Rounded)
                    .border_style(Style::default().fg(ACCENT))
                    .padding(Padding::horizontal(1)),
            ),
            popup,
        );
    }

    fn render_delete_confirmation(&self, frame: &mut Frame<'_>, area: Rect) {
        let popup = centered_rect(area, 54.min(area.width.saturating_sub(4)), 7);
        frame.render_widget(Clear, popup);
        let name = self
            .current()
            .map(|bookmark| bookmark.name.as_str())
            .unwrap_or("bookmark");
        frame.render_widget(
            Paragraph::new(format!(
                "Delete bookmark \"{name}\"?\n\nPress y to delete, n to cancel."
            ))
            .alignment(Alignment::Center)
            .block(
                Block::new()
                    .title(" Confirm delete ")
                    .borders(Borders::ALL)
                    .border_type(BorderType::Rounded)
                    .border_style(Style::default().fg(Color::Red)),
            ),
            popup,
        );
    }
}

fn centered_rect(area: Rect, width: u16, height: u16) -> Rect {
    let vertical = Layout::vertical([
        Constraint::Fill(1),
        Constraint::Length(height.min(area.height)),
        Constraint::Fill(1),
    ])
    .split(area);
    Layout::horizontal([
        Constraint::Fill(1),
        Constraint::Length(width.min(area.width)),
        Constraint::Fill(1),
    ])
    .split(vertical[1])[1]
}

#[cfg(test)]
mod tests {
    use super::*;
    use ratatui::{Terminal, backend::TestBackend};

    #[test]
    fn editor_renders_bookmark_details() {
        let directory = tempfile::tempdir().unwrap();
        let mut store = BookmarkStore::load_from_for_test(directory.path().join("marks.json"));
        store
            .add("workspace".to_owned(), directory.path().to_owned())
            .unwrap();
        let backend = TestBackend::new(100, 30);
        let mut terminal = Terminal::new(backend).unwrap();
        let app = EditorApp::new(&mut store);

        terminal.draw(|frame| app.render(frame)).unwrap();

        let rendered: String = terminal
            .backend()
            .buffer()
            .content
            .iter()
            .map(|cell| cell.symbol())
            .collect();
        assert!(rendered.contains("DIRP MARK EDIT"));
        assert!(rendered.contains("workspace"));
        assert!(rendered.contains("available"));
    }
}
