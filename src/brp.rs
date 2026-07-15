use crate::PRIMARY_COLOR;
use crate::{Message, ThreadQuitToken};
use anyhow::anyhow;
use bevy_ecs::entity::Entity;
use bevy_remote::{
    builtin_methods::{
        BrpDespawnEntityParams, BrpGetComponentsParams, BrpGetComponentsResponse,
        BrpGetResourcesParams, BrpGetResourcesResponse, BrpListComponentsParams,
        BrpListComponentsResponse, BrpListResourcesResponse, BrpQuery, BrpQueryFilter,
        BrpQueryParams, BrpQueryResponse, BrpRemoveComponentsParams, BrpRemoveResourcesParams,
        ComponentSelector,
    },
    BrpPayload, BrpRequest,
};
use ratatui::{
    style::Stylize,
    text::{Line, Span},
};
use serde::{de::DeserializeOwned, Deserialize, Serialize};
use std::collections::HashMap;
use std::{
    net::{IpAddr, Ipv4Addr, SocketAddr},
    sync::{mpsc, Arc, Mutex},
    time::{Duration, Instant},
};

pub const DEFAULT_SOCKET: SocketAddr =
    SocketAddr::new(IpAddr::V4(Ipv4Addr::new(127, 0, 0, 1)), 15702);
pub const QUERY_COOLDOWN: Duration = Duration::from_millis(100);

#[derive(Debug, Clone)]
pub struct EntityMeta {
    pub id: Entity,
    pub name: Option<String>,
    pub parent: Option<Entity>,
    pub children: Vec<Entity>,
    pub component_names: Vec<String>,
}

impl EntityMeta {
    pub fn title(&self, depth: usize) -> Line<'_> {
        let indent = if depth == 0 {
            String::new()
        } else {
            let mut s = String::new();
            for _ in 0..depth - 1 {
                s.push_str("  ");
            }
            s.push_str("└─ ");
            s
        };
        let mut spans = vec![Span::raw(indent), Span::raw(self.name()).bold()];
        if !self.children.is_empty() {
            spans.push(Span::raw(format!(" ({})", self.children.len())).dim());
        }
        spans.push(Span::raw(" "));
        spans.push(Span::raw(self.id.to_string()).dim());
        Line::from(spans)
    }

    pub fn title_with_path<'a>(&self, path: &'a [String], is_match: bool) -> Line<'a> {
        let mut spans = Vec::new();
        for (i, segment) in path.iter().enumerate() {
            if i > 0 {
                spans.push(Span::raw(" > ").dim());
            }
            if i == path.len() - 1 && is_match {
                spans.push(Span::raw(segment).fg(PRIMARY_COLOR).bold());
            } else {
                spans.push(Span::raw(segment).dim());
            }
        }
        if !self.children.is_empty() {
            spans.push(Span::raw(format!(" ({})", self.children.len())).dim());
        }
        spans.push(Span::raw(" "));
        spans.push(Span::raw(self.id.to_string()).dim());
        Line::from(spans)
    }

    pub fn name(&self) -> String {
        self.name.clone().unwrap_or_else(|| String::from("Entity"))
    }
}

pub fn flatten_hierarchy(
    entities: &[EntityMeta],
    expanded: &HashMap<Entity, bool>,
) -> Vec<(EntityMeta, usize)> {
    let entity_map: HashMap<Entity, &EntityMeta> = entities.iter().map(|e| (e.id, e)).collect();
    let roots: Vec<&EntityMeta> = entities.iter().filter(|e| e.parent.is_none()).collect();
    let mut result = Vec::new();
    for root in roots {
        flatten_entity(root, &entity_map, expanded, &mut result, 0);
    }
    result
}

pub struct SearchResult {
    pub entity: EntityMeta,
    pub path: Vec<String>,
    pub ancestors: Vec<Entity>,
}

pub fn search_entities(entities: &[EntityMeta], query: &str) -> Vec<SearchResult> {
    if query.is_empty() {
        return Vec::new();
    }

    let entity_map: HashMap<Entity, &EntityMeta> = entities.iter().map(|e| (e.id, e)).collect();
    let q = query.to_lowercase();

    let mut results = Vec::new();
    for entity in entities {
        let name = entity.name().to_lowercase();
        let id_str = entity.id.to_string();
        let has_matching_component = entity
            .component_names
            .iter()
            .any(|c| c.to_lowercase().contains(&q));

        if name.contains(&q) || id_str.contains(&q) || has_matching_component {
            let path = build_entity_path(entity, &entity_map);
            let ancestors = build_ancestor_list(entity, &entity_map);
            results.push(SearchResult {
                entity: entity.clone(),
                path,
                ancestors,
            });
        }
    }

    results.sort_by(|a, b| {
        let a_name = a.entity.name().to_lowercase();
        let b_name = b.entity.name().to_lowercase();
        let a_starts = a_name.starts_with(&q);
        let b_starts = b_name.starts_with(&q);

        match (a_starts, b_starts) {
            (true, false) => std::cmp::Ordering::Less,
            (false, true) => std::cmp::Ordering::Greater,
            _ => a_name.cmp(&b_name),
        }
    });

    results
}

fn build_entity_path(
    entity: &EntityMeta,
    entity_map: &HashMap<Entity, &EntityMeta>,
) -> Vec<String> {
    let mut path = Vec::new();
    let mut current = entity;

    loop {
        path.push(current.name());
        if let Some(parent_id) = current.parent {
            if let Some(parent) = entity_map.get(&parent_id) {
                current = parent;
                continue;
            }
        }
        break;
    }

    path.reverse();
    path
}

fn build_ancestor_list(
    entity: &EntityMeta,
    entity_map: &HashMap<Entity, &EntityMeta>,
) -> Vec<Entity> {
    let mut ancestors = Vec::new();
    let mut current = entity;

    loop {
        if let Some(parent_id) = current.parent {
            ancestors.push(parent_id);
            if let Some(parent) = entity_map.get(&parent_id) {
                current = parent;
                continue;
            }
        }
        break;
    }

    ancestors.reverse();
    ancestors
}

pub fn handle_resource_querying(tx: mpsc::Sender<Message>, socket: &SocketAddr) {
    let mut last_time = Instant::now();
    let mut was_connected = false;
    loop {
        if let Ok(response) = resource_list_request(socket) {
            was_connected = true;
            tx.send(Message::UpdateResources(response)).unwrap();
        } else {
            if was_connected {
                was_connected = false;
                tx.send(Message::CommunicationFailed).unwrap();
            }
        }

        let elapsed = last_time.elapsed();
        last_time = Instant::now();
        std::thread::sleep(QUERY_COOLDOWN.saturating_sub(elapsed));
    }
}

pub fn handle_resource_value_querying(
    tx: mpsc::Sender<Message>,
    socket: &SocketAddr,
    resource: String,
    quit: ThreadQuitToken,
) {
    let params = BrpGetResourcesParams { resource };

    let mut last_time = Instant::now();
    loop {
        if quit.should_quit() {
            return;
        }

        if let Ok(response) = resource_get_request(socket, params.clone()) {
            tx.send(Message::UpdateResourceValue(Some(response.value)))
                .unwrap();
        } else {
            tx.send(Message::UpdateResourceValue(None)).unwrap();
            return;
        }

        let elapsed = last_time.elapsed();
        last_time = Instant::now();
        std::thread::sleep(QUERY_COOLDOWN.saturating_sub(elapsed));
    }
}

fn flatten_entity<'a>(
    entity: &'a EntityMeta,
    entity_map: &HashMap<Entity, &'a EntityMeta>,
    expanded: &HashMap<Entity, bool>,
    out: &mut Vec<(EntityMeta, usize)>,
    depth: usize,
) {
    out.push((entity.clone(), depth));
    if expanded.get(&entity.id).copied().unwrap_or(false) {
        for child_id in &entity.children {
            if let Some(child) = entity_map.get(child_id) {
                flatten_entity(child, entity_map, expanded, out, depth + 1);
            }
        }
    }
}

/// Query the connected BRP-enabled Bevy app every [`QUERY_COOLDOWN`] seconds.
///
/// Resulting [`Message`]s will be sent using the given [`mpsc::Sender`] to the
/// main thread to be handled.
pub fn handle_entity_querying(
    tx: mpsc::Sender<Message>,
    socket: &SocketAddr,
    search_query: Arc<Mutex<Option<String>>>,
) {
    let mut last_time = Instant::now();
    let mut was_connected = false;
    let mut all_component_types: Option<Vec<String>> = None;
    loop {
        let mut has_types: Vec<String> = Vec::new();
        if let Ok(guard) = search_query.lock() {
            if let Some(ref q) = guard.as_ref() {
                if !q.is_empty() {
                    if all_component_types.is_none() {
                        if let Ok(types) = list_all_components_request(socket) {
                            all_component_types = Some(types);
                        }
                    }
                    if let Some(ref types) = all_component_types {
                        let q_lower = q.to_lowercase();
                        has_types = types
                            .iter()
                            .filter(|t| t.to_lowercase().contains(&q_lower))
                            .cloned()
                            .collect();
                    }
                }
            }
        }

        let params = BrpQueryParams {
            data: BrpQuery {
                option: ComponentSelector::Paths(vec![
                    "bevy_ecs::name::Name".to_string(),
                    "bevy_ecs::hierarchy::ChildOf".to_string(),
                    "bevy_ecs::hierarchy::Children".to_string(),
                ]),
                has: has_types.clone(),
                ..Default::default()
            },
            filter: BrpQueryFilter::default(),
            strict: false,
        };

        if let Ok(response) = query_request(socket, params) {
            was_connected = true;
            let entities: Vec<EntityMeta> = response
                .iter()
                .map(|row| {
                    let name = row
                        .components
                        .get("bevy_ecs::name::Name")
                        .and_then(|v| v.as_str())
                        .map(String::from);
                    let parent = row
                        .components
                        .get("bevy_ecs::hierarchy::ChildOf")
                        .and_then(|v| v.as_u64())
                        .map(|n| Entity::from_bits(n));
                    let children = row
                        .components
                        .get("bevy_ecs::hierarchy::Children")
                        .and_then(|v| v.as_array())
                        .map(|arr| {
                            arr.iter()
                                .filter_map(|e| e.as_u64().map(|n| Entity::from_bits(n)))
                                .collect()
                        })
                        .unwrap_or_default();
                    let component_names: Vec<String> = row
                        .has
                        .iter()
                        .filter(|(_, v)| v.as_bool().unwrap_or(false))
                        .map(|(k, _)| k.clone())
                        .collect();
                    EntityMeta {
                        id: row.entity,
                        name,
                        parent,
                        children,
                        component_names,
                    }
                })
                .collect();

            tx.send(Message::UpdateEntities(entities)).unwrap();
        } else {
            if was_connected {
                was_connected = false;
                tx.send(Message::CommunicationFailed).unwrap();
            }
        };

        let elapsed = last_time.elapsed();
        last_time = Instant::now();
        std::thread::sleep(QUERY_COOLDOWN.saturating_sub(elapsed));
    }
}

pub fn handle_components_querying(
    tx: mpsc::Sender<Message>,
    socket: &SocketAddr,
    entity: Entity,
    quit: ThreadQuitToken,
) {
    let Ok(components) = list_request(socket, BrpListComponentsParams { entity }) else {
        tx.send(Message::CommunicationFailed).unwrap();
        return;
    };

    let params = BrpGetComponentsParams {
        entity,
        components,
        strict: false,
    };

    let mut last_time = Instant::now();
    loop {
        if quit.should_quit() {
            return;
        }

        if let Ok(BrpGetComponentsResponse::Lenient {
            components,
            errors: _,
        }) = get_request(socket, params.clone())
        {
            let mut components: Vec<_> = components.into_iter().collect();
            components.sort_by(|a, b| a.0.cmp(&b.0));
            tx.send(Message::UpdateComponents(components)).unwrap();
        } else {
            // We don't send a CommunicationFailed message here as it will trigger when the entity
            // is deleted.
            return;
        }

        let elapsed = last_time.elapsed();
        last_time = Instant::now();
        std::thread::sleep(QUERY_COOLDOWN.saturating_sub(elapsed));
    }
}

/// Post a `world.get_components` request.
pub fn get_request(
    socket: &SocketAddr,
    params: BrpGetComponentsParams,
) -> anyhow::Result<BrpGetComponentsResponse> {
    request::<BrpGetComponentsParams, BrpGetComponentsResponse>(
        socket,
        bevy_remote::builtin_methods::BRP_GET_COMPONENTS_METHOD,
        params,
    )
}

/// Post a `world.query` request.
pub fn query_request(
    socket: &SocketAddr,
    params: BrpQueryParams,
) -> anyhow::Result<BrpQueryResponse> {
    request::<BrpQueryParams, BrpQueryResponse>(
        socket,
        bevy_remote::builtin_methods::BRP_QUERY_METHOD,
        params,
    )
}

/// Post a `world.despawn_entity` request.
pub fn destroy_request(socket: &SocketAddr, params: BrpDespawnEntityParams) -> anyhow::Result<()> {
    request::<BrpDespawnEntityParams, ()>(
        socket,
        bevy_remote::builtin_methods::BRP_DESPAWN_COMPONENTS_METHOD,
        params,
    )
}

/// Post a `world.remove_components` request.
pub fn remove_request(
    socket: &SocketAddr,
    params: BrpRemoveComponentsParams,
) -> anyhow::Result<()> {
    request::<BrpRemoveComponentsParams, ()>(
        socket,
        bevy_remote::builtin_methods::BRP_REMOVE_COMPONENTS_METHOD,
        params,
    )
}

/// Post a `world.list_components` request.
pub fn list_request(
    socket: &SocketAddr,
    params: BrpListComponentsParams,
) -> anyhow::Result<BrpListComponentsResponse> {
    request::<BrpListComponentsParams, BrpListComponentsResponse>(
        socket,
        bevy_remote::builtin_methods::BRP_LIST_COMPONENTS_METHOD,
        params,
    )
}

/// Post a `world.list_components` request with no params to list all registered component types.
pub fn list_all_components_request(socket: &SocketAddr) -> anyhow::Result<BrpListComponentsResponse> {
    request::<(), BrpListComponentsResponse>(
        socket,
        bevy_remote::builtin_methods::BRP_LIST_COMPONENTS_METHOD,
        (),
    )
}

/// Post a `world.list_resources` request.
pub fn resource_list_request(socket: &SocketAddr) -> anyhow::Result<BrpListResourcesResponse> {
    request::<(), BrpListResourcesResponse>(
        socket,
        bevy_remote::builtin_methods::BRP_LIST_RESOURCES_METHOD,
        (),
    )
}

/// Post a `world.get_resources` request.
pub fn resource_get_request(
    socket: &SocketAddr,
    params: BrpGetResourcesParams,
) -> anyhow::Result<BrpGetResourcesResponse> {
    request::<BrpGetResourcesParams, BrpGetResourcesResponse>(
        socket,
        bevy_remote::builtin_methods::BRP_GET_RESOURCE_METHOD,
        params,
    )
}

/// Post a `world.remove_resources` request.
pub fn resource_remove_request(
    socket: &SocketAddr,
    params: BrpRemoveResourcesParams,
) -> anyhow::Result<()> {
    request::<BrpRemoveResourcesParams, ()>(
        socket,
        bevy_remote::builtin_methods::BRP_REMOVE_RESOURCE_METHOD,
        params,
    )
}

fn request<Params: Serialize, Response: DeserializeOwned>(
    socket: &SocketAddr,
    method: &str,
    params: Params,
) -> anyhow::Result<Response> {
    let request = BrpRequest {
        method: String::from(method),
        id: None,
        params: Some(serde_json::to_value(params)?),
    };

    let response = ureq::post(&format!("http://{socket}/"))
        .send_json(request)?
        .into_json::<BrpResponse>()?;

    let body = match response.payload {
        BrpPayload::Result(value) => serde_json::from_value(value)?,
        BrpPayload::Error(err) => return Err(anyhow!("BrpPayload was an error: {err:?}")),
    };

    Ok(body)
}

/// A copy of [`bevy_remote::BrpResponse`] since it can't be deserialized due to `&'static str`.
#[derive(Debug, Deserialize, Clone)]
pub struct BrpResponse {
    /// The actual response payload.
    #[serde(flatten)]
    pub payload: BrpPayload,
}
