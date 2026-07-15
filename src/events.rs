//! Logic for handling [`event::Event`]s.

use crate::Message;
use ratatui::crossterm::event::{self, Event, KeyCode, KeyEventKind, KeyModifiers};
use std::sync::mpsc;

pub fn handle_events(tx: mpsc::Sender<Message>) {
    loop {
        let message = match event::read().unwrap() {
            Event::Key(key) if key.kind == KeyEventKind::Press => handle_key(key),
            _ => None,
        };

        if let Some(msg) = message {
            tx.send(msg).unwrap();
        }
    }
}

fn handle_key(key: event::KeyEvent) -> Option<Message> {
    if key.modifiers.contains(KeyModifiers::CONTROL) {
        return match key.code {
            KeyCode::Char('c') => Some(Message::Quit),
            _ => None,
        };
    }

    match key.code {
        KeyCode::Left => Some(Message::MoveLeft),
        KeyCode::Right => Some(Message::MoveRight),
        KeyCode::Up => Some(Message::MoveUp),
        KeyCode::Down => Some(Message::MoveDown),
        KeyCode::PageUp => Some(Message::PageUp),
        KeyCode::PageDown => Some(Message::PageDown),
        KeyCode::Home => Some(Message::Home),
        KeyCode::End => Some(Message::End),
        KeyCode::Delete | KeyCode::Char('x') => Some(Message::Delete),
        KeyCode::Char('q') => Some(Message::Quit),
        KeyCode::Char('s') => Some(Message::ToggleSearch),
        KeyCode::Tab => Some(Message::ToggleTab),
        KeyCode::Enter => Some(Message::SearchConfirm),
        KeyCode::Esc => Some(Message::SearchEscape),
        KeyCode::Backspace => Some(Message::SearchBackspace),
        KeyCode::Char(c) => Some(Message::SearchChar(c)),
        _ => None,
    }
}
