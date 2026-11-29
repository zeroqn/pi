use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::sync::Arc;

use pi_providers::{Model, ModelTier, ThinkingConfig, TokenUsage};
use pi_storage::StateDir;
use pi_storage::sessions::{SessionClaim, StoredMode};

use crate::{AppSession, OpenSession};

use super::mode::{Mode, PlanState};

pub(crate) struct SessionState {
    /// Shared with the writer thread, so a checkpoint is just a refcount bump.
    pub session: Arc<AppSession>,
    /// The right to write [`Self::session`]. Every queued snapshot carries a
    /// clone, so swapping this out frees the old session once its last
    /// snapshot lands.
    pub claim: SessionClaim,
    pub model: Model,
    /// The client's own roles for models, spec to tier: what the picker's
    /// shortcut keys assign. It lives here and not on [`Model`] because a role
    /// is the client's policy, not something the host reports —
    /// `get_available_models` carries no roles — and because the client has no
    /// tier store yet, an assignment lasts as long as this tab does.
    pub tier_assignments: BTreeMap<String, ModelTier>,
    pub token_usage: TokenUsage,
    /// What the session has billed so far: the sum of the per-model rows the
    /// host priced. Kept running, because re-deriving it from the counters
    /// would re-price history at today's rates.
    pub cost: Option<f64>,
    /// Sum of the list-price figures recorded for this session: the total
    /// restored from the session file plus every subsidised turn since. `None`
    /// until such a turn lands.
    pub subsidised_list_cost: Option<f64>,
    pub context_size: u32,
    pub mode: Mode,
    pub plan: PlanState,
    pub warnings: Vec<String>,
    pub thinking: ThinkingConfig,
    pub pending_thinking: Option<ThinkingConfig>,
    pub workflow: bool,
    /// The `pi --mode rpc` session file this tab mirrors, as the host's `get_state` reported it.
    ///
    /// Kept here rather than read from the driver every frame so that it reaches the session file
    /// through [`App::build_meta`](#) like every other mirrored field, and so a resumed tab knows which
    /// pi session `switch_session` has to open before its first prompt. `None` for a session whose host
    /// file pi has not created, and for one written before the field existed.
    pub host_session: Option<String>,
}

const PLAN_FILE_MISSING_WARNING: &str = "Plan file was deleted \u{2014} started a new plan";

/// The badge and the request both read the same gate, so neither can
/// advertise a level this model lacks. `pending` is what the user asked for
/// while the model cannot honour it yet, which is all the model change has to
/// restore.
fn clamp(
    thinking: ThinkingConfig,
    model: &Model,
) -> (ThinkingConfig, Option<ThinkingConfig>) {
    (
        thinking.clamped(model),
        (thinking.is_enabled() && !model.supports_thinking()).then_some(thinking),
    )
}

impl SessionState {
    /// The caller already resolved this model against the catalogue. Deciding
    /// again here is exactly how the app and the agent used to drift apart, so
    /// this adopts what it is handed and stays the only writer of
    /// `session.model`. Drawn, sent and stored then agree for free.
    pub fn from_session(open: OpenSession, model: &Model, storage: &StateDir) -> Self {
        let OpenSession { mut session, claim } = open;
        session.set_model(model.spec());
        let model = model.clone();

        let mode = match session.meta.mode {
            Some(StoredMode::Plan) => Mode::Plan,
            _ => Mode::Build,
        };

        let mut warnings = Vec::new();

        let mut plan = match &session.meta.plan_path {
            Some(p) if Path::new(p).exists() => {
                if session.meta.plan_written {
                    PlanState::Ready(PathBuf::from(p))
                } else {
                    PlanState::Drafting(PathBuf::from(p))
                }
            }
            Some(_) => {
                warnings.push(PLAN_FILE_MISSING_WARNING.into());
                PlanState::None
            }
            None => PlanState::None,
        };

        if mode == Mode::Plan {
            plan.allocate_path(storage);
        }

        // Saved model may differ from the live one (updated, removed, etc), so
        // reconcile before anyone reads the toggles or prices history with them.
        let stored_thinking = session
            .meta
            .thinking
            .map(ThinkingConfig::from)
            .unwrap_or_default();
        let (thinking, pending_thinking) = clamp(stored_thinking, &model);
        let token_usage = session.token_usage;
        // The host priced every turn it sent, so the bill is the sum of what it recorded, never a re-price
        // of the counters under today's rates. A session with no per-model rows falls back to the one price
        // the totals carry.
        let cost = session
            .usage_by_model()
            .values()
            .filter_map(|usage| usage.cost)
            .reduce(|total, cost| total + cost)
            .or(token_usage.cost);
        // Unlike `cost` there is nothing to settle: the list price was
        // recorded per turn and never moves, so resuming just adds the rows
        // back up.
        let subsidised_list_cost = session
            .usage_by_model()
            .values()
            .filter_map(|usage| usage.subsidised_list_cost)
            .reduce(|total, cost| total + cost);
        let context_size = session.meta.context_size;
        let host_session = session.meta.host_session.clone();

        Self {
            thinking,
            pending_thinking,
            workflow: session.meta.workflow,
            session: Arc::new(session),
            claim,
            model,
            tier_assignments: BTreeMap::new(),
            token_usage,
            cost,
            subsidised_list_cost,
            context_size,
            mode,
            plan,
            warnings,
            host_session,
        }
    }

    pub fn session_mut(&mut self) -> &mut AppSession {
        Arc::make_mut(&mut self.session)
    }

    pub fn thinking_intent(&self) -> ThinkingConfig {
        self.pending_thinking.unwrap_or(self.thinking)
    }

    pub fn update_model(&mut self, model: &Model) {
        (self.thinking, self.pending_thinking) = clamp(self.thinking_intent(), model);
        self.session_mut().set_model(model.spec());
        self.model = model.clone();
    }
}

impl From<Mode> for StoredMode {
    fn from(mode: Mode) -> Self {
        match mode {
            Mode::Build => StoredMode::Build,
            Mode::Plan => StoredMode::Plan,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::components::test_model;
    use pi_providers::ThinkingSupport;
    use pi_storage::sessions::{Effort, SessionClaim, SessionError, SessionLog, StoredThinking};
    use test_case::test_case;

    const RECORDED_COST: f64 = 0.42;
    /// What a subsidised turn would have billed; the turn itself billed `$0`.
    const RECORDED_LIST_COST: f64 = 1.75;
    const UNRESOLVABLE_MODEL: &str = "a-model-no-table-has-ever-heard-of";
    const THINKING_NOT_SILENCED: &str =
        "a model that cannot reason must not show, or send, a level it does not have";
    const THINKING_NOT_RESTORED: &str =
        "the level the user asked for must come back when a model that reasons is picked again";
    const USAGE_REATTRIBUTED: &str =
        "usage earned under another model must stay keyed to it, not move onto the adopted one";
    const CURSOR_VOIDED_FOR_NOTHING: &str =
        "adopting the model the session already runs on changes no header, so the cursor must live";
    const OLD_SPEC_STAYS_ON_DISK: &str = "the model lives in the header record, which only a rewrite touches, so adopting a new one must void the append cursor";
    const APPEND_FAILED: &str = "append failed for an unrelated reason";

    fn resumed(session: AppSession, model: &Model) -> SessionState {
        let tmp = tempfile::tempdir().unwrap();
        let storage = StateDir::from_path(tmp.path().to_path_buf());
        SessionState::from_session(OpenSession::claimed(session, &storage), model, &storage)
    }

    fn make_plan_session(mode: Option<StoredMode>, plan_path: Option<String>) -> AppSession {
        let mut session = AppSession::new("test-model", "/tmp");
        session.meta.mode = mode;
        session.meta.plan_path = plan_path;
        session
    }

    /// A resumed session opens on the bill its rows recorded, not on its counters re-priced with whatever
    /// model is selected now. The model that recorded this one prices to nothing, so only the recorded cost
    /// can answer.
    #[test]
    fn resumed_session_opens_on_the_cost_its_turns_recorded() {
        let mut session = AppSession::new("test-model", "/tmp");
        session.add_model_usage(
            UNRESOLVABLE_MODEL,
            pi_storage::sessions::StoredTokenUsage {
                input: 1_000,
                cost: Some(RECORDED_COST),
                ..Default::default()
            },
        );
        assert_eq!(resumed(session, &test_model()).cost, Some(RECORDED_COST));
    }

    /// The list price is written per model and never re-derived, so a resumed subsidised session has to add
    /// the stored rows back up. Dropping it left the status bar on a bare `$0.000` until the next turn.
    #[test]
    fn resumed_session_restores_the_recorded_list_price() {
        let mut session = AppSession::new("test-model", "/tmp");
        session.add_model_usage(
            UNRESOLVABLE_MODEL,
            pi_storage::sessions::StoredTokenUsage {
                cost: Some(0.0),
                subsidised_list_cost: Some(RECORDED_LIST_COST),
                ..Default::default()
            },
        );
        assert_eq!(
            resumed(session, &test_model()).subsidised_list_cost,
            Some(RECORDED_LIST_COST)
        );
    }

    /// Nothing subsidised ever ran, so there is no reference figure to show and the status bar must not
    /// invent one.
    #[test]
    fn resumed_metered_session_has_no_list_price() {
        let mut session = AppSession::new("test-model", "/tmp");
        session.add_model_usage(
            UNRESOLVABLE_MODEL,
            pi_storage::sessions::StoredTokenUsage {
                cost: Some(RECORDED_COST),
                ..Default::default()
            },
        );
        assert_eq!(resumed(session, &test_model()).subsidised_list_cost, None);
    }

    #[test]
    fn plan_mode_without_path_allocates_path() {
        let tmp = tempfile::tempdir().unwrap();
        let storage = StateDir::from_path(tmp.path().to_path_buf());
        let session = make_plan_session(Some(StoredMode::Plan), None);
        let state = SessionState::from_session(
            OpenSession::claimed(session, &storage),
            &test_model(),
            &storage,
        );
        assert_eq!(state.mode, Mode::Plan);
        assert!(state.plan.path().is_some(), "plan path should be allocated");
    }

    #[test]
    fn plan_mode_with_missing_file_allocates_new_path_and_warns() {
        let tmp = tempfile::tempdir().unwrap();
        let storage = StateDir::from_path(tmp.path().to_path_buf());
        let session =
            make_plan_session(Some(StoredMode::Plan), Some("/nonexistent/plan.md".into()));
        let state = SessionState::from_session(
            OpenSession::claimed(session, &storage),
            &test_model(),
            &storage,
        );
        assert_eq!(state.mode, Mode::Plan);
        let path = state.plan.path().expect("plan path should be allocated");
        assert_ne!(path, Path::new("/nonexistent/plan.md"));
        assert_eq!(state.warnings.len(), 1);
        assert_eq!(state.warnings[0], PLAN_FILE_MISSING_WARNING);
    }

    #[test]
    fn plan_mode_with_existing_file_preserves_path() {
        let tmp = tempfile::tempdir().unwrap();
        let storage = StateDir::from_path(tmp.path().to_path_buf());
        let plan_file = tmp.path().join("existing-plan.md");
        std::fs::write(&plan_file, "# Plan").unwrap();
        let session = make_plan_session(
            Some(StoredMode::Plan),
            Some(plan_file.to_string_lossy().into_owned()),
        );
        let state = SessionState::from_session(
            OpenSession::claimed(session, &storage),
            &test_model(),
            &storage,
        );
        assert_eq!(state.mode, Mode::Plan);
        assert_eq!(state.plan.path(), Some(plan_file.as_path()));
    }

    #[test]
    fn from_session_adopts_the_model_it_is_given() {
        let tmp = tempfile::tempdir().unwrap();
        let storage = StateDir::from_path(tmp.path().to_path_buf());
        let resolved = test_model();
        let mut session = make_plan_session(Some(StoredMode::Build), None);
        session.model = "openai/gpt-5".into();

        let state = SessionState::from_session(
            OpenSession::claimed(session, &storage),
            &resolved,
            &storage,
        );

        assert_eq!(state.model.spec(), resolved.spec());
        assert_eq!(state.session.model, resolved.spec());
    }

    #[test]
    fn build_mode_does_not_allocate_path() {
        let tmp = tempfile::tempdir().unwrap();
        let storage = StateDir::from_path(tmp.path().to_path_buf());
        let session = make_plan_session(Some(StoredMode::Build), None);
        let state = SessionState::from_session(
            OpenSession::claimed(session, &storage),
            &test_model(),
            &storage,
        );
        assert_eq!(state.mode, Mode::Build);
        assert!(state.plan.path().is_none());
    }

    /// pi's wire says only whether a model reasons, so a pick of one that does not silences the level
    /// instead of sending it — and keeps the wish, so picking a reasoning model again restores it.
    #[test]
    fn update_model_clamps_thinking_to_the_new_models_support() {
        let mut state = resumed(AppSession::new("test-model", "/tmp"), &test_model());
        let high = ThinkingConfig::Effort(Effort::High);
        state.thinking = high;
        state.pending_thinking = None;

        let mut silent = test_model();
        silent.reasoning = false;
        state.update_model(&silent);

        assert_eq!(state.thinking, ThinkingConfig::Off, "{THINKING_NOT_SILENCED}");
        assert_eq!(state.pending_thinking, Some(high));

        state.update_model(&test_model());
        assert_eq!(state.thinking, high, "{THINKING_NOT_RESTORED}");
    }

    /// Resume no longer re-derives the model, so the stored toggle meets whatever the caller resolved with.
    /// A model that cannot think has to silence the toggle, one that can has to keep it.
    #[test_case(StoredThinking::Adaptive, ThinkingSupport::No => ThinkingConfig::Off ; "unsupported_silences_adaptive")]
    #[test_case(StoredThinking::Effort { level: Effort::High }, ThinkingSupport::No => ThinkingConfig::Off ; "unsupported_silences_effort")]
    #[test_case(StoredThinking::Adaptive, ThinkingSupport::Yes => ThinkingConfig::Adaptive ; "supported_preserves_adaptive")]
    #[test_case(StoredThinking::Effort { level: Effort::High }, ThinkingSupport::Yes => ThinkingConfig::Effort(Effort::High) ; "supported_preserves_effort")]
    fn resume_clamps_stored_thinking_to_the_adopted_model(
        stored: StoredThinking,
        support: ThinkingSupport,
    ) -> ThinkingConfig {
        let mut session = AppSession::new("test-model", "/tmp");
        session.meta.thinking = Some(stored);
        let model = Model {
            reasoning: matches!(support, ThinkingSupport::Yes),
            ..test_model()
        };

        resumed(session, &model).thinking
    }

    /// Adoption overwrites `session.model`, so the per-model breakdown is the only record left of who earned
    /// what. Resuming onto a different model leaves that history where it stands instead of re-keying it.
    #[test]
    fn adopting_a_model_leaves_recorded_usage_with_the_model_that_earned_it() {
        let mut session = AppSession::new("test-model", "/tmp");
        session.add_model_usage(
            UNRESOLVABLE_MODEL,
            pi_storage::sessions::StoredTokenUsage {
                input: 1_000,
                cost: Some(RECORDED_COST),
                ..Default::default()
            },
        );

        let state = resumed(session, &test_model());

        let by_model = state.session.usage_by_model();
        assert!(
            by_model.len() == 1 && by_model.contains_key(UNRESOLVABLE_MODEL),
            "{USAGE_REATTRIBUTED}"
        );
    }

    /// The writer only starts the file over when the log reports divergence, so a quiet `set_model` would
    /// leave the old spec in the header and the next start would resume on it. The other direction costs as
    /// well, since voiding the cursor for an unchanged spec buys a rewrite on every resume.
    #[test_case(false ; "same_model_keeps_the_append_cursor")]
    #[test_case(true ; "new_model_voids_the_append_cursor")]
    fn adopting_a_model_rewrites_the_header_only_when_the_spec_moves(adopt_other: bool) {
        let tmp = tempfile::tempdir().unwrap();
        let storage = StateDir::from_path(tmp.path().to_path_buf());
        let mut model = test_model();
        let session = AppSession::new(&model.spec(), "/tmp");
        let claim = SessionClaim::acquire_in(session.id, tmp.path()).unwrap();
        let mut log = SessionLog::rewrite(tmp.path(), &claim, &session).unwrap();
        if adopt_other {
            model.id = UNRESOLVABLE_MODEL.into();
        }

        let state = SessionState::from_session(
            OpenSession {
                session,
                claim: claim.clone(),
            },
            &model,
            &storage,
        );

        match log.append(&claim, &state.session) {
            Ok(()) => assert!(!adopt_other, "{OLD_SPEC_STAYS_ON_DISK}"),
            Err(SessionError::LogDiverged { .. }) => {
                assert!(adopt_other, "{CURSOR_VOIDED_FOR_NOTHING}")
            }
            Err(e) => panic!("{APPEND_FAILED}: {e}"),
        }
    }
}
