use bevy_ecs::entity::Entity;
use bevy_remote::builtin_methods::{
    BrpDespawnEntityParams, BrpRemoveComponentsParams, BrpRemoveResourcesParams,
};
use brp::{flatten_hierarchy, handle_components_querying, search_entities, EntityMeta};
use disqualified::ShortName;
use inspector::{Inspector, InspectorState, ValueType};
use keybinds::{KeybindDisplay, KeybindSet};
use paginated_list::{PaginatedList, PaginatedListState};
use ratatui::{
    layout::{Constraint, Direction, Layout},
    style::{palette::material::WHITE, Color, Style, Stylize},
    text::{Line, Span, Text},
    widgets::{Block, BorderType, Borders, Padding, Paragraph},
    Frame,
};
use serde_json::Value;
use std::{
    collections::HashMap,
    net::SocketAddr,
    sync::{
        atomic::{AtomicBool, Ordering},
        mpsc, Arc, Mutex,
    },
    thread,
    time::Duration,
};

mod brp;
mod events;
mod inspector;
mod keybinds;
mod paginated_list;

const PRIMARY_COLOR: Color = Color::Rgb(37, 160, 101);

struct Model {
    state: State,
    socket: SocketAddr,
    message_tx: mpsc::Sender<Message>,
    keybinds: KeybindSet,
    search_filter: Arc<Mutex<Option<String>>>,
}

impl Model {
    fn new(
        message_tx: mpsc::Sender<Message>,
        keybinds: KeybindSet,
        search_filter: Arc<Mutex<Option<String>>>,
    ) -> Self {
        Self {
            state: Default::default(),
            socket: brp::DEFAULT_SOCKET,
            message_tx,
            keybinds,
            search_filter,
        }
    }
}

#[derive(Debug)]
enum State {
    Connected {
        focus: Focus,
        tab: Tab,
        entities: Vec<EntityMeta>,
        entities_list: PaginatedListState,
        components: Vec<(String, Value)>,
        components_list: PaginatedListState,
        components_thread_quitter: Option<ThreadQuitToken>,
        inspector: InspectorState,
        search: SearchState,
        expanded: HashMap<Entity, bool>,
        resources: Vec<String>,
        resources_list: PaginatedListState,
        selected_resource: Option<String>,
        resource_value: Option<Value>,
        resource_thread_quitter: Option<ThreadQuitToken>,
    },
    Disconnected {
        error: Option<String>,
    },
    Done,
}

impl Default for State {
    fn default() -> Self {
        Self::Disconnected {
            error: Some(format!("Connecting to {}...", brp::DEFAULT_SOCKET)),
        }
    }
}

#[derive(Debug)]
enum Message {
    MoveLeft,
    MoveRight,
    MoveUp,
    MoveDown,
    PageUp,
    PageDown,
    Home,
    End,
    Delete,
    SpawnComponnentsThread,
    UpdateEntities(Vec<EntityMeta>),
    UpdateComponents(Vec<(String, Value)>),
    UpdateResources(Vec<String>),
    UpdateResourceValue(Option<Value>),
    SpawnResourceThread,
    CommunicationFailed,
    #[allow(dead_code)]
    CommunicationError(String),
    ToggleSearch,
    SearchChar(char),
    SearchBackspace,
    SearchConfirm,
    SearchEscape,
    ToggleTab,
    Quit,
}

#[derive(Debug, Default, Clone, Copy, PartialEq, Eq)]
enum Focus {
    #[default]
    Entities,
    Components,
    Inspector,
    Resources,
    Search,
}

#[derive(Debug, Default, Clone, Copy, PartialEq, Eq)]
enum Tab {
    #[default]
    Entities,
    Resources,
}

#[derive(Debug, Default)]
struct SearchState {
    query: String,
    active: bool,
}

impl SearchState {
    fn matches_entity(&self, entity: &EntityMeta) -> bool {
        if !self.active || self.query.is_empty() {
            return true;
        }
        let q = self.query.to_lowercase();
        entity.name().to_lowercase().contains(&q)
            || entity.id.to_string().contains(&q)
            || entity
                .component_names
                .iter()
                .any(|c| c.to_lowercase().contains(&q))
    }

    fn matches_component(&self, name: &str, value: &Value) -> bool {
        if !self.active || self.query.is_empty() {
            return true;
        }
        let q = self.query.to_lowercase();
        ShortName(name).to_string().to_lowercase().contains(&q)
            || value_to_string(value).to_lowercase().contains(&q)
    }

    fn matches_resource(&self, path: &str) -> bool {
        if !self.active || self.query.is_empty() {
            return true;
        }
        let q = self.query.to_lowercase();
        ShortName(path).to_string().to_lowercase().contains(&q)
    }
}

fn value_to_string(value: &Value) -> String {
    match value {
        Value::Null => String::from("null"),
        Value::Bool(b) => b.to_string(),
        Value::Number(n) => n.to_string(),
        Value::String(s) => s.clone(),
        Value::Array(arr) => arr.iter().map(value_to_string).collect::<Vec<_>>().join(", "),
        Value::Object(map) => map
            .iter()
            .map(|(k, v)| format!("{k}: {}", value_to_string(v)))
            .collect::<Vec<_>>()
            .join(" "),
    }
}

fn main() -> std::io::Result<()> {
    let mut terminal = ratatui::init();

    let mut keybinds = KeybindSet::new();
    keybinds
        .when_searching("Enter", "confirm")
        .when_searching("Esc", "cancel")
        .always("Enter", "expand/collapse")
        .always("/", "search")
        .always("Tab", "switch tab")
        .when_focus("x", "despawn", [Focus::Entities])
        .when_focus("x", "remove", [Focus::Components])
        .when_focus("x", "remove", [Focus::Resources])
        .when_focus("[]", "move page", [Focus::Entities, Focus::Components, Focus::Resources])
        .when_inspector_value("t", "toggle", [ValueType::Bool])
        .when_inspector_value("e", "edit", [ValueType::Number, ValueType::String])
        .when_connected("←↓↑→", "move")
        .always("q", "quit");

    let (tx, rx) = mpsc::channel();
    let search_filter = Arc::new(Mutex::new(None::<String>));
    let mut model = Model::new(tx.clone(), keybinds, search_filter.clone());

    let events_tx = tx.clone();
    thread::spawn(move || events::handle_events(events_tx));

    let querying_tx = tx.clone();
    thread::spawn(move || {
        brp::handle_entity_querying(querying_tx, &model.socket, search_filter.clone())
    });

    let resource_tx = tx.clone();
    thread::spawn(move || brp::handle_resource_querying(resource_tx, &model.socket));

    const RENDER_INTERVAL: Duration = Duration::from_millis(100);

    while !matches!(model.state, State::Done) {
        match rx.recv_timeout(RENDER_INTERVAL) {
            Ok(msg) => {
                let mut next_msg = Some(msg);
                while let Some(m) = next_msg {
                    next_msg = update(&mut model, m);
                    terminal.draw(|f| view(&mut model, f))?;
                }
            }
            Err(std::sync::mpsc::RecvTimeoutError::Timeout) => {
                terminal.draw(|f| view(&mut model, f))?;
            }
            Err(std::sync::mpsc::RecvTimeoutError::Disconnected) => {
                break;
            }
        }
    }

    ratatui::restore();
    Ok(())
}

fn view(model: &mut Model, frame: &mut Frame) {
    let layout = Layout::default()
        .constraints([
            Constraint::Length(1),
            Constraint::Fill(1),
            Constraint::Length(1),
            Constraint::Length(1),
        ])
        .margin(1)
        .spacing(1)
        .split(frame.area());

    let is_entities_tab = !matches!(
        model.state,
        State::Connected {
            tab: Tab::Resources,
            ..
        }
    );

    let header_spans = if let State::Connected { .. } = &model.state {
        let entities_style = if is_entities_tab {
            Style::default().fg(WHITE).bg(PRIMARY_COLOR)
        } else {
            Style::default().dim()
        };
        let resources_style = if !is_entities_tab {
            Style::default().fg(WHITE).bg(PRIMARY_COLOR)
        } else {
            Style::default().dim()
        };
        vec![
            Span::styled(" brptui ", Style::default().fg(WHITE).bg(PRIMARY_COLOR)),
            Span::raw(" "),
            Span::styled(" Entities ", entities_style),
            Span::styled(" Resources ", resources_style),
        ]
    } else {
        vec![Span::styled(" brptui ", Style::default().fg(WHITE).bg(PRIMARY_COLOR))]
    };
    let text = Text::from(Line::from(header_spans));
    frame.render_widget(Paragraph::new(text), layout[0]);

    match &mut model.state {
        State::Connected {
            focus,
            tab,
            entities,
            entities_list,
            components,
            components_list,
            inspector,
            search,
            expanded,
            resources,
            resources_list,
            resource_value,
            selected_resource,
            ..
        } => {
            let search_area = layout[2];
            let body_area = layout[1];

            if *tab == Tab::Resources {
                let search_text = if search.active {
                    format!("Search: {} |", search.query)
                } else {
                    format!("{} resources", resources.len())
                };
                let search_style = if search.active {
                    Style::default().fg(PRIMARY_COLOR).bold()
                } else {
                    Style::default().dim()
                };
                frame.render_widget(Paragraph::new(search_text).style(search_style), search_area);

                let body_layout = Layout::new(
                    Direction::Horizontal,
                    [Constraint::Fill(1), Constraint::Fill(2)],
                )
                .split(body_area);

                let resources_block = Block::default()
                    .borders(Borders::RIGHT)
                    .border_type(BorderType::Thick)
                    .border_style(border_style(matches!(
                        focus,
                        Focus::Resources | Focus::Inspector
                    )));

                let inspector_block = Block::default()
                    .padding(Padding::left(1))
                    .borders(Borders::LEFT)
                    .border_type(BorderType::Thick)
                    .border_style(border_style(matches!(focus, Focus::Inspector)));

                let filtered: Vec<_> = resources
                    .iter()
                    .filter(|r| search.matches_resource(r))
                    .collect();

                if !filtered.is_empty() {
                    frame.render_stateful_widget(
                        PaginatedList::new(
                            filtered
                                .iter()
                                .map(|r| ShortName(r).to_string())
                                .map(Span::raw)
                                .map(Span::bold)
                                .map(Line::from),
                            *focus == Focus::Resources,
                        )
                        .block(resources_block),
                        body_layout[0],
                        resources_list,
                    );
                } else {
                    frame.render_widget(
                        Paragraph::new("Nothing to show")
                            .bold()
                            .block(resources_block),
                        body_layout[0],
                    );
                }

                if let Some(value) = resource_value {
                    frame.render_stateful_widget(
                        Inspector::new(value, *focus == Focus::Inspector)
                            .block(inspector_block),
                        body_layout[1],
                        inspector,
                    );
                } else if selected_resource.is_some() {
                    frame.render_widget(
                        Paragraph::new(vec![
                            Line::from(Span::raw("Cannot display this resource").bold()),
                            Line::from(""),
                            Line::from(
                                "The resource type may not implement Reflect,\nor the Bevy app may not have registered it for reflection.",
                            )
                            .dim(),
                        ])
                        .block(inspector_block),
                        body_layout[1],
                    );
                }
            } else {
            let search_results = if !search.query.is_empty() {
                search_entities(entities, &search.query)
            } else {
                Vec::new()
            };

            let flat = flatten_hierarchy(entities, expanded);
            let filtered: Vec<_> = flat
                .iter()
                .filter(|(e, _)| search.matches_entity(e))
                .cloned()
                .collect();

            if search.active {
                let search_text = format!("Search: {} |", search.query);
                frame.render_widget(
                    Paragraph::new(search_text).fg(PRIMARY_COLOR).bold(),
                    search_area,
                );
            } else {
                let search_text = if !search.query.is_empty() {
                    format!(
                        "Filter: \"{}\" ({} results)",
                        search.query,
                        search_results.len()
                    )
                } else {
                    format!("{} entities", flat.len())
                };
                frame.render_widget(Paragraph::new(search_text).dim(), search_area);
            }

            let body_layout = Layout::new(
                Direction::Horizontal,
                [
                    Constraint::Fill(1),
                    Constraint::Fill(1),
                    Constraint::Fill(2),
                ],
            )
            .split(body_area);

            let entities_block = Block::default()
                .borders(Borders::RIGHT)
                .border_type(BorderType::Thick)
                .border_style(border_style(matches!(
                    focus,
                    Focus::Entities | Focus::Components
                )));

            let components_block = Block::default().padding(Padding::horizontal(1));

            let inspector_block = Block::default()
                .padding(Padding::left(1))
                .borders(Borders::LEFT)
                .border_type(BorderType::Thick)
                .border_style(border_style(matches!(
                    focus,
                    Focus::Components | Focus::Inspector
                )));

            if !search_results.is_empty() {
                frame.render_stateful_widget(
                    PaginatedList::new(
                        search_results.iter().map(|r| {
                            r.entity.title_with_path(&r.path, true)
                        }),
                        *focus == Focus::Entities || *focus == Focus::Search,
                    )
                    .block(entities_block),
                    body_layout[0],
                    entities_list,
                );
            } else {
                frame.render_stateful_widget(
                    PaginatedList::new(
                        filtered.iter().map(|(e, d)| e.title(*d)),
                        *focus == Focus::Entities || *focus == Focus::Search,
                    )
                    .block(entities_block),
                    body_layout[0],
                    entities_list,
                );
            }

            if !components.is_empty() {
                frame.render_stateful_widget(
                    PaginatedList::new(
                        components
                            .iter()
                            .map(|(name, _)| ShortName(name).to_string())
                            .map(Span::raw)
                            .map(Span::bold)
                            .map(Line::from),
                        *focus == Focus::Components,
                    )
                    .block(components_block),
                    body_layout[1],
                    components_list,
                );
            } else {
                frame.render_widget(
                    Paragraph::new("Nothing to show")
                        .bold()
                        .block(components_block),
                    body_layout[1],
                );
            }

            if let Some(selected_idx) = components_list.selected().checked_sub(0) {
                if let Some((_, selected_value)) = components.get(selected_idx) {
                    frame.render_stateful_widget(
                        Inspector::new(selected_value, *focus == Focus::Inspector)
                            .block(inspector_block),
                        body_layout[2],
                        inspector,
                    );
                }
            }
            }
        }
        State::Disconnected { error } => {
            let error_text = error.as_deref().unwrap_or("Disconnected");
            let lines = vec![
                Line::from(Span::raw(error_text).bold()),
                Line::from(""),
                Line::from("Ensure your Bevy app has RemotePlugin + RemoteHttpPlugin enabled"),
                Line::from(format!("and is using bevy_remote 0.18 on {}", model.socket)),
            ];
            frame.render_widget(Paragraph::new(lines), layout[1]);
        }
        State::Done => {}
    }

    let active_keybinds = model.keybinds.active_keybinds(&model.state);
    frame.render_widget(KeybindDisplay(&active_keybinds[..]), layout[3]);
}

// ---------------------------------------------------------------------------
// Message preprocessing: reinterpret messages based on current state
// ---------------------------------------------------------------------------

fn preprocess_message(model: &Model, msg: Message) -> Option<Message> {
    let search_active =
        matches!(&model.state, State::Connected { search, .. } if search.active);

    if search_active {
        match msg {
            Message::ToggleSearch => return Some(Message::SearchChar('/')),
            Message::MoveLeft | Message::MoveRight => {
                return None; // Ignore left/right while searching
            }
            Message::MoveUp | Message::MoveDown => {
                // Allow navigation through filtered results
            }
            other => return Some(other),
        }
    }

    Some(msg)
}

// ---------------------------------------------------------------------------
// Update dispatcher
// ---------------------------------------------------------------------------

fn update(model: &mut Model, msg: Message) -> Option<Message> {
    let Some(msg) = preprocess_message(model, msg) else {
        return None;
    };

    match msg {
        Message::MoveLeft => handle_move_left(model),
        Message::MoveRight => handle_move_right(model),
        Message::MoveUp => handle_move_up(model),
        Message::MoveDown => handle_move_down(model),
        Message::PageUp => handle_page_up(model),
        Message::PageDown => handle_page_down(model),
        Message::Home => handle_home(model),
        Message::End => handle_end(model),
        Message::Delete => handle_delete(model),
        Message::SpawnComponnentsThread => handle_spawn_components_thread(model),
        Message::UpdateEntities(e) => handle_update_entities(model, e),
        Message::UpdateComponents(c) => handle_update_components(model, c),
        Message::UpdateResources(r) => handle_update_resources(model, r),
        Message::UpdateResourceValue(v) => handle_update_resource_value(model, v),
        Message::SpawnResourceThread => handle_spawn_resource_thread(model),
        Message::CommunicationFailed => handle_communication_failed(model),
        Message::CommunicationError(err) => handle_communication_error(model, err),
        Message::ToggleSearch => handle_toggle_search(model),
        Message::SearchChar(c) => handle_search_char(model, c),
        Message::SearchBackspace => handle_search_backspace(model),
        Message::SearchConfirm => handle_search_confirm(model),
        Message::SearchEscape => handle_search_escape(model),
        Message::ToggleTab => handle_toggle_tab(model),
        Message::Quit => handle_quit(model),
    }
}

// ---------------------------------------------------------------------------
// Navigation handlers
// ---------------------------------------------------------------------------

fn handle_move_left(model: &mut Model) -> Option<Message> {
    if let State::Connected { focus, tab, .. } = &mut model.state {
        *focus = match (*focus, *tab) {
            (Focus::Search, _) | (Focus::Components, _) => Focus::Entities,
            (Focus::Inspector, Tab::Resources) => Focus::Resources,
            (Focus::Inspector, _) => Focus::Components,
            (Focus::Resources, _) => Focus::Entities,
            _ => *focus,
        };
    }
    None
}

fn handle_move_right(model: &mut Model) -> Option<Message> {
    if let State::Connected {
        focus,
        tab,
        components,
        ..
    } = &mut model.state
    {
        *focus = match (*focus, *tab) {
            (Focus::Entities, _) if !components.is_empty() => Focus::Components,
            (Focus::Components, _) | (Focus::Search, _) => Focus::Inspector,
            (Focus::Resources, _) => Focus::Inspector,
            _ => *focus,
        };
    }
    None
}

fn handle_move_up(model: &mut Model) -> Option<Message> {
    if let State::Connected { focus, .. } = &model.state {
        match focus {
            Focus::Entities | Focus::Search => {
                handle_entity_list_movement(model, |list| list.select_previous());
                return Some(Message::SpawnComponnentsThread);
            }
            Focus::Components => {
                if let State::Connected { components_list, .. } = &mut model.state {
                    components_list.select_previous();
                }
            }
            Focus::Inspector => {
                if let State::Connected { inspector, .. } = &mut model.state {
                    inspector.select_previous();
                }
            }
            Focus::Resources => {
                if let State::Connected { resources_list, .. } = &mut model.state {
                    resources_list.select_previous();
                }
                return Some(Message::SpawnResourceThread);
            }
        }
    }
    None
}

fn handle_move_down(model: &mut Model) -> Option<Message> {
    if let State::Connected { focus, .. } = &model.state {
        match focus {
            Focus::Entities | Focus::Search => {
                handle_entity_list_movement(model, |list| list.select_next());
                return Some(Message::SpawnComponnentsThread);
            }
            Focus::Components => {
                if let State::Connected { components_list, .. } = &mut model.state {
                    components_list.select_next();
                }
            }
            Focus::Inspector => {
                if let State::Connected { inspector, .. } = &mut model.state {
                    inspector.select_next();
                }
            }
            Focus::Resources => {
                if let State::Connected { resources_list, .. } = &mut model.state {
                    resources_list.select_next();
                }
                return Some(Message::SpawnResourceThread);
            }
        }
    }
    None
}

fn handle_page_up(model: &mut Model) -> Option<Message> {
    if let State::Connected { focus, .. } = &model.state {
        match focus {
            Focus::Entities | Focus::Search => {
                handle_entity_list_movement(model, |list| list.select_previous_page());
                return Some(Message::SpawnComponnentsThread);
            }
            Focus::Components => {
                if let State::Connected { components_list, .. } = &mut model.state {
                    components_list.select_previous_page();
                }
            }
            Focus::Resources => {
                if let State::Connected { resources_list, .. } = &mut model.state {
                    resources_list.select_previous_page();
                }
                return Some(Message::SpawnResourceThread);
            }
            Focus::Inspector => {}
        }
    }
    None
}

fn handle_page_down(model: &mut Model) -> Option<Message> {
    if let State::Connected { focus, .. } = &model.state {
        match focus {
            Focus::Entities | Focus::Search => {
                handle_entity_list_movement(model, |list| list.select_next_page());
                return Some(Message::SpawnComponnentsThread);
            }
            Focus::Components => {
                if let State::Connected { components_list, .. } = &mut model.state {
                    components_list.select_next_page();
                }
            }
            Focus::Resources => {
                if let State::Connected { resources_list, .. } = &mut model.state {
                    resources_list.select_next_page();
                }
                return Some(Message::SpawnResourceThread);
            }
            Focus::Inspector => {}
        }
    }
    None
}

fn handle_home(model: &mut Model) -> Option<Message> {
    if let State::Connected { focus, .. } = &model.state {
        match focus {
            Focus::Entities | Focus::Search => {
                handle_entity_list_movement(model, |list| list.select_first());
            }
            Focus::Components => {
                if let State::Connected { components_list, .. } = &mut model.state {
                    components_list.select_first();
                }
            }
            Focus::Inspector => {
                if let State::Connected { inspector, .. } = &mut model.state {
                    inspector.select_first();
                }
            }
            Focus::Resources => {
                if let State::Connected { resources_list, .. } = &mut model.state {
                    resources_list.select_first();
                }
            }
        }
    }
    None
}

fn handle_end(model: &mut Model) -> Option<Message> {
    if let State::Connected { focus, .. } = &model.state {
        match focus {
            Focus::Entities | Focus::Search => {
                handle_entity_list_movement(model, |list| list.select_last());
            }
            Focus::Components => {
                if let State::Connected { components_list, .. } = &mut model.state {
                    components_list.select_last();
                }
            }
            Focus::Inspector => {
                if let State::Connected { inspector, .. } = &mut model.state {
                    inspector.select_last();
                }
            }
            Focus::Resources => {
                if let State::Connected { resources_list, .. } = &mut model.state {
                    resources_list.select_last();
                }
            }
        }
    }
    None
}

fn handle_entity_list_movement(model: &mut Model, movement: impl FnOnce(&mut PaginatedListState)) {
    if let State::Connected { entities_list, .. } = &mut model.state {
        movement(entities_list);
    }
}

// ---------------------------------------------------------------------------
// Operation handlers
// ---------------------------------------------------------------------------

fn handle_delete(model: &mut Model) -> Option<Message> {
    let socket = model.socket;

    if let State::Connected {
        focus,
        entities,
        entities_list,
        components,
        components_list,
        expanded,
        search,
        resources,
        resources_list,
        ..
    } = &model.state
    {
        match focus {
            Focus::Entities | Focus::Search => {
                let search_results = if !search.query.is_empty() {
                    search_entities(entities, &search.query)
                } else {
                    Vec::new()
                };

                let entity = if !search_results.is_empty() {
                    search_results.get(entities_list.selected()).map(|r| r.entity.id)
                } else {
                    let flat = flatten_hierarchy(entities, expanded);
                    let filtered: Vec<_> = flat
                        .iter()
                        .filter(|(e, _)| search.matches_entity(e))
                        .collect();
                    filtered.get(entities_list.selected()).map(|(e, _)| e.id)
                };

                if let Some(entity) = entity {
                    thread::spawn(move || {
                        let _ = brp::destroy_request(&socket, BrpDespawnEntityParams { entity });
                    });
                }
            }
            Focus::Components => {
                let filtered: Vec<_> = components
                    .iter()
                    .filter(|(n, v)| search.matches_component(n, v))
                    .collect();
                if let Some((component, _)) = filtered.get(components_list.selected()) {
                    let flat = flatten_hierarchy(entities, expanded);
                    let entity = flat[entities_list.selected()].0.id;
                    let component = component.clone();
                    thread::spawn(move || {
                        let _ = brp::remove_request(
                            &socket,
                            BrpRemoveComponentsParams {
                                entity,
                                components: vec![component],
                            },
                        );
                    });
                }
            }
            Focus::Inspector => {}
            Focus::Resources => {
                let filtered: Vec<_> = resources
                    .iter()
                    .filter(|path| search.matches_resource(path))
                    .collect();
                if let Some(resource) = filtered.get(resources_list.selected()) {
                    let resource = (*resource).clone();
                    thread::spawn(move || {
                        let _ = brp::resource_remove_request(
                            &socket,
                            BrpRemoveResourcesParams { resource },
                        );
                    });
                }
            }
        }
    }
    None
}

fn handle_spawn_components_thread(model: &mut Model) -> Option<Message> {
    if let State::Connected {
        entities,
        entities_list,
        expanded,
        components_thread_quitter,
        search,
        ..
    } = &mut model.state
    {
        if let Some(quitter) = components_thread_quitter {
            quitter.quit();
        }

        let search_results = if !search.query.is_empty() {
            search_entities(entities, &search.query)
        } else {
            Vec::new()
        };

        let entity = if !search_results.is_empty() {
            search_results.get(entities_list.selected()).map(|r| r.entity.id)
        } else {
            let flat = flatten_hierarchy(entities, expanded);
            flat.get(entities_list.selected()).map(|(e, _)| e.id)
        };

        if let Some(entity) = entity {
            let tx = model.message_tx.clone();
            let socket = model.socket;
            let quitter = ThreadQuitToken::new();
            *components_thread_quitter = Some(quitter.clone());
            thread::spawn(move || handle_components_querying(tx, &socket, entity, quitter));
        }
    }
    None
}

// ---------------------------------------------------------------------------
// Update handlers
// ---------------------------------------------------------------------------

fn handle_update_entities(model: &mut Model, new_entities: Vec<EntityMeta>) -> Option<Message> {
    if let State::Connected {
        entities, expanded, ..
    } = &mut model.state
    {
        let old_expanded = expanded.clone();
        *entities = new_entities;
        expanded.clear();
        for (e, v) in old_expanded {
            if entities.iter().any(|ent| ent.id == e) {
                expanded.insert(e, v);
            }
        }
    } else {
        model.state = State::Connected {
            focus: Focus::default(),
            tab: Tab::default(),
            entities: new_entities,
            entities_list: PaginatedListState::default(),
            components: Vec::new(),
            components_list: PaginatedListState::default(),
            components_thread_quitter: None,
            inspector: InspectorState::default(),
            search: SearchState::default(),
            expanded: HashMap::new(),
            resources: Vec::new(),
            resources_list: PaginatedListState::default(),
            selected_resource: None,
            resource_value: None,
            resource_thread_quitter: None,
        };
        return Some(Message::SpawnComponnentsThread);
    }
    None
}

fn handle_update_components(model: &mut Model, new_components: Vec<(String, Value)>) -> Option<Message> {
    if let State::Connected { components, .. } = &mut model.state {
        *components = new_components;
    }
    None
}

fn handle_update_resources(model: &mut Model, new_resources: Vec<String>) -> Option<Message> {
    if let State::Connected { resources, .. } = &mut model.state {
        *resources = new_resources;
    }
    None
}

fn handle_update_resource_value(model: &mut Model, value: Option<Value>) -> Option<Message> {
    if let State::Connected { resource_value, .. } = &mut model.state {
        *resource_value = value;
    }
    None
}

fn handle_spawn_resource_thread(model: &mut Model) -> Option<Message> {
    if let State::Connected {
        resources,
        resources_list,
        search,
        resource_thread_quitter,
        selected_resource,
        resource_value,
        ..
    } = &mut model.state
    {
        if let Some(quitter) = resource_thread_quitter {
            quitter.quit();
        }

        let filtered: Vec<_> = resources
            .iter()
            .filter(|path| search.matches_resource(path))
            .collect();

        let resource_path = filtered
            .get(resources_list.selected())
            .cloned()
            .cloned();

        if let Some(resource_path) = resource_path {
            let tx = model.message_tx.clone();
            let socket = model.socket;
            let quitter = ThreadQuitToken::new();
            *resource_thread_quitter = Some(quitter.clone());
            *selected_resource = Some(resource_path.clone());
            *resource_value = None;
            thread::spawn(move || {
                brp::handle_resource_value_querying(tx, &socket, resource_path, quitter)
            });
        }
    }
    None
}

// ---------------------------------------------------------------------------
// Error handlers
// ---------------------------------------------------------------------------

fn handle_communication_failed(model: &mut Model) -> Option<Message> {
    model.state = State::Disconnected {
        error: Some(format!(
            "Cannot connect to {}.\nEnsure the Bevy app is running with bevy_remote 0.18.",
            model.socket
        )),
    };
    None
}

fn handle_communication_error(model: &mut Model, err: String) -> Option<Message> {
    model.state = State::Disconnected { error: Some(err) };
    None
}

// ---------------------------------------------------------------------------
// Search handlers
// ---------------------------------------------------------------------------

fn handle_toggle_search(model: &mut Model) -> Option<Message> {
    if let State::Connected { search, focus, .. } = &mut model.state {
        if search.active {
            search.active = false;
        } else {
            search.active = true;
            search.query.clear();
            *focus = Focus::Search;
        }
        push_search_filter(model);
    }
    None
}

fn push_search_filter(model: &Model) {
    if let State::Connected { search, .. } = &model.state {
        let query = if search.active && !search.query.is_empty() {
            Some(search.query.clone())
        } else {
            None
        };
        if let Ok(mut guard) = model.search_filter.lock() {
            *guard = query;
        }
    }
}

fn handle_search_char(model: &mut Model, c: char) -> Option<Message> {
    if let State::Connected { search, .. } = &mut model.state {
        if search.active {
            search.query.push(c);
            push_search_filter(model);
        }
    }
    None
}

fn handle_search_backspace(model: &mut Model) -> Option<Message> {
    if let State::Connected { search, .. } = &mut model.state {
        if search.active {
            search.query.pop();
            push_search_filter(model);
        }
    }
    None
}

fn handle_search_confirm(model: &mut Model) -> Option<Message> {
    if let State::Connected {
        search,
        focus,
        entities,
        entities_list,
        expanded,
        ..
    } = &mut model.state
    {
        if search.active {
            let search_results = if !search.query.is_empty() {
                search_entities(entities, &search.query)
            } else {
                Vec::new()
            };

            if let Some(result) = search_results.get(entities_list.selected()) {
                for ancestor in &result.ancestors {
                    expanded.insert(*ancestor, true);
                }
            }

            search.active = false;
            if matches!(focus, Focus::Search) {
                *focus = Focus::Entities;
            }
        } else {
            let flat = flatten_hierarchy(entities, expanded);
            if let Some((entity, _)) = flat.get(entities_list.selected()) {
                if !entity.children.is_empty() {
                    let is_expanded = expanded.get(&entity.id).copied().unwrap_or(false);
                    expanded.insert(entity.id, !is_expanded);
                }
            }
        }
    }
    None
}

fn handle_search_escape(model: &mut Model) -> Option<Message> {
    if let State::Connected { search, focus, .. } = &mut model.state {
        if search.active {
            search.active = false;
            search.query.clear();
            if matches!(focus, Focus::Search) {
                *focus = Focus::Entities;
            }
        } else {
            search.query.clear();
        }
        push_search_filter(model);
    }
    None
}

fn handle_toggle_tab(model: &mut Model) -> Option<Message> {
    if let State::Connected { focus, tab, .. } = &mut model.state {
        match tab {
            Tab::Entities => {
                *tab = Tab::Resources;
                *focus = Focus::Resources;
            }
            Tab::Resources => {
                *tab = Tab::Entities;
                *focus = Focus::Entities;
            }
        }
    }
    None
}

// ---------------------------------------------------------------------------
// Lifecycle handlers
// ---------------------------------------------------------------------------

fn handle_quit(model: &mut Model) -> Option<Message> {
    model.state = State::Done;
    None
}

fn border_style(focused: bool) -> Style {
    if focused {
        Style::default().fg(PRIMARY_COLOR)
    } else {
        Style::default().dim()
    }
}

#[derive(Debug, Default, Clone)]
struct ThreadQuitToken {
    quit: Arc<AtomicBool>,
}

impl ThreadQuitToken {
    fn new() -> Self {
        Self {
            quit: Arc::new(AtomicBool::new(false)),
        }
    }

    fn quit(&mut self) {
        self.quit.store(true, Ordering::Relaxed);
    }

    fn should_quit(&self) -> bool {
        self.quit.load(Ordering::Relaxed)
    }
}
