use typed_ecs::{plugin::Plugin, shared_data::SharedData};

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

/// Builds the core typed-ECS plugin.
pub fn build_core_plugin() -> CorePlugin {
    <CorePlugin as Plugin<ServerEcsState>>::build()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn typed_ecs_core_plugin_builds() {
        let _plugin = build_core_plugin();
        let _state = ServerEcsState::build();
    }
}
