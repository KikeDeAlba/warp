use warp_core::features::FeatureFlag;
use warpui::App;

use super::*;
use crate::test_util::settings::initialize_settings_for_tests;

#[test]
fn init_registers_nothing_with_the_flag_off() {
    let _flag = FeatureFlag::AgentWorkspace.override_enabled(false);
    App::test((), |mut app| async move {
        initialize_settings_for_tests(&mut app);
        app.update(init);
        app.read(|ctx| {
            assert!(!ctx.has_singleton_model::<session::AgentWorkspaceModel>());
            assert!(!ctx.has_singleton_model::<gaze::GazeClient>());
            assert!(!ctx.has_singleton_model::<accounts::AccountStore>());
            assert!(!ctx.has_singleton_model::<agents::AgentRegistry>());
            assert!(!ctx.has_singleton_model::<rules::RulesSync>());
            assert!(!ctx.has_singleton_model::<subagents::SubagentSync>());
            assert!(!ctx.has_singleton_model::<brains::BrainsModel>());
        });
    });
}
