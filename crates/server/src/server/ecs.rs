use typed_ecs::{
    app::App,
    macros::generate_collection,
    plugin::Plugin,
    plugin_collection::PluginCollection,
    shared_data::SharedData,
};

/// Shared state for compile-time typed ECS plugins.
#[derive(Debug, Default)]
pub struct ServerEcsState {
    pub startup_done: bool,
    pub update_count: u64,
}

impl SharedData for ServerEcsState {
    fn build() -> Self {
        Self::default()
    }
}

/// Minimal core plugin used as the integration point for `typed_ecs`.
pub struct CorePlugin;

impl Plugin<ServerEcsState> for CorePlugin {
    fn build() -> Self {
        Self
    }

    fn apply_startup(&mut self, sd: &mut ServerEcsState) {
        sd.startup_done = true;
    }

    fn apply_update(&mut self, sd: &mut ServerEcsState) {
        sd.update_count = sd.update_count.saturating_add(1);
    }
}

generate_collection!(CorePlugin);

/// Runtime wrapper that drives the generated compile-time ECS collection.
pub struct ServerEcs {
    app: App<ServerEcsState, GeneratedPluginCollection<ServerEcsState>>,
}

impl Default for ServerEcs {
    fn default() -> Self {
        Self::new()
    }
}

impl ServerEcs {
    pub fn new() -> Self {
        Self {
            app: App::new(build_generated_collection::<ServerEcsState>()),
        }
    }

    /// Runs the one-time startup schedules.
    pub fn startup(&mut self) {
        self.app.plugin_collection.startup_all(&self.app.shared_data);
        self.app
            .plugin_collection
            .apply_startup_all(&mut self.app.shared_data);
    }

    /// Runs one synchronous update slice of the ECS collection.
    /// Async schedules are intentionally not driven by the server tick loop.
    pub fn tick(&mut self) {
        self.app.plugin_collection.pre_update_all(&self.app.shared_data);
        self.app
            .plugin_collection
            .apply_pre_update_all(&mut self.app.shared_data);
        self.app.plugin_collection.update_all(&self.app.shared_data);
        self.app
            .plugin_collection
            .apply_update_all(&mut self.app.shared_data);
        self.app.plugin_collection.post_update_all(&self.app.shared_data);
        self.app
            .plugin_collection
            .apply_post_update_all(&mut self.app.shared_data);
        self.app
            .plugin_collection
            .exit_check_all(&mut self.app.should_exit, &self.app.shared_data);
    }

    pub fn state(&self) -> &ServerEcsState {
        &self.app.shared_data
    }

    pub fn should_exit(&self) -> bool {
        self.app.should_exit.get_val()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn server_ecs_drives_startup_and_ticks() {
        let mut ecs = ServerEcs::new();
        ecs.startup();
        assert!(ecs.state().startup_done);
        for _ in 0..3 {
            ecs.tick();
        }
        assert_eq!(ecs.state().update_count, 3);
        assert!(!ecs.should_exit());
    }
}
