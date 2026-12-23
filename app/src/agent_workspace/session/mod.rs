use std::collections::{BTreeMap, HashMap};
use std::ffi::OsString;

use serde::{Deserialize, Serialize};
use settings::Setting as _;
use warpui::{AppContext, Entity, ModelContext, SingletonEntity};

use super::ids::{AccountName, AgentId, BrainName, SessionId};
use super::settings::{AgentWorkspaceSettings, parse_brain_list, parse_default_account};

/// What a terminal pane was opened with.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct PaneBinding {
    pub account: Option<AccountName>,
    pub agent: Option<AgentId>,
    /// Empty means the pane has no memory.
    pub brains: Vec<BrainName>,
    /// Static environment of a custom agent.
    pub extra_env: BTreeMap<String, String>,
}

/// Launch intent carried by a pane template, applied when the pane's session is created.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct PaneWorkspaceSpec {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub account: Option<AccountName>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub agent: Option<AgentId>,
    /// `None` uses the default brains for new panes.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub brains: Option<Vec<BrainName>>,
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub extra_env: BTreeMap<String, String>,
}

impl PaneWorkspaceSpec {
    pub fn into_binding(self, default_brains: &[BrainName]) -> PaneBinding {
        PaneBinding {
            account: self.account,
            agent: self.agent,
            brains: self.brains.unwrap_or_else(|| default_brains.to_vec()),
            extra_env: self.extra_env,
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum AgentWorkspaceEvent {
    Bound(SessionId),
    BrainsChanged(SessionId),
    Unbound(SessionId),
}

/// Binding of every live terminal pane, keyed by its session id.
#[derive(Default)]
pub struct AgentWorkspaceModel {
    bindings: HashMap<SessionId, PaneBinding>,
}

impl AgentWorkspaceModel {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn bind(&mut self, id: SessionId, binding: PaneBinding, ctx: &mut ModelContext<Self>) {
        self.bindings.insert(id, binding);
        ctx.emit(AgentWorkspaceEvent::Bound(id));
    }

    /// Binds `spec`, filling unset brains from the settings defaults.
    pub fn bind_spec(
        &mut self,
        id: SessionId,
        spec: PaneWorkspaceSpec,
        ctx: &mut ModelContext<Self>,
    ) {
        let binding = spec.into_binding(&default_binding(ctx).brains);
        self.bind(id, binding, ctx);
    }

    pub fn binding(&self, id: SessionId) -> Option<&PaneBinding> {
        self.bindings.get(&id)
    }

    /// Returns the pane's binding, binding the settings defaults first when it has none.
    pub fn binding_or_default(
        &mut self,
        id: SessionId,
        ctx: &mut ModelContext<Self>,
    ) -> PaneBinding {
        if let Some(binding) = self.bindings.get(&id) {
            return binding.clone();
        }
        let binding = default_binding(ctx);
        self.bind(id, binding.clone(), ctx);
        binding
    }

    pub fn set_brains(
        &mut self,
        id: SessionId,
        brains: Vec<BrainName>,
        ctx: &mut ModelContext<Self>,
    ) {
        let Some(binding) = self.bindings.get_mut(&id) else {
            return;
        };
        if binding.brains != brains {
            binding.brains = brains;
            ctx.emit(AgentWorkspaceEvent::BrainsChanged(id));
        }
    }

    pub fn unbind(&mut self, id: SessionId, ctx: &mut ModelContext<Self>) {
        if self.bindings.remove(&id).is_some() {
            ctx.emit(AgentWorkspaceEvent::Unbound(id));
        }
    }

    pub fn sessions_using_account(&self, account: &AccountName) -> usize {
        self.bindings
            .values()
            .filter(|binding| binding.account.as_ref() == Some(account))
            .count()
    }

    pub fn sessions_using_brain(&self, brain: &BrainName) -> usize {
        self.bindings
            .values()
            .filter(|binding| binding.brains.contains(brain))
            .count()
    }

    pub fn iter(&self) -> impl Iterator<Item = (&SessionId, &PaneBinding)> {
        self.bindings.iter()
    }
}

impl Entity for AgentWorkspaceModel {
    type Event = AgentWorkspaceEvent;
}

impl SingletonEntity for AgentWorkspaceModel {}

/// Binding for a pane opened without launch intent (Terminal tabs, splits, restored panes).
pub fn default_binding(ctx: &AppContext) -> PaneBinding {
    if !ctx.has_singleton_model::<AgentWorkspaceSettings>() {
        return PaneBinding::default();
    }
    let settings = AgentWorkspaceSettings::as_ref(ctx);
    PaneBinding {
        account: parse_default_account(settings.default_account.value()),
        agent: None,
        brains: parse_brain_list(settings.default_brains.value()),
        extra_env: BTreeMap::new(),
    }
}

/// Registers the launch intent of a new pane and returns the extra environment its session must
/// start with. Without the feature (or the model) the spec is ignored.
pub fn bind_pane_spec(
    pane_uuid: &[u8],
    spec: Option<PaneWorkspaceSpec>,
    ctx: &mut AppContext,
) -> HashMap<OsString, OsString> {
    let Some(spec) = spec else {
        return HashMap::new();
    };
    if !super::is_enabled() || !ctx.has_singleton_model::<AgentWorkspaceModel>() {
        return HashMap::new();
    }
    let Some(id) = SessionId::from_pane_uuid(pane_uuid) else {
        return HashMap::new();
    };
    let extra_env = spec
        .extra_env
        .iter()
        .map(|(key, value)| (OsString::from(key), OsString::from(value)))
        .collect();
    AgentWorkspaceModel::handle(ctx).update(ctx, |model, ctx| model.bind_spec(id, spec, ctx));
    extra_env
}

#[cfg(test)]
#[path = "mod_tests.rs"]
mod tests;
