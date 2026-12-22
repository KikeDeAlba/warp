use uuid::Uuid;
use warpui::{App, ModelHandle};

use super::*;
use crate::agent_workspace::ids::BuiltinAgent;
use crate::test_util::settings::initialize_settings_for_tests;

fn brain(name: &str) -> BrainName {
    BrainName::new(name).unwrap()
}

fn account(name: &str) -> AccountName {
    AccountName::new(name).unwrap()
}

fn session(n: u128) -> SessionId {
    SessionId(Uuid::from_u128(n))
}

fn setup(app: &mut App) -> ModelHandle<AgentWorkspaceModel> {
    initialize_settings_for_tests(app);
    app.update(AgentWorkspaceSettings::register);
    app.add_singleton_model(|_| AgentWorkspaceModel::new())
}

fn record_events(
    app: &mut App,
    model: &ModelHandle<AgentWorkspaceModel>,
) -> async_channel::Receiver<AgentWorkspaceEvent> {
    let (sender, receiver) = async_channel::unbounded();
    app.update(|ctx| {
        ctx.subscribe_to_model(model, move |_, event, _| {
            let _ = sender.try_send(event.clone());
        });
    });
    receiver
}

fn drain(receiver: &async_channel::Receiver<AgentWorkspaceEvent>) -> Vec<AgentWorkspaceEvent> {
    std::iter::from_fn(|| receiver.try_recv().ok()).collect()
}

#[test]
fn bind_then_binding_or_default_returns_bound() {
    App::test((), |mut app| async move {
        let model = setup(&mut app);
        let bound = PaneBinding {
            account: Some(account("acme")),
            agent: Some(AgentId::Builtin(BuiltinAgent::Claude)),
            brains: vec![brain("acme")],
            extra_env: BTreeMap::new(),
        };
        let returned = model.update(&mut app, |model, ctx| {
            model.bind(session(1), bound.clone(), ctx);
            model.binding_or_default(session(1), ctx)
        });
        assert_eq!(returned, bound);
    });
}

#[test]
fn defaults_come_from_settings() {
    App::test((), |mut app| async move {
        let model = setup(&mut app);
        app.update(|ctx| {
            AgentWorkspaceSettings::handle(ctx).update(ctx, |settings, ctx| {
                settings
                    .default_account
                    .set_value("acme".to_owned(), ctx)
                    .unwrap();
                settings
                    .default_brains
                    .set_value(vec!["globex".to_owned(), "acme".to_owned()], ctx)
                    .unwrap();
            });
        });
        let events = record_events(&mut app, &model);

        let binding = model.update(&mut app, |model, ctx| {
            model.binding_or_default(session(2), ctx)
        });

        assert_eq!(binding.account, Some(account("acme")));
        assert_eq!(binding.agent, None);
        assert_eq!(binding.brains, vec![brain("globex"), brain("acme")]);
        assert_eq!(drain(&events), vec![AgentWorkspaceEvent::Bound(session(2))]);
        model.read(&app, |model, _| {
            assert_eq!(model.binding(session(2)), Some(&binding));
        });
    });
}

#[test]
fn spec_without_brains_uses_default_brains() {
    App::test((), |mut app| async move {
        let model = setup(&mut app);
        app.update(|ctx| {
            AgentWorkspaceSettings::handle(ctx).update(ctx, |settings, ctx| {
                settings
                    .default_brains
                    .set_value(vec!["acme".to_owned()], ctx)
                    .unwrap();
            });
        });
        let binding = model.update(&mut app, |model, ctx| {
            model.bind_spec(
                session(3),
                PaneWorkspaceSpec {
                    account: Some(account("globex")),
                    agent: Some(AgentId::Builtin(BuiltinAgent::Codex)),
                    brains: None,
                    extra_env: BTreeMap::new(),
                },
                ctx,
            );
            model.binding(session(3)).cloned()
        });
        let binding = binding.unwrap();
        assert_eq!(binding.brains, vec![brain("acme")]);
        assert_eq!(binding.account, Some(account("globex")));

        let explicit = PaneWorkspaceSpec {
            brains: Some(vec![]),
            ..Default::default()
        }
        .into_binding(&[brain("acme")]);
        assert!(explicit.brains.is_empty());
    });
}

#[test]
fn set_brains_emits_event() {
    App::test((), |mut app| async move {
        let model = setup(&mut app);
        model.update(&mut app, |model, ctx| {
            model.bind(session(4), PaneBinding::default(), ctx);
        });
        let events = record_events(&mut app, &model);

        model.update(&mut app, |model, ctx| {
            model.set_brains(session(4), vec![brain("acme")], ctx);
            model.set_brains(session(4), vec![brain("acme")], ctx);
            model.set_brains(session(99), vec![brain("acme")], ctx);
            model.unbind(session(4), ctx);
            model.unbind(session(4), ctx);
        });

        assert_eq!(
            drain(&events),
            vec![
                AgentWorkspaceEvent::BrainsChanged(session(4)),
                AgentWorkspaceEvent::Unbound(session(4)),
            ]
        );
    });
}

#[test]
fn counts_sessions_by_account_and_brain() {
    App::test((), |mut app| async move {
        let model = setup(&mut app);
        model.update(&mut app, |model, ctx| {
            model.bind(
                session(5),
                PaneBinding {
                    account: Some(account("acme")),
                    brains: vec![brain("acme"), brain("globex")],
                    ..Default::default()
                },
                ctx,
            );
            model.bind(
                session(6),
                PaneBinding {
                    account: Some(account("acme")),
                    brains: vec![brain("globex")],
                    ..Default::default()
                },
                ctx,
            );
            model.bind(session(7), PaneBinding::default(), ctx);
        });
        model.read(&app, |model, _| {
            assert_eq!(model.sessions_using_account(&account("acme")), 2);
            assert_eq!(model.sessions_using_account(&account("globex")), 0);
            assert_eq!(model.sessions_using_brain(&brain("globex")), 2);
            assert_eq!(model.sessions_using_brain(&brain("acme")), 1);
            assert_eq!(model.iter().count(), 3);
        });
    });
}
