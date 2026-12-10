use std::collections::{BTreeMap, BTreeSet};
use std::sync::Arc;

use arc_swap::{ArcSwap, ArcSwapOption};
use crossterm::event::{KeyCode, KeyEvent};
use ratatui::Frame;
use ratatui::layout::{Position, Rect};

use pi_config::ModelPolicy;
use pi_providers::Model;
use pi_providers::ModelList;
use pi_providers::ModelTier;
use pi_storage::model::with_recent;

use crate::components::Overlay;
use crate::components::list_picker::{ListPicker, PickerAction, PickerItem};
use crate::repaint::{Cadence, Dirty, Watch};

const RECENT_SECTION: &str = "Recent";
const FREE_LABEL: &str = "Free";
const PRICE_SEPARATOR: &str = " · ";
const PRICE_WIDTH: usize = 7;
const LOADING_NOTICE: &str = "loading models...";
const CURRENT_MARK: &str = "● ";
const FOOTER: &[(&str, &str)] = &[
    ("Enter", "select"),
    ("!", "strong"),
    ("@", "medium"),
    ("#", "weak"),
    ("$", "compaction"),
    ("%", "fold"),
    ("*", "fold all"),
];
const FOLD_KEY: KeyCode = KeyCode::Char('%');
const FOLD_ALL_KEY: KeyCode = KeyCode::Char('*');

fn tier_for_shortcut(key: KeyEvent) -> Option<ModelTier> {
    // Shift+digit arrives as the character it types, with the SHIFT bit
    // already folded into it by key normalization.
    let digit = match key.code {
        KeyCode::Char('!' | '¡') => '1',       // US, ES
        KeyCode::Char('@' | '"' | '™') => '2', // US, UK/DE
        KeyCode::Char('#' | '§' | '£') => '3', // US, DE, UK
        KeyCode::Char('$' | '€' | '¤') => '4', // US, EU, Nordic
        _ => return None,
    };
    match digit {
        '1' => Some(ModelTier::Strong),
        '2' => Some(ModelTier::Medium),
        '3' => Some(ModelTier::Weak),
        '4' => Some(ModelTier::Compaction),
        _ => None,
    }
}

/// A provider's one row, which its models hide behind while it is folded. It
/// says how many it has.
fn provider_row(slug: String, display: String, count: usize) -> ModelEntry {
    let plural = if count == 1 { "model" } else { "models" };
    ModelEntry {
        spec: slug.clone(),
        id: display.clone(),
        provider: slug,
        provider_display: display,
        suffix: None,
        detail: format!("{count} {plural}"),
        tier: None,
        free: false,
        is_provider: true,
        hidden: false,
    }
}

pub enum ModelPickerAction {
    Consumed,
    Select(String),
    AssignTier(String, ModelTier),
    UnassignTier(String, ModelTier),
    /// The unfolded set changed. The picker has no state dir, so the caller
    /// saves [`ModelPicker::expanded_providers`].
    Folded,
    Close,
}

struct ModelEntry {
    /// The qualified spec, or the bare slug on a provider row.
    spec: String,
    id: String,
    provider: String,
    provider_display: String,
    suffix: Option<String>,
    detail: String,
    /// The client's own role for this model, read from the tab's assignments.
    /// `None` on a provider row, which is not a model, and on a model no
    /// shortcut has given a role to.
    tier: Option<ModelTier>,
    free: bool,
    is_provider: bool,
    /// A model of a folded provider, listed only while searching.
    hidden: bool,
}

impl ModelEntry {
    fn is_recent(&self) -> bool {
        self.provider_display == RECENT_SECTION
    }
}

impl PickerItem for ModelEntry {
    fn label(&self) -> &str {
        &self.id
    }

    fn suffix(&self) -> Option<&str> {
        self.suffix.as_deref()
    }

    fn detail(&self) -> Option<&str> {
        Some(&self.detail)
    }

    fn section(&self) -> Option<&str> {
        Some(self.provider_display.as_str())
    }

    fn is_section_row(&self) -> bool {
        self.is_provider
    }

    fn is_hidden(&self) -> bool {
        self.hidden
    }
}

/// The recent models and the unfolded providers, one copy for every tab's
/// picker. A new tab opens without reading them from disk, and lists what
/// another tab changed.
#[derive(Default)]
pub struct PickerMemory {
    recents: ArcSwap<Vec<String>>,
    /// Providers listed with their models. Every other one is folded.
    expanded: ArcSwap<BTreeSet<String>>,
}

impl PickerMemory {
    pub fn new(recents: Vec<String>, expanded: BTreeSet<String>) -> Self {
        Self {
            recents: ArcSwap::from_pointee(recents),
            expanded: ArcSwap::from_pointee(expanded),
        }
    }

    pub fn record_recent(&self, spec: &str, policy: &ModelPolicy) {
        if policy.allows(spec) {
            self.recents
                .store(Arc::new(with_recent(&self.recents.load(), spec)));
        }
    }
}

pub struct ModelPicker {
    picker: ListPicker<ModelEntry>,
    models: Arc<ArcSwapOption<ModelList>>,
    available: Watch<ModelList>,
    memory: Arc<PickerMemory>,
    current_spec: String,
    needs_rebuild: bool,
    /// Entry to restore on refresh: `(was_recent, spec)`. Seeded from the
    /// preselection at open so it survives the background list arriving, and
    /// moved by user navigation.
    anchor: Option<(bool, String)>,
}

impl ModelPicker {
    pub fn new(models: Arc<ArcSwapOption<ModelList>>) -> Self {
        Self {
            picker: ListPicker::new().with_footer(FOOTER),
            models,
            available: Watch::default(),
            memory: Arc::default(),
            current_spec: String::new(),
            needs_rebuild: false,
            anchor: None,
        }
    }

    pub fn sharing(mut self, memory: Arc<PickerMemory>) -> Self {
        self.memory = memory;
        self
    }

    pub fn expanded_providers(&self) -> Arc<BTreeSet<String>> {
        self.memory.expanded.load_full()
    }

    #[cfg(test)]
    pub fn set_recents(&mut self, recents: Vec<String>) {
        self.memory.recents.store(Arc::new(recents));
        self.needs_rebuild = true;
    }

    /// `tiers` is the tab's own spec-to-role map: a row shows the role its
    /// model holds there, and pi reports none.
    pub fn open(&mut self, current_spec: &str, tiers: &BTreeMap<String, ModelTier>) {
        self.current_spec = current_spec.to_owned();
        self.anchor = None;
        self.needs_rebuild = false;
        let _ = self.available.poll(self.models.load_full());
        let entries = self.load_entries(tiers);
        self.picker.open(entries);
        self.show_loading();
        if self.preselect_current_model() {
            self.anchor = self.selected_anchor();
        }
    }

    /// The host's answer to `get_available_models` lands in a shared slot the
    /// driver fills, and that wakes nothing. An open picker has to notice on
    /// its own, so `App::tick` polls this instead of [`Self::view`] reading the
    /// slot mid render.
    pub fn refresh(&mut self, tiers: &BTreeMap<String, ModelTier>) -> Dirty {
        if !self.picker.is_open() {
            return Dirty::NO;
        }
        let arrived = self.available.poll(self.models.load_full());
        if arrived == Dirty::NO && !self.needs_rebuild {
            return Dirty::NO;
        }
        self.needs_rebuild = false;
        let entries = self.load_entries(tiers);
        self.picker.replace_items(entries);
        self.show_loading();
        if let Some((was_recent, spec)) = &self.anchor {
            self.picker
                .select_item_by(|e| e.spec == *spec && e.is_recent() == *was_recent);
        } else {
            self.preselect_current_model();
        }
        Dirty::YES
    }

    /// A host that has not answered `get_available_models` yet leaves a short
    /// list that looks final without this.
    fn show_loading(&mut self) {
        let loading = self.available.get().is_none();
        self.picker
            .set_notice(loading.then(|| LOADING_NOTICE.to_string()));
    }

    fn load_entries(&self, tiers: &BTreeMap<String, ModelTier>) -> Vec<ModelEntry> {
        let list = self.available.get();
        // `get_available_models` is the whole answer, so a recent the list does
        // not carry is a model the host no longer offers. A picker that has not
        // heard from the host yet knows nothing, and keeps every recent: they
        // are all there is to show.
        let retired = |spec: &String| list.is_some_and(|l| l.find(spec).is_none());
        let mut entries = Vec::new();
        for spec in self.memory.recents.load().iter() {
            if retired(spec) {
                continue;
            }
            entries.extend(recent_entry(spec, list, tiers));
        }
        // Keyed by display name, then slug: the order the providers list in.
        let mut groups: BTreeMap<(String, String), Vec<ModelEntry>> = BTreeMap::new();
        for model in list.iter().flat_map(|l| &l.models) {
            let entry = model_entry(model, tiers);
            let key = (entry.provider_display.clone(), entry.provider.clone());
            groups.entry(key).or_default().push(entry);
        }
        let expanded = self.memory.expanded.load();
        for ((display, slug), mut models) in groups {
            let hidden = !expanded.contains(&slug);
            entries.push(provider_row(slug, display, models.len()));
            models.sort_by(|a, b| b.free.cmp(&a.free).then_with(|| a.id.cmp(&b.id)));
            entries.extend(
                models
                    .into_iter()
                    .map(|model| ModelEntry { hidden, ..model }),
            );
        }
        for entry in &mut entries {
            if entry.spec == self.current_spec {
                entry.id.insert_str(0, CURRENT_MARK);
            }
        }
        entries
    }

    fn preselect_current_model(&mut self) -> bool {
        if self
            .picker
            .select_item_by(|e| e.spec == self.current_spec && !e.is_recent())
            || self.picker.select_item_by(|e| e.spec == self.current_spec)
        {
            return true;
        }
        // The top row might be a folded provider, and Enter there unfolds it
        // instead of picking a model.
        self.picker.select_item_by(|e| !e.is_provider);
        false
    }

    pub fn is_open(&self) -> bool {
        self.picker.is_open()
    }

    pub fn close(&mut self) {
        self.picker.close();
    }

    pub fn contains(&self, pos: Position) -> bool {
        self.picker.contains(pos)
    }

    pub fn scroll(&mut self, delta: i32) {
        self.picker.scroll(delta);
    }

    fn selected_anchor(&self) -> Option<(bool, String)> {
        self.picker
            .selected_item()
            .map(|e| (e.is_recent(), e.spec.clone()))
    }

    fn track_anchor<T>(&mut self, f: impl FnOnce(&mut Self) -> T) -> T {
        let before = self.picker.selected_index();
        let result = f(self);
        if let (Some(before), Some(after)) = (before, self.picker.selected_index())
            && before != after
        {
            self.anchor = self.selected_anchor();
        }
        result
    }

    pub fn handle_paste(&mut self, text: &str) {
        self.track_anchor(|p| p.picker.handle_paste(text));
    }

    pub fn handle_key(&mut self, key: KeyEvent) -> ModelPickerAction {
        self.track_anchor(|p| p.handle_key_inner(key))
    }

    fn toggle_fold(&mut self, slug: String) -> ModelPickerAction {
        let mut expanded = BTreeSet::clone(&self.memory.expanded.load());
        if !expanded.remove(&slug) {
            expanded.insert(slug.clone());
        }
        self.memory.expanded.store(Arc::new(expanded));
        // Following the provider row keeps the cursor on it, so the next press
        // undoes this one.
        self.anchor = Some((false, slug));
        self.needs_rebuild = true;
        ModelPickerAction::Folded
    }

    fn toggle_all_folds(&mut self) -> ModelPickerAction {
        let expanded = if self.memory.expanded.load().is_empty() {
            self.available
                .get()
                .iter()
                .flat_map(|l| &l.models)
                .map(|model| model.provider.clone())
                .collect()
        } else {
            BTreeSet::new()
        };
        self.memory.expanded.store(Arc::new(expanded));
        if let Some(entry) = self.picker.selected_item().filter(|e| !e.is_recent()) {
            self.anchor = Some((false, entry.provider.clone()));
        }
        self.needs_rebuild = true;
        ModelPickerAction::Folded
    }

    fn handle_key_inner(&mut self, key: KeyEvent) -> ModelPickerAction {
        if key.code == FOLD_ALL_KEY {
            return self.toggle_all_folds();
        }
        let selected = self.picker.selected_item();
        // Enter on a provider row would hand back a bare slug as the model.
        if key.code == FOLD_KEY
            || (key.code == KeyCode::Enter && selected.is_some_and(|e| e.is_provider))
        {
            // Swallowed even on an empty list, so `%` never ends up typed
            // into the search.
            let Some(entry) = selected else {
                return ModelPickerAction::Consumed;
            };
            return self.toggle_fold(entry.provider.clone());
        }
        if let Some(tier) = tier_for_shortcut(key)
            && let Some(entry) = self.picker.selected_item()
        {
            if entry.is_provider {
                return ModelPickerAction::Consumed;
            }
            let spec = entry.spec.clone();
            self.needs_rebuild = true;
            if entry.tier == Some(tier) {
                ModelPickerAction::UnassignTier(spec, tier)
            } else {
                ModelPickerAction::AssignTier(spec, tier)
            }
        } else {
            match self.picker.handle_key(key) {
                PickerAction::Consumed => ModelPickerAction::Consumed,
                PickerAction::Select(entry) => ModelPickerAction::Select(entry.spec),
                PickerAction::Close => ModelPickerAction::Close,
                PickerAction::Toggle => ModelPickerAction::Consumed,
                // This list asks for no text: the two prompt actions belong to a picker that does.
                PickerAction::Submit(_) | PickerAction::CancelPrompt => ModelPickerAction::Consumed,
            }
        }
    }

    pub fn view(&mut self, frame: &mut Frame, area: Rect) -> (Rect, Option<Position>) {
        self.picker.view(frame, area)
    }
}

impl Overlay for ModelPicker {
    fn is_open(&self) -> bool {
        self.is_open()
    }

    fn close(&mut self) {
        self.close()
    }

    fn cadence(&self) -> Cadence {
        self.picker.cadence()
    }
}

fn format_pricing(model: &Model) -> Option<String> {
    let pricing = &model.pricing;
    (!pricing.is_zero()).then(|| {
        format!(
            "{:>PRICE_WIDTH$}/{:<PRICE_WIDTH$}",
            format!("${:.2}", pricing.input),
            format!("${:.2}", pricing.output),
        )
    })
}

/// The row's second line: the client's role for the model and what it charges.
/// pi's `get_available_models` carries no roles, so the role is the tab's own
/// assignment for the spec and goes unmentioned while there is none; the price
/// is the one the host reports for it.
fn model_detail(model: &Model, tier: Option<ModelTier>) -> String {
    let mut parts: Vec<String> = Vec::new();
    if model.is_free() {
        parts.push(FREE_LABEL.to_owned());
    }
    if let Some(tier) = tier {
        parts.push(tier.to_string());
    }
    if let Some(price) = format_pricing(model) {
        parts.push(price);
    }
    parts.join(PRICE_SEPARATOR)
}

/// One model of the list, as the row that offers it.
fn model_entry(model: &Model, tiers: &BTreeMap<String, ModelTier>) -> ModelEntry {
    let tier = tiers.get(&model.spec()).copied();
    ModelEntry {
        spec: model.spec(),
        id: model.id.clone(),
        provider: model.provider.clone(),
        provider_display: model.provider_display_name(),
        suffix: None,
        detail: model_detail(model, tier),
        tier,
        free: model.is_free(),
        is_provider: false,
        hidden: false,
    }
}

/// A recent's row, in the Recent section. Before the list arrives no [`Model`]
/// stands behind the spec, and `provider/id` is still the whole row: the spec is
/// what picking it hands back, and only the detail line goes missing.
fn recent_entry(
    spec: &str,
    list: Option<&ModelList>,
    tiers: &BTreeMap<String, ModelTier>,
) -> Option<ModelEntry> {
    let mut entry = match list.and_then(|l| l.find(spec)) {
        Some(model) => model_entry(model, tiers),
        None => {
            let (provider, id) = Model::split_spec(spec)?;
            ModelEntry {
                spec: spec.to_string(),
                id: id.to_string(),
                provider: provider.to_string(),
                provider_display: provider.to_string(),
                suffix: None,
                detail: String::new(),
                tier: None,
                free: false,
                is_provider: false,
                hidden: false,
            }
        }
    };
    entry.suffix = Some(std::mem::take(&mut entry.provider_display));
    entry.provider_display = RECENT_SECTION.to_string();
    Some(entry)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::components::keybindings::key as kb;
    use crate::components::{buffer_text, key};
    use crossterm::event::{KeyCode, KeyEvent};
    use pi_providers::ModelPricing;
    use ratatui::Terminal;
    use ratatui::backend::TestBackend;
    use test_case::test_case;

    const SAME_SIZED_LIST: &str = "a republished list of the same length is still a new list";
    const SWAPPED_SPEC: &str = "zai/glm-5";
    const RETIRED_SPEC: &str = "anthropic/claude-retired";
    const GLM_FILTER: &str = "glm";
    const PROVIDER: &str = "anthropic";
    const ZAI: &str = "zai";
    const SONNET_SPEC: &str = "anthropic/claude-sonnet-4-20250514";
    const OPUS_SPEC: &str = "anthropic/claude-opus-4-6-20260101";
    const FOLD_SPEC: &str = SONNET_SPEC;
    const KEPT_OPEN: &str = "the fold is not a choice, so the picker stays up";
    const SHARED_BY_TABS: &str = "every tab's picker lists the one set of recents and folds";
    const OX_SPEC: &str = "ollama/stealth/ox-alpha";
    const PAID_ID: &str = "vendor/paid-model";
    const PAID_PRICING: ModelPricing = ModelPricing {
        input: 3.0,
        output: 15.0,
        cache_read: 0.0,
        cache_write: 0.0,
    };
    const PAID_PRICE_LABEL: &str = "  $3.00/$15.00 ";

    /// No model in this tab holds a role: the picker draws rows without one.
    fn no_roles() -> BTreeMap<String, ModelTier> {
        BTreeMap::new()
    }

    /// One model as `get_available_models` reports it: priced, and holding no
    /// role, since the host reports none.
    fn model(spec: &str) -> Model {
        priced(spec, PAID_PRICING)
    }

    fn priced(spec: &str, pricing: ModelPricing) -> Model {
        let (provider, id) = Model::split_spec(spec).expect("a provider/model spec");
        Model {
            provider: provider.to_string(),
            id: id.to_string(),
            name: id.to_string(),
            api: None,
            context_window: 200_000,
            max_tokens: 8192,
            pricing,
            input: Vec::new(),
            reasoning: true,
            thinking_level_map: Default::default(),
        }
    }

    fn listed(models: Vec<Model>) -> Arc<ModelList> {
        Arc::new(ModelList { models })
    }

    fn loaded(specs: &[&str]) -> Arc<ModelList> {
        listed(specs.iter().map(|spec| model(spec)).collect())
    }

    /// A provider that republishes the same number of specs has still changed
    /// the list. Comparing lengths calls that no change, and the picker goes on
    /// offering models that are gone.
    #[test]
    fn a_same_sized_model_list_owes_a_frame() {
        let models = Arc::new(ArcSwapOption::empty());
        models.store(Some(loaded(&[SONNET_SPEC])));
        let mut p = unfolded(Arc::clone(&models));
        p.open("", &no_roles());
        assert_eq!(p.refresh(&no_roles()), Dirty::NO);

        models.store(Some(loaded(&[SWAPPED_SPEC])));
        assert_eq!(p.refresh(&no_roles()), Dirty::YES, "{SAME_SIZED_LIST}");
        assert_eq!(
            p.picker.selected_item().map(|e| e.spec.as_str()),
            Some(SWAPPED_SPEC),
            "{SAME_SIZED_LIST}"
        );
    }

    /// A picker with every test provider unfolded, for tests about which model
    /// the cursor lands on.
    fn unfolded(models: Arc<ArcSwapOption<ModelList>>) -> ModelPicker {
        let expanded = BTreeSet::from([PROVIDER.to_owned(), ZAI.to_owned()]);
        ModelPicker::new(models).sharing(Arc::new(PickerMemory::new(Vec::new(), expanded)))
    }

    fn rendered(p: &mut ModelPicker) -> String {
        let mut terminal = Terminal::new(TestBackend::new(80, 20)).unwrap();
        terminal.draw(|f| _ = p.view(f, f.area())).unwrap();
        buffer_text(terminal.backend().buffer())
    }

    /// A host that has not answered yet must not look like a finished, short
    /// list.
    #[test]
    fn loading_row_shows_until_the_host_answers() {
        let models = Arc::new(ArcSwapOption::empty());
        let mut p = ModelPicker::new(Arc::clone(&models));
        p.open("", &no_roles());
        assert!(rendered(&mut p).contains(LOADING_NOTICE));

        models.store(Some(loaded(&[SWAPPED_SPEC])));
        assert_eq!(p.refresh(&no_roles()), Dirty::YES);
        assert!(!rendered(&mut p).contains(LOADING_NOTICE));
    }

    fn test_models() -> Arc<ArcSwapOption<ModelList>> {
        Arc::new(ArcSwapOption::from(Some(loaded(&[
            SONNET_SPEC,
            OPUS_SPEC,
            SWAPPED_SPEC,
        ]))))
    }

    fn lists_models_of(p: &ModelPicker, slug: &str) -> bool {
        p.load_entries(&no_roles())
            .iter()
            .any(|e| !e.is_provider && !e.hidden && e.provider == slug)
    }

    fn select_provider(p: &mut ModelPicker, slug: &str) {
        assert!(
            p.picker
                .select_item_by(|e| e.is_provider && e.provider == slug)
        );
    }

    #[test]
    fn providers_open_folded_but_search_still_finds_their_models() {
        let mut p = ModelPicker::new(test_models());
        p.open("", &no_roles());
        assert!(!lists_models_of(&p, PROVIDER));
        assert!(!lists_models_of(&p, ZAI));

        p.handle_paste("glm");
        let action = p.handle_key(key(KeyCode::Enter));
        assert!(matches!(action, ModelPickerAction::Select(ref s) if s == SWAPPED_SPEC));
    }

    #[test_case(key(KeyCode::Char('%')) ; "the_fold_key")]
    #[test_case(key(KeyCode::Enter)     ; "enter")]
    fn a_provider_row_unfolds_and_folds_again(toggle: KeyEvent) {
        let mut p = ModelPicker::new(test_models());
        p.open("", &no_roles());
        select_provider(&mut p, PROVIDER);

        let action = p.handle_key(toggle);
        assert!(matches!(action, ModelPickerAction::Folded));
        assert!(p.is_open(), "{KEPT_OPEN}");
        assert_eq!(
            *p.expanded_providers(),
            BTreeSet::from([PROVIDER.to_owned()])
        );
        let _ = p.refresh(&no_roles());
        assert!(lists_models_of(&p, PROVIDER), "its models come out");
        assert!(!lists_models_of(&p, ZAI), "other providers are untouched");

        p.handle_key(toggle);
        assert!(
            p.expanded_providers().is_empty(),
            "the cursor stayed on the row"
        );
    }

    #[test]
    fn the_fold_key_on_a_model_folds_its_provider() {
        let mut p = unfolded(test_models());
        p.open(FOLD_SPEC, &no_roles());

        p.handle_key(key(KeyCode::Char('%')));
        assert_eq!(*p.expanded_providers(), BTreeSet::from([ZAI.to_owned()]));
        let _ = p.refresh(&no_roles());
        assert_eq!(
            p.picker.selected_item().map(|e| e.spec.as_str()),
            Some(PROVIDER),
            "the cursor follows the fold onto the provider row"
        );
    }

    #[test]
    fn the_fold_all_key_unfolds_everything_then_folds_it_back() {
        let mut p = ModelPicker::new(test_models());
        p.open("", &no_roles());

        assert!(matches!(
            p.handle_key(key(FOLD_ALL_KEY)),
            ModelPickerAction::Folded
        ));
        assert_eq!(
            *p.expanded_providers(),
            BTreeSet::from([PROVIDER.to_owned(), ZAI.to_owned()])
        );

        p.handle_key(key(FOLD_ALL_KEY));
        assert!(p.expanded_providers().is_empty());
    }

    fn pick_recent(p: &mut ModelPicker) {
        p.set_recents(vec![FOLD_SPEC.into()]);
    }

    fn unfold_provider(p: &mut ModelPicker) {
        p.open("", &no_roles());
        select_provider(p, PROVIDER);
        p.handle_key(key(FOLD_KEY));
    }

    fn lists_recent(p: &ModelPicker) -> bool {
        p.load_entries(&no_roles())
            .iter()
            .any(|e| e.is_recent() && e.spec == FOLD_SPEC)
    }

    fn lists_provider_models(p: &ModelPicker) -> bool {
        lists_models_of(p, PROVIDER)
    }

    #[test_case(pick_recent,     lists_recent          ; "a_pick")]
    #[test_case(unfold_provider, lists_provider_models ; "a_fold")]
    fn another_tab_lists_what_one_tab_changed(
        change: fn(&mut ModelPicker),
        lists_change: fn(&ModelPicker) -> bool,
    ) {
        let memory = Arc::<PickerMemory>::default();
        let mut first = ModelPicker::new(test_models()).sharing(Arc::clone(&memory));
        let mut second = ModelPicker::new(test_models()).sharing(memory);

        change(&mut first);
        second.open("", &no_roles());
        assert!(lists_change(&second), "{SHARED_BY_TABS}");
    }

    /// A provider that exposes no model has nothing to pick, and a row for it
    /// would only be noise.
    #[test]
    fn a_provider_with_no_models_has_no_row() {
        let mut p = ModelPicker::new(Arc::new(ArcSwapOption::from(Some(listed(Vec::new())))));
        p.open("", &no_roles());
        assert!(p.load_entries(&no_roles()).is_empty());
    }

    #[test]
    fn the_current_model_is_marked() {
        let mut p = ModelPicker::new(test_models());
        p.set_recents(vec![FOLD_SPEC.into()]);
        p.open(FOLD_SPEC, &no_roles());
        let marked: Vec<String> = p
            .load_entries(&no_roles())
            .into_iter()
            .filter(|e| e.id.starts_with(CURRENT_MARK))
            .map(|e| e.spec)
            .collect();
        assert_eq!(
            marked,
            [FOLD_SPEC, FOLD_SPEC],
            "its Recent copy and its own row"
        );
    }

    #[test_case(key(KeyCode::Esc)          ; "esc_closes")]
    #[test_case(kb::QUIT.to_key_event()    ; "ctrl_c_closes")]
    fn close_keys(cancel_key: KeyEvent) {
        let mut p = ModelPicker::new(test_models());
        p.open("", &no_roles());
        let action = p.handle_key(cancel_key);
        assert!(matches!(action, ModelPickerAction::Close));
        assert!(!p.is_open());
    }

    #[test]
    fn refresh_updates_items_and_preserves_search() {
        let models = Arc::new(ArcSwapOption::empty());
        models.store(Some(loaded(&[SONNET_SPEC])));
        let mut p = ModelPicker::new(models.clone());
        p.open("", &no_roles());

        p.handle_paste("opus");

        models.store(Some(loaded(&[SONNET_SPEC, OPUS_SPEC])));
        let _ = p.refresh(&no_roles());

        let action = p.handle_key(key(KeyCode::Enter));
        assert!(
            matches!(action, ModelPickerAction::Select(ref s) if s.contains("opus")),
            "after refresh, 'op' filter should match opus"
        );
    }

    #[test]
    fn open_preselects_current_model() {
        let mut p = unfolded(test_models());
        p.open(OPUS_SPEC, &no_roles());
        let action = p.handle_key(key(KeyCode::Enter));
        assert!(matches!(action, ModelPickerAction::Select(ref s) if s == OPUS_SPEC));
    }

    #[test]
    fn model_entry_names_the_model_and_its_provider() {
        let entry = model_entry(&model(SONNET_SPEC), &no_roles());
        assert_eq!(entry.spec, SONNET_SPEC);
        assert_eq!(entry.id, "claude-sonnet-4-20250514");
        assert_eq!(entry.provider, PROVIDER);
        assert_eq!(entry.provider_display, PROVIDER);
        assert!(!entry.detail.is_empty());
    }

    #[test]
    fn a_paid_model_is_not_marked_free() {
        let entry = model_entry(&model(SONNET_SPEC), &no_roles());
        assert!(
            !entry.detail.starts_with(FREE_LABEL),
            "paid anthropic model must not be marked free"
        );
        assert!(
            entry.detail.contains(PAID_PRICE_LABEL),
            "a paid model's row carries its price: {}",
            entry.detail
        );
    }

    /// Before the host answers there is no [`Model`] behind a recent, and the
    /// spec alone still makes the row.
    #[test]
    fn a_recent_with_no_model_behind_it_is_still_a_row() {
        let entry =
            recent_entry(SWAPPED_SPEC, None, &no_roles()).expect("a two-part spec is a row");
        assert_eq!(entry.spec, SWAPPED_SPEC);
        assert_eq!(entry.provider, ZAI);
        assert_eq!(entry.provider_display, "Recent");
        assert_eq!(entry.suffix.as_deref(), Some(ZAI));
        assert_eq!(entry.tier, None);
        assert!(recent_entry("no-slash", None, &no_roles()).is_none());
    }

    #[test_case(key(KeyCode::Char('!')),           ModelTier::Strong     ; "legacy_bang_strong")]
    #[test_case(key(KeyCode::Char('$')),           ModelTier::Compaction ; "legacy_dollar_compaction")]
    #[test_case(key(KeyCode::Char('€')),           ModelTier::Compaction ; "legacy_euro_compaction")]
    fn tier_shortcut_assigns_and_keeps_picker_open(k: KeyEvent, want: ModelTier) {
        let mut p = unfolded(test_models());
        p.open(SONNET_SPEC, &no_roles());
        let action = p.handle_key(k);
        assert!(
            matches!(&action, ModelPickerAction::AssignTier(s, t) if s == SONNET_SPEC && *t == want),
            "expected AssignTier(claude-sonnet, {want:?}), got something else",
        );
        assert!(p.is_open());
    }

    /// The tab holds the client's own role, so a key for the role a model
    /// already has takes it away instead of assigning it twice.
    #[test]
    fn tier_shortcut_takes_away_the_role_the_model_carries() {
        let models = test_models();
        let mut p = unfolded(models);
        let roles = BTreeMap::from([(SONNET_SPEC.to_string(), ModelTier::Strong)]);
        p.open(SONNET_SPEC, &roles);
        let action = p.handle_key(key(KeyCode::Char('!')));
        assert!(matches!(
            &action,
            ModelPickerAction::UnassignTier(s, ModelTier::Strong) if s == SONNET_SPEC
        ));
    }

    #[test]
    fn refresh_preserves_selection_for_current_model() {
        let models = Arc::new(ArcSwapOption::empty());
        let mut p = unfolded(models.clone());
        p.open(OPUS_SPEC, &no_roles());

        models.store(Some(loaded(&[SONNET_SPEC, OPUS_SPEC, SWAPPED_SPEC])));
        let _ = p.refresh(&no_roles());

        let action = p.handle_key(key(KeyCode::Enter));
        assert!(
            matches!(action, ModelPickerAction::Select(ref s) if s == OPUS_SPEC),
            "after async model arrival, current model should still be selected"
        );
    }

    #[test]
    fn recents_include_current_model_preselected() {
        let models = test_models();
        let mut p = unfolded(models);
        p.set_recents(vec![SWAPPED_SPEC.into(), SONNET_SPEC.into()]);
        p.open(OPUS_SPEC, &no_roles());

        p.picker.select(0);
        let action = p.handle_key(key(KeyCode::Enter));
        assert!(
            matches!(action, ModelPickerAction::Select(ref s) if s == SWAPPED_SPEC),
            "first entry should be the most recent model",
        );

        p.set_recents(vec![SWAPPED_SPEC.into(), SONNET_SPEC.into()]);
        p.open(SWAPPED_SPEC, &no_roles());
        let action = p.handle_key(key(KeyCode::Enter));
        assert!(
            matches!(action, ModelPickerAction::Select(ref s) if s == SWAPPED_SPEC),
            "current model should be preselected in its provider section,",
        );
    }

    #[test]
    fn reopen_preselects_current_model_in_provider_section() {
        let models = test_models();
        let mut p = unfolded(models);
        p.set_recents(vec![SWAPPED_SPEC.into(), SONNET_SPEC.into()]);
        p.open(SONNET_SPEC, &no_roles());
        // Past the Z.AI row.
        p.handle_key(key(KeyCode::Down));
        p.handle_key(key(KeyCode::Down));
        let action = p.handle_key(key(KeyCode::Enter));
        assert!(
            matches!(action, ModelPickerAction::Select(ref s) if s == SWAPPED_SPEC),
            "selecting the provider entry should return its spec",
        );

        p.open(SWAPPED_SPEC, &no_roles());

        let entry = p.picker.selected_item().expect("selection on reopen");
        assert_eq!(entry.spec, SWAPPED_SPEC);
        assert_eq!(
            entry.section(),
            Some(ZAI),
            "selection should land on the provider entry, not the Recent copy",
        );
    }

    #[test]
    fn refresh_keeps_selection_on_provider_entry() {
        let models = test_models();
        let mut p = unfolded(models);
        p.set_recents(vec![SWAPPED_SPEC.into(), SONNET_SPEC.into()]);
        p.open(SONNET_SPEC, &no_roles());
        p.handle_key(key(KeyCode::Down));
        p.handle_key(key(KeyCode::Down));
        p.handle_key(key(KeyCode::Char('!')));

        let _ = p.refresh(&no_roles());

        let entry = p.picker.selected_item().expect("selection after refresh");
        assert_eq!(entry.spec, SWAPPED_SPEC);
        assert_eq!(
            entry.section(),
            Some(ZAI),
            "selection should stay on the provider entry, not jump to Recent",
        );
    }

    #[test]
    fn refresh_after_collapse_anchors_to_provider_entry() {
        let models = test_models();
        let mut p = unfolded(models.clone());
        p.set_recents(vec![SWAPPED_SPEC.into(), SONNET_SPEC.into()]);
        p.open(SONNET_SPEC, &no_roles());

        models.store(None);
        let _ = p.refresh(&no_roles());
        let entry = p.picker.selected_item().expect("selection during collapse");
        assert_eq!(entry.spec, SONNET_SPEC);
        assert_eq!(entry.section(), Some("Recent"));

        models.store(Some(loaded(&[SONNET_SPEC, OPUS_SPEC, SWAPPED_SPEC])));
        let _ = p.refresh(&no_roles());

        let entry = p.picker.selected_item().expect("selection after arrival");
        assert_eq!(entry.spec, SONNET_SPEC);
        assert_eq!(
            entry.section(),
            Some(PROVIDER),
            "cursor should migrate to the provider entry once it arrives",
        );
    }

    #[test]
    fn arrival_keeps_the_entry_preselected_at_open() {
        let models = Arc::new(ArcSwapOption::empty());
        let mut p = unfolded(models.clone());
        p.set_recents(vec![SWAPPED_SPEC.into(), SONNET_SPEC.into()]);
        p.open(SONNET_SPEC, &no_roles());

        let entry = p.picker.selected_item().expect("selection on open");
        assert_eq!(
            entry.section(),
            Some("Recent"),
            "only recents are listed before the host answers",
        );

        models.store(Some(loaded(&[SONNET_SPEC, OPUS_SPEC, SWAPPED_SPEC])));
        let _ = p.refresh(&no_roles());

        let entry = p.picker.selected_item().expect("selection after arrival");
        assert_eq!(entry.spec, SONNET_SPEC);
        assert_eq!(
            entry.section(),
            Some("Recent"),
            "the entry preselected at open should stay selected when the provider list arrives",
        );
    }

    #[test]
    fn arrival_selects_current_model_missing_from_recents() {
        let models = Arc::new(ArcSwapOption::empty());
        let mut p = unfolded(models.clone());
        p.set_recents(vec![SWAPPED_SPEC.into()]);
        p.open(OPUS_SPEC, &no_roles());

        models.store(Some(loaded(&[OPUS_SPEC, SWAPPED_SPEC])));
        let _ = p.refresh(&no_roles());

        let entry = p.picker.selected_item().expect("selection after arrival");
        assert_eq!(entry.spec, OPUS_SPEC);
    }

    #[test]
    fn recents_drop_models_the_host_no_longer_lists() {
        let models = Arc::new(ArcSwapOption::empty());
        let mut p = unfolded(models.clone());
        p.set_recents(vec![RETIRED_SPEC.into(), SWAPPED_SPEC.into()]);
        p.open(SWAPPED_SPEC, &no_roles());

        models.store(Some(loaded(&[SWAPPED_SPEC])));
        let _ = p.refresh(&no_roles());

        let entries = p.load_entries(&no_roles());
        assert!(!entries.iter().any(|e| e.spec == RETIRED_SPEC));
        assert!(entries.iter().any(|e| e.spec == SWAPPED_SPEC));
    }

    #[test]
    fn refresh_preserves_navigation_to_recent_entry() {
        let models = test_models();
        let mut p = unfolded(models.clone());
        p.set_recents(vec![SWAPPED_SPEC.into(), SONNET_SPEC.into()]);
        p.open(SONNET_SPEC, &no_roles());
        models.store(None);
        let _ = p.refresh(&no_roles());
        p.handle_key(key(KeyCode::Down));

        models.store(Some(loaded(&[SONNET_SPEC, OPUS_SPEC, SWAPPED_SPEC])));
        let _ = p.refresh(&no_roles());

        let entry = p.picker.selected_item().expect("selection after arrival");
        assert_eq!(entry.spec, SWAPPED_SPEC);
        assert_eq!(
            entry.section(),
            Some("Recent"),
            "user navigation to a Recent entry should survive refresh",
        );
    }

    #[test_case(
        |p: &mut ModelPicker| {
            for c in GLM_FILTER.chars() {
                p.handle_key(key(KeyCode::Char(c)));
            }
        }
        ; "typed"
    )]
    #[test_case(|p: &mut ModelPicker| p.handle_paste(GLM_FILTER) ; "pasted")]
    fn refresh_preserves_selection_with_active_search(filter: fn(&mut ModelPicker)) {
        let models = test_models();
        let mut p = unfolded(models.clone());
        p.set_recents(vec![SWAPPED_SPEC.into(), SONNET_SPEC.into()]);
        p.open(SONNET_SPEC, &no_roles());
        filter(&mut p);

        models.store(None);
        let _ = p.refresh(&no_roles());
        models.store(Some(loaded(&[SONNET_SPEC, OPUS_SPEC, SWAPPED_SPEC])));
        let _ = p.refresh(&no_roles());

        let entry = p.picker.selected_item().expect("selection after refresh");
        assert_eq!(entry.spec, SWAPPED_SPEC);
        assert_eq!(entry.section(), Some(ZAI));
    }

    #[test]
    fn a_zero_priced_model_is_marked_free() {
        let entry = model_entry(&priced(OX_SPEC, ModelPricing::default()), &no_roles());
        assert!(
            entry.detail.starts_with(FREE_LABEL),
            "a zero-priced model must mark the entry free"
        );
        assert!(entry.free);
    }

    /// The role the tab assigned comes first and the host's price after it.
    #[test]
    fn a_priced_model_shows_its_role_and_its_price() {
        let spec = format!("ollama/{PAID_ID}");
        let roles = BTreeMap::from([(spec.clone(), ModelTier::Weak)]);
        let entry = model_entry(&priced(&spec, PAID_PRICING), &roles);
        assert_eq!(
            entry.tier,
            Some(ModelTier::Weak),
            "the row carries the role the tab assigned it"
        );
        assert!(
            !entry.detail.starts_with(FREE_LABEL),
            "a priced model must not mark the entry free"
        );
        assert!(
            entry
                .detail
                .ends_with(&format!("{PRICE_SEPARATOR}{PAID_PRICE_LABEL}")),
            "a priced model must show its price: {}",
            entry.detail
        );
    }

    /// No shortcut has given this spec a role, so the row says nothing about one
    /// rather than inventing a default.
    #[test]
    fn a_model_with_no_assigned_role_shows_only_its_price() {
        let entry = model_entry(&model(SONNET_SPEC), &no_roles());
        assert_eq!(entry.tier, None);
        assert_eq!(
            entry.detail.trim_end(),
            PAID_PRICE_LABEL.trim_end(),
            "{}",
            entry.detail
        );
    }

    #[test]
    fn free_models_sort_before_paid_within_a_provider() {
        let models = Arc::new(ArcSwapOption::from(Some(listed(vec![
            priced(&format!("ollama/{PAID_ID}"), PAID_PRICING),
            priced(OX_SPEC, ModelPricing::default()),
        ]))));
        let mut p = unfolded(models);
        p.open("", &no_roles());
        let entries = p.load_entries(&no_roles());
        let ids: Vec<&str> = entries
            .iter()
            .filter(|e| !e.is_provider)
            .map(|e| e.id.as_str())
            .collect();
        assert_eq!(ids, ["stealth/ox-alpha", PAID_ID]);
    }
}
