use typed_ecs::{
    macros::generate_collection,
    plugin::Plugin,
    shared_data::SharedData,
};

/// Shared state for compile-time typed ECS plugins.
#[derive(Default)]
pub struct ServerEcsState;

impl SharedData for ServerEcsState {
    fn build() -> Self {
        Self
    }
}

/// Minimal core plugin used as the integration point for `typed_ecs`.
pub struct CorePlugin;

impl Plugin<ServerEcsState> for CorePlugin {
    fn build() -> Self {
        Self
    }
}

generate_collection!(CorePlugin);

/// Builds the typed ECS plugin collection used by the server.
pub fn build_server_collection() -> GeneratedPluginCollection<ServerEcsState> {
    build_generated_collection::<ServerEcsState>()
}

#[cfg(test)]
mod tests {
    use super::*;
    use typed_ecs::plugin_collection::PluginCollection;

    #[test]
    fn typed_ecs_collection_builds_and_runs_startup() {
        let mut collection = build_server_collection();
        let state = ServerEcsState::build();
        collection.startup_all(&state);
    }
}
