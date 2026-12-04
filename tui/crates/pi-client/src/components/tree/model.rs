//! pi's session tree, as `get_tree` answers it, in the shape a picker row needs.
//!
//! `get_tree` returns `{ tree: SessionTreeNode[], leafId }` — every entry of the session with its parent
//! link, the resolved label of each node, and the leaf. This is the port of pi's own selector model
//! (`modes/interactive/components/tree-selector.ts`), so a row here means what a row there means: the
//! same flattening, the same five filter modes, the same fold and search rules, the same display and
//! copy text.
//!
//! Entries are kept as the JSON pi sent instead of a typed enum: pi itself reads them duck-typed
//! (`entry.message.role`, `entry.summary`, …), and a typed copy would drift from the wire the day pi adds
//! a type. A row that does not know a type still draws `[role]`, exactly as pi's default arm does.

use std::collections::{HashMap, HashSet};

use serde_json::Value;

/// What a segment of a row is coloured by. The view maps these onto the client's theme; the model never
/// names a colour.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Ink {
    /// pi's `accent`: the `user:` label and the active-path marker.
    Accent,
    /// pi's `success`: the `assistant:` label.
    Success,
    /// pi's `muted` and `dim`: connectors, gutters and the settings entries.
    Muted,
    /// pi's `warning`: a label or a branch summary.
    Warning,
    /// pi's `error`: the text of an assistant message that failed.
    Error,
    /// pi's `borderAccent`: a compaction.
    BorderAccent,
    /// pi's `customMessageLabel`: an extension message's type.
    Custom,
}

/// One styled span of a row's text.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct Segment {
    pub(crate) ink: Ink,
    pub(crate) text: String,
}

/// The five views pi's selector offers, picked by a chord or cycled.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum FilterMode {
    Default,
    NoTools,
    UserOnly,
    LabeledOnly,
    All,
}

impl FilterMode {
    /// The cycle `ctrl+o` walks, in pi's order.
    pub(crate) const CYCLE: [FilterMode; 5] = [
        FilterMode::Default,
        FilterMode::NoTools,
        FilterMode::UserOnly,
        FilterMode::LabeledOnly,
        FilterMode::All,
    ];

    pub(crate) fn next(self) -> Self {
        let at = Self::CYCLE.iter().position(|mode| *mode == self).unwrap_or(0);
        Self::CYCLE[(at + 1) % Self::CYCLE.len()]
    }

    pub(crate) fn previous(self) -> Self {
        let at = Self::CYCLE.iter().position(|mode| *mode == self).unwrap_or(0);
        Self::CYCLE[(at + Self::CYCLE.len() - 1) % Self::CYCLE.len()]
    }

    /// The bracket pi prints after the `(i/n)` counter; empty for the default view.
    pub(crate) fn tag(self) -> &'static str {
        match self {
            FilterMode::Default => "",
            FilterMode::NoTools => " [no-tools]",
            FilterMode::UserOnly => " [user]",
            FilterMode::LabeledOnly => " [labeled]",
            FilterMode::All => " [all]",
        }
    }
}

/// One node of the wire's tree.
pub(crate) struct Node {
    pub(crate) id: String,
    pub(crate) parent_id: Option<String>,
    pub(crate) entry: Value,
    pub(crate) label: Option<String>,
    pub(crate) label_timestamp: Option<String>,
    pub(crate) children: Vec<usize>,
}

/// The tree as pi answered it, with the flattening and the lookups a row reads.
pub(crate) struct Tree {
    nodes: Vec<Node>,
    roots: Vec<usize>,
    leaf: Option<String>,
    /// `toolCallId` → the assistant call that issued it, so a tool result row names its call, not its
    /// output.
    tool_calls: HashMap<String, (String, Value)>,
    by_id: HashMap<String, usize>,
    /// Every row in pi's order, before any filter.
    flat: Vec<FlatRow>,
    /// The entries on the path from a root to the leaf.
    active_path: HashSet<String>,
}

/// A flattened row: the indent, the connector and the gutters pi draws for it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct FlatRow {
    pub(crate) node: usize,
    pub(crate) indent: usize,
    pub(crate) show_connector: bool,
    pub(crate) is_last: bool,
    /// One entry per ancestor branch point: its level, and whether that column keeps drawing `│`.
    pub(crate) gutters: Vec<(usize, bool)>,
    pub(crate) is_virtual_root_child: bool,
}

impl Tree {
    /// Parse `get_tree`'s answer. A missing `tree` array is an empty tree, not an error: a session with
    /// no entries has nothing to pick, and the picker says so.
    pub(crate) fn from_wire(wire: &Value) -> Tree {
        let leaf = wire.get("leafId").and_then(Value::as_str).map(str::to_owned);
        let mut tree = Tree {
            nodes: Vec::new(),
            roots: Vec::new(),
            leaf,
            tool_calls: HashMap::new(),
            by_id: HashMap::new(),
            flat: Vec::new(),
            active_path: HashSet::new(),
        };
        if let Some(roots) = wire.get("tree").and_then(Value::as_array) {
            // An index per root, taken before it is pushed: the push borrows the tree mutably.
            for node in roots {
                let index = tree.push_node(node);
                tree.roots.push(index);
            }
        }
        tree.collect_tool_calls();
        tree.build_active_path();
        tree.flat = tree.flatten();
        tree
    }

    fn push_node(&mut self, node: &Value) -> usize {
        let entry = node.get("entry").cloned().unwrap_or(Value::Null);
        let id = entry.get("id").and_then(Value::as_str).unwrap_or_default().to_owned();
        let parent_id = entry.get("parentId").and_then(Value::as_str).map(str::to_owned);
        let index = self.nodes.len();
        self.nodes.push(Node {
            id: id.clone(),
            parent_id,
            entry,
            label: node.get("label").and_then(Value::as_str).map(str::to_owned),
            label_timestamp: node
                .get("labelTimestamp")
                .and_then(Value::as_str)
                .map(str::to_owned),
            children: Vec::new(),
        });
        self.by_id.insert(id, index);
        let children: Vec<usize> = node
            .get("children")
            .and_then(Value::as_array)
            .map(|children| children.iter().map(|child| self.push_node(child)).collect())
            .unwrap_or_default();
        self.nodes[index].children = children;
        index
    }

    /// Every `toolCall` block of every assistant message, by id.
    fn collect_tool_calls(&mut self) {
        for node in &self.nodes {
            if node.entry.get("type").and_then(Value::as_str) != Some("message") {
                continue;
            }
            let Some(message) = node.entry.get("message") else {
                continue;
            };
            if message.get("role").and_then(Value::as_str) != Some("assistant") {
                continue;
            }
            let Some(content) = message.get("content").and_then(Value::as_array) else {
                continue;
            };
            for block in content {
                if block.get("type").and_then(Value::as_str) != Some("toolCall") {
                    continue;
                }
                let Some(id) = block.get("id").and_then(Value::as_str) else {
                    continue;
                };
                let name = block.get("name").and_then(Value::as_str).unwrap_or("tool").to_owned();
                let arguments = block.get("arguments").cloned().unwrap_or(Value::Null);
                self.tool_calls.insert(id.to_owned(), (name, arguments));
            }
        }
    }

    fn build_active_path(&mut self) {
        self.active_path.clear();
        let mut current = self.leaf.clone();
        while let Some(id) = current {
            if !self.active_path.insert(id.clone()) {
                break;
            }
            current = self.by_id.get(&id).and_then(|index| self.nodes[*index].parent_id.clone());
        }
    }

    /// pi's `flattenTree`: depth-first, roots and children ordered so the branch holding the leaf comes
    /// first, the indent rules that keep a single-child chain flat, and a gutter for every ancestor
    /// branch point whose column still has a sibling below.
    ///
    /// An explicit stack, as pi's is: a pathological session is one long chain, and recursion over it
    /// would grow this client's own stack to match.
    fn flatten(&self) -> Vec<FlatRow> {
        let mut rows = Vec::new();
        if self.nodes.is_empty() {
            return rows;
        }
        let contains_active = self.contains_active();
        let multiple_roots = self.roots.len() > 1;

        struct Pending {
            node: usize,
            indent: usize,
            just_branched: bool,
            show_connector: bool,
            is_last: bool,
            gutters: Vec<(usize, bool)>,
            is_virtual_root_child: bool,
        }

        let mut ordered_roots: Vec<usize> = self.roots.clone();
        ordered_roots.sort_by_key(|index| !contains_active.get(&self.nodes[*index].id).copied().unwrap_or(false));

        let mut stack: Vec<Pending> = Vec::new();
        for (position, index) in ordered_roots.iter().enumerate().rev() {
            stack.push(Pending {
                node: *index,
                indent: usize::from(multiple_roots),
                just_branched: multiple_roots,
                show_connector: multiple_roots,
                is_last: position == ordered_roots.len() - 1,
                gutters: Vec::new(),
                is_virtual_root_child: multiple_roots,
            });
        }

        while let Some(pending) = stack.pop() {
            let node = &self.nodes[pending.node];
            rows.push(FlatRow {
                node: pending.node,
                indent: pending.indent,
                show_connector: pending.show_connector,
                is_last: pending.is_last,
                gutters: pending.gutters.clone(),
                is_virtual_root_child: pending.is_virtual_root_child,
            });

            let multiple_children = node.children.len() > 1;
            let mut ordered: Vec<usize> = node.children.clone();
            ordered.sort_by_key(|index| !contains_active.get(&self.nodes[*index].id).copied().unwrap_or(false));

            let child_indent = if multiple_children || (pending.just_branched && pending.indent > 0) {
                pending.indent + 1
            } else {
                pending.indent
            };

            let connector_displayed = pending.show_connector && !pending.is_virtual_root_child;
            let display_indent = if multiple_roots {
                pending.indent.saturating_sub(1)
            } else {
                pending.indent
            };
            let connector_position = display_indent.saturating_sub(1);
            let mut child_gutters = pending.gutters.clone();
            if connector_displayed {
                child_gutters.push((connector_position, !pending.is_last));
            }

            for (position, index) in ordered.iter().enumerate().rev() {
                stack.push(Pending {
                    node: *index,
                    indent: child_indent,
                    just_branched: multiple_children,
                    show_connector: multiple_children,
                    is_last: position == ordered.len() - 1,
                    gutters: child_gutters.clone(),
                    is_virtual_root_child: false,
                });
            }
        }

        rows
    }

    /// Which subtrees hold the leaf, so the branch the user is on is drawn first.
    fn contains_active(&self) -> HashMap<String, bool> {
        let mut map: HashMap<String, bool> = HashMap::new();
        let mut preorder: Vec<usize> = Vec::new();
        let mut stack: Vec<usize> = self.roots.clone();
        while let Some(index) = stack.pop() {
            preorder.push(index);
            for child in self.nodes[index].children.iter().rev() {
                stack.push(*child);
            }
        }
        for index in preorder.into_iter().rev() {
            let node = &self.nodes[index];
            let mut active = self.leaf.as_deref() == Some(node.id.as_str());
            for child in &node.children {
                if map.get(&self.nodes[*child].id).copied().unwrap_or(false) {
                    active = true;
                }
            }
            map.insert(node.id.clone(), active);
        }
        map
    }

    pub(crate) fn leaf(&self) -> Option<&str> {
        self.leaf.as_deref()
    }

    pub(crate) fn len(&self) -> usize {
        self.nodes.len()
    }

    pub(crate) fn node(&self, index: usize) -> &Node {
        &self.nodes[index]
    }

    pub(crate) fn flat(&self) -> &[FlatRow] {
        &self.flat
    }

    pub(crate) fn multiple_roots(&self) -> bool {
        self.roots.len() > 1
    }

    pub(crate) fn is_on_active_path(&self, id: &str) -> bool {
        self.active_path.contains(id)
    }

    fn index_of(&self, id: &str) -> Option<usize> {
        self.by_id.get(id).copied()
    }
}

/// The filtered view of a tree: what the picker actually lists, and the parent/child links over the
/// *visible* rows that folding and segment jumps read.
///
/// pi keeps this state on its selector; here it is its own value so the filter, the query and the folded
/// set are one input and the visible rows are always their function.
pub(crate) struct Rows {
    tree: Tree,
    mode: FilterMode,
    query: String,
    folded: HashSet<String>,
    visible: Vec<FlatRow>,
    visible_parent: HashMap<String, Option<String>>,
    visible_children: HashMap<Option<String>, Vec<String>>,
}

impl Rows {
    /// Open on {mode}, with nothing folded and nothing typed, and answer the row to start on: the
    /// nearest visible ancestor of the leaf, as pi does.
    pub(crate) fn new(tree: Tree, mode: FilterMode) -> (Self, usize) {
        let mut rows = Rows {
            tree,
            mode,
            query: String::new(),
            folded: HashSet::new(),
            visible: Vec::new(),
            visible_parent: HashMap::new(),
            visible_children: HashMap::new(),
        };
        let selected = rows.rebuild(None);
        (rows, selected)
    }

    pub(crate) fn tree(&self) -> &Tree {
        &self.tree
    }

    pub(crate) fn mode(&self) -> FilterMode {
        self.mode
    }

    pub(crate) fn query(&self) -> &str {
        &self.query
    }

    pub(crate) fn len(&self) -> usize {
        self.visible.len()
    }

    pub(crate) fn row(&self, index: usize) -> Option<&FlatRow> {
        self.visible.get(index)
    }

    pub(crate) fn node_id(&self, index: usize) -> Option<&str> {
        self.visible.get(index).map(|row| self.tree.node(row.node).id.as_str())
    }

    #[cfg(test)]
    pub(crate) fn label(&self, index: usize) -> Option<&str> {
        self.visible
            .get(index)
            .and_then(|row| self.tree.node(row.node).label.as_deref())
    }

    /// A filter mode change clears the folds, exactly as pi's does: a mode that hides a parent would
    /// otherwise leave its folded descendants invisible for a reason nobody can see.
    pub(crate) fn set_mode(&mut self, mode: FilterMode, anchor: Option<&str>) -> usize {
        self.mode = mode;
        self.rebuild(anchor)
    }

    pub(crate) fn set_query(&mut self, query: String, anchor: Option<&str>) -> usize {
        self.query = query;
        self.folded.clear();
        self.rebuild(anchor)
    }

    pub(crate) fn fold(&mut self, id: &str, anchor: Option<&str>) -> usize {
        self.folded.insert(id.to_owned());
        self.rebuild(anchor)
    }

    pub(crate) fn unfold(&mut self, id: &str, anchor: Option<&str>) -> usize {
        self.folded.remove(id);
        self.rebuild(anchor)
    }

    pub(crate) fn is_folded(&self, id: &str) -> bool {
        self.folded.contains(id)
    }

    /// Whether a row can be folded: it has visible children, and it either has no visible parent or its
    /// parent branches.
    pub(crate) fn is_foldable(&self, id: &str) -> bool {
        let key = Some(id.to_owned());
        let Some(children) = self.visible_children.get(&key) else {
            return false;
        };
        if children.is_empty() {
            return false;
        }
        match self.visible_parent.get(id) {
            None | Some(None) => true,
            Some(Some(parent)) => self
                .visible_children
                .get(&Some(parent.clone()))
                .is_some_and(|siblings| siblings.len() > 1),
        }
    }

    /// The index of the nearest visible row at or above {id}, else the last row — pi's rule for where the
    /// cursor lands after a filter change.
    pub(crate) fn nearest_visible(&self, id: Option<&str>) -> usize {
        if self.visible.is_empty() {
            return 0;
        }
        let mut current = id.map(str::to_owned);
        while let Some(id) = current {
            if let Some(at) = self.position(&id) {
                return at;
            }
            current = self
                .tree
                .index_of(&id)
                .and_then(|index| self.tree.node(index).parent_id.clone());
        }
        self.visible.len() - 1
    }

    fn position(&self, id: &str) -> Option<usize> {
        self.visible
            .iter()
            .position(|row| self.tree.node(row.node).id == id)
    }

    /// pi's `findBranchSegmentStart`: where a branch jump lands, walking parents upwards or first
    /// children downwards.
    pub(crate) fn segment_start(&self, up: bool, selected: usize) -> usize {
        let Some(row) = self.visible.get(selected) else {
            return selected;
        };
        let mut current = self.tree.node(row.node).id.clone();
        if !up {
            loop {
                let children = self
                    .visible_children
                    .get(&Some(current.clone()))
                    .cloned()
                    .unwrap_or_default();
                if children.is_empty() {
                    return self.position(&current).unwrap_or(selected);
                }
                if children.len() > 1 {
                    return self.position(&children[0]).unwrap_or(selected);
                }
                current = children[0].clone();
            }
        }
        loop {
            let parent = self.visible_parent.get(&current).cloned().flatten();
            match parent {
                None => return self.position(&current).unwrap_or(selected),
                Some(parent) => {
                    let children = self
                        .visible_children
                        .get(&Some(parent.clone()))
                        .cloned()
                        .unwrap_or_default();
                    if children.len() > 1
                        && let Some(at) = self.position(&current)
                        && at < selected
                    {
                        return at;
                    }
                    current = parent;
                }
            }
        }
    }

    /// Recompute the visible rows, the visible parent/child links and the row geometry, and answer where
    /// the cursor belongs: {anchor}'s nearest visible ancestor, else the last row.
    fn rebuild(&mut self, anchor: Option<&str>) -> usize {
        let leaf = self.tree.leaf().map(str::to_owned);
        let tokens: Vec<String> = self
            .query
            .to_lowercase()
            .split_whitespace()
            .map(str::to_owned)
            .collect();

        let mut visible: Vec<FlatRow> = Vec::new();
        for row in self.tree.flat() {
            let node = self.tree.node(row.node);
            let kind = node.entry.get("type").and_then(Value::as_str).unwrap_or_default();
            // `usage` entries are bookkeeping about a model call, not a place in the conversation.
            if kind == "usage" {
                continue;
            }
            let is_leaf = leaf.as_deref() == Some(node.id.as_str());
            if !self.passes_filter(row.node, kind, is_leaf) {
                continue;
            }
            if !tokens.is_empty() {
                let text = self.search_text(row.node).to_lowercase();
                if !tokens.iter().all(|token| text.contains(token)) {
                    continue;
                }
            }
            visible.push(row.clone());
        }

        if !self.folded.is_empty() {
            let mut skip: HashSet<String> = HashSet::new();
            for row in self.tree.flat() {
                let node = self.tree.node(row.node);
                if let Some(parent) = &node.parent_id
                    && (self.folded.contains(parent) || skip.contains(parent))
                {
                    skip.insert(node.id.clone());
                }
            }
            visible.retain(|row| !skip.contains(&self.tree.node(row.node).id));
        }

        self.visible = visible;
        self.recalculate_visual_structure();
        let anchor = anchor.map(str::to_owned).or(leaf);
        self.nearest_visible(anchor.as_deref())
    }

    /// pi's default arm plus the four other modes.
    fn passes_filter(&self, index: usize, kind: &str, is_leaf: bool) -> bool {
        let node = self.tree.node(index);
        // An assistant message that only calls tools is a step inside a turn, not a place to return to:
        // pi hides it, although it keeps the current leaf visible so the active position can be seen.
        if kind == "message"
            && node.entry["message"]["role"].as_str() == Some("assistant")
            && !is_leaf
        {
            let stop = node.entry["message"]["stopReason"].as_str();
            let failed = stop.is_some_and(|stop| stop != "stop" && stop != "toolUse");
            if !has_text(&node.entry["message"]["content"]) && !failed {
                return false;
            }
        }
        let is_settings = matches!(
            kind,
            "label" | "context_edit" | "custom" | "model_change" | "thinking_level_change" | "session_info"
        );
        match self.mode {
            FilterMode::UserOnly => {
                kind == "message" && node.entry["message"]["role"].as_str() == Some("user")
            }
            FilterMode::NoTools => {
                !is_settings && !(kind == "message" && node.entry["message"]["role"].as_str() == Some("toolResult"))
            }
            FilterMode::LabeledOnly => node.label.is_some(),
            FilterMode::All => true,
            FilterMode::Default => !is_settings,
        }
    }

    /// pi's `recalculateVisualStructure`: the same indent and connector rules as the flattening, but over
    /// the visible rows, with a hidden intermediate entry attaching its descendants to the nearest
    /// visible ancestor.
    ///
    /// Geometry is computed by walking the *visible* tree and then written onto the row that carries
    /// each id, so hidden entries cannot leave a stale indent behind.
    fn recalculate_visual_structure(&mut self) {
        self.visible_parent.clear();
        self.visible_children.clear();
        if self.visible.is_empty() {
            return;
        }
        let visible_ids: HashSet<String> = self
            .visible
            .iter()
            .map(|row| self.tree.node(row.node).id.clone())
            .collect();

        let nearest_visible_ancestor = |id: &str| -> Option<String> {
            let mut current = self
                .tree
                .index_of(id)
                .and_then(|index| self.tree.node(index).parent_id.clone());
            while let Some(candidate) = current {
                if visible_ids.contains(&candidate) {
                    return Some(candidate);
                }
                current = self
                    .tree
                    .index_of(&candidate)
                    .and_then(|index| self.tree.node(index).parent_id.clone());
            }
            None
        };

        let mut children: HashMap<Option<String>, Vec<String>> = HashMap::new();
        let mut parents: HashMap<String, Option<String>> = HashMap::new();
        for row in &self.visible {
            let id = self.tree.node(row.node).id.clone();
            let parent = nearest_visible_ancestor(&id);
            children.entry(parent.clone()).or_default().push(id.clone());
            parents.insert(id, parent);
        }
        self.visible_parent = parents;
        self.visible_children = children;

        struct Geometry {
            indent: usize,
            show_connector: bool,
            is_last: bool,
            gutters: Vec<(usize, bool)>,
            is_virtual_root_child: bool,
        }

        let multiple_roots = self.tree.multiple_roots();
        let mut geometry: HashMap<String, Geometry> = HashMap::new();
        let mut stack: Vec<(String, usize, bool, bool, bool, Vec<(usize, bool)>, bool)> = Vec::new();
        let roots = self.visible_children.get(&None).cloned().unwrap_or_default();
        for (position, id) in roots.iter().enumerate().rev() {
            stack.push((
                id.clone(),
                usize::from(multiple_roots),
                multiple_roots,
                multiple_roots,
                position == roots.len() - 1,
                Vec::new(),
                multiple_roots,
            ));
        }
        while let Some((id, indent, just_branched, show_connector, is_last, gutters, virtual_child)) = stack.pop() {
            let grandchildren = self.visible_children.get(&Some(id.clone())).cloned().unwrap_or_default();
            let multiple_children = grandchildren.len() > 1;
            let child_indent = if multiple_children || (just_branched && indent > 0) {
                indent + 1
            } else {
                indent
            };
            let connector_displayed = show_connector && !virtual_child;
            let display_indent = if multiple_roots {
                indent.saturating_sub(1)
            } else {
                indent
            };
            let connector_position = display_indent.saturating_sub(1);
            let mut child_gutters = gutters.clone();
            if connector_displayed {
                child_gutters.push((connector_position, !is_last));
            }
            geometry.insert(
                id,
                Geometry {
                    indent,
                    show_connector,
                    is_last,
                    gutters,
                    is_virtual_root_child: virtual_child,
                },
            );
            for (position, child) in grandchildren.iter().enumerate().rev() {
                stack.push((
                    child.clone(),
                    child_indent,
                    multiple_children,
                    multiple_children,
                    position == grandchildren.len() - 1,
                    child_gutters.clone(),
                    false,
                ));
            }
        }

        for row in &mut self.visible {
            let id = self.tree.node(row.node).id.clone();
            if let Some(found) = geometry.remove(&id) {
                row.indent = found.indent;
                row.show_connector = found.show_connector;
                row.is_last = found.is_last;
                row.gutters = found.gutters;
                row.is_virtual_root_child = found.is_virtual_root_child;
            }
        }
    }

    /// pi's searchable text: the label, the role, the content, and the identifying field of each typed
    /// entry.
    pub(crate) fn search_text(&self, index: usize) -> String {
        let node = self.tree.node(index);
        let entry = &node.entry;
        let mut parts: Vec<String> = Vec::new();
        if let Some(label) = &node.label {
            parts.push(label.clone());
        }
        match entry.get("type").and_then(Value::as_str).unwrap_or_default() {
            "message" => {
                let message = &entry["message"];
                let role = message.get("role").and_then(Value::as_str).unwrap_or_default();
                parts.push(role.to_owned());
                parts.push(full_content(&message["content"]));
                if role == "bashExecution"
                    && let Some(command) = message.get("command").and_then(Value::as_str)
                {
                    parts.push(command.to_owned());
                }
            }
            "custom_message" => {
                parts.push(entry["customType"].as_str().unwrap_or_default().to_owned());
                parts.push(full_content(&entry["content"]));
            }
            "compaction" => parts.push("compaction".to_owned()),
            "branch_summary" => {
                parts.push("branch summary".to_owned());
                parts.push(entry["summary"].as_str().unwrap_or_default().to_owned());
            }
            "session_info" => {
                parts.push("title".to_owned());
                if let Some(name) = entry["name"].as_str() {
                    parts.push(name.to_owned());
                }
            }
            "model_change" => {
                parts.push("model".to_owned());
                parts.push(entry["modelId"].as_str().unwrap_or_default().to_owned());
            }
            "thinking_level_change" => {
                parts.push("thinking".to_owned());
                parts.push(entry["thinkingLevel"].as_str().unwrap_or_default().to_owned());
            }
            "custom" => {
                parts.push("custom".to_owned());
                parts.push(entry["customType"].as_str().unwrap_or_default().to_owned());
            }
            "context_edit" => {
                parts.push("context edit".to_owned());
                parts.push(if entry["replacement"].is_null() {
                    "omit".to_owned()
                } else {
                    "replace".to_owned()
                });
                parts.push(entry["targetId"].as_str().unwrap_or_default().to_owned());
            }
            "label" => {
                parts.push("label".to_owned());
                parts.push(entry["label"].as_str().unwrap_or_default().to_owned());
            }
            _ => {}
        }
        parts.join(" ")
    }

    /// The row's text, as pi composes it: the role label in its own colour and the entry's own preview.
    ///
    /// `index` is a **row** index, like every other accessor here. A filtered view holds rows whose
    /// `node` is not the row's position — reading `tree.node(index)` would show a hidden entry's text in
    /// a visible row's place.
    pub(crate) fn display(&self, index: usize) -> Vec<Segment> {
        let Some(node) = self.visible.get(index).map(|row| self.tree.node(row.node)) else {
            return Vec::new();
        };
        let entry = &node.entry;
        let segment = |ink, text: &str| Segment {
            ink,
            text: text.to_owned(),
        };
        match entry.get("type").and_then(Value::as_str).unwrap_or_default() {
            "message" => {
                let message = &entry["message"];
                match message.get("role").and_then(Value::as_str).unwrap_or_default() {
                    "user" => vec![
                        segment(Ink::Accent, "user: "),
                        segment(Ink::Muted, &normalize(&preview_content(&message["content"], 200))),
                    ],
                    "assistant" => {
                        let text = normalize(&preview_content(&message["content"], 200));
                        let mut out = vec![segment(Ink::Success, "assistant: ")];
                        if !text.is_empty() {
                            out.push(segment(Ink::Muted, &text));
                        } else if message.get("stopReason").and_then(Value::as_str) == Some("aborted") {
                            out.push(segment(Ink::Muted, "(aborted)"));
                        } else if let Some(error) = message.get("errorMessage").and_then(Value::as_str) {
                            out.push(segment(Ink::Error, &normalize(&error.chars().take(80).collect::<String>())));
                        } else {
                            out.push(segment(Ink::Muted, "(no content)"));
                        }
                        out
                    }
                    "toolResult" => {
                        let call = message
                            .get("toolCallId")
                            .and_then(Value::as_str)
                            .and_then(|id| self.tree.tool_calls.get(id));
                        let text = match call {
                            Some((name, arguments)) => format_tool_call(name, arguments),
                            None => format!(
                                "[{}]",
                                message.get("toolName").and_then(Value::as_str).unwrap_or("tool")
                            ),
                        };
                        vec![segment(Ink::Muted, &text)]
                    }
                    "bashExecution" => vec![segment(
                        Ink::Muted,
                        &format!(
                            "[bash]: {}",
                            normalize(message.get("command").and_then(Value::as_str).unwrap_or_default())
                        ),
                    )],
                    role => vec![segment(Ink::Muted, &format!("[{role}]"))],
                }
            }
            "custom_message" => vec![
                segment(
                    Ink::Custom,
                    &format!("[{}]: ", entry["customType"].as_str().unwrap_or_default()),
                ),
                segment(Ink::Muted, &normalize(&full_content(&entry["content"]))),
            ],
            "compaction" => {
                let thousands = entry["tokensBefore"]
                    .as_f64()
                    .map(|tokens| (tokens / 1000.0).round() as i64)
                    .unwrap_or_default();
                vec![segment(Ink::BorderAccent, &format!("[compaction: {thousands}k tokens]"))]
            }
            "branch_summary" => vec![
                segment(Ink::Warning, "[branch summary]: "),
                segment(
                    Ink::Muted,
                    &normalize(entry["summary"].as_str().unwrap_or_default()),
                ),
            ],
            "model_change" => vec![segment(
                Ink::Muted,
                &format!("[model: {}]", entry["modelId"].as_str().unwrap_or_default()),
            )],
            "thinking_level_change" => vec![segment(
                Ink::Muted,
                &format!(
                    "[thinking: {}]",
                    entry["thinkingLevel"].as_str().unwrap_or_default()
                ),
            )],
            "custom" => vec![segment(
                Ink::Muted,
                &format!("[custom: {}]", entry["customType"].as_str().unwrap_or_default()),
            )],
            "context_edit" => vec![segment(
                Ink::Muted,
                &format!(
                    "[context {}: {}]",
                    if entry["replacement"].is_null() { "omit" } else { "replace" },
                    entry["targetId"].as_str().unwrap_or_default()
                ),
            )],
            "label" => vec![segment(
                Ink::Muted,
                &format!(
                    "[label: {}]",
                    entry["label"].as_str().unwrap_or("(cleared)")
                ),
            )],
            "session_info" => vec![segment(
                Ink::Muted,
                &match entry["name"].as_str() {
                    Some(name) => format!("[title: {name}]"),
                    None => "[title: empty]".to_owned(),
                },
            )],
            _ => Vec::new(),
        }
    }

    /// The text a pick puts back in the composer: pi's `editorText`, which is a user message's content
    /// and nothing else — a non-user target leaves whatever the composer holds alone.
    pub(crate) fn user_text(&self, index: usize) -> Option<String> {
        let entry = &self.tree.node(self.visible.get(index)?.node).entry;
        if entry.get("type").and_then(Value::as_str) != Some("message") {
            return None;
        }
        if entry["message"].get("role").and_then(Value::as_str) != Some("user") {
            return None;
        }
        let text = full_content(&entry["message"]["content"]);
        (!text.trim().is_empty()).then_some(text)
    }

    /// The whole text of a row, for `ctrl+x`: the message content, the bash command or the summary, and
    /// nothing for an entry that has no text to copy.
    /// The entry text a `ctrl+x` copies, by **row** index, for the reason [`display`](Self::display) is.
    pub(crate) fn copy_text(&self, index: usize) -> Option<String> {
        let entry = &self.tree.node(self.visible.get(index)?.node).entry;
        let text = match entry.get("type").and_then(Value::as_str).unwrap_or_default() {
            "message" => {
                let message = &entry["message"];
                if message.get("role").and_then(Value::as_str) == Some("bashExecution") {
                    message.get("command").and_then(Value::as_str).map(str::to_owned)
                } else {
                    let content = full_content(&message["content"]);
                    if content.is_empty()
                        && message.get("role").and_then(Value::as_str) == Some("assistant")
                    {
                        message.get("errorMessage").and_then(Value::as_str).map(str::to_owned)
                    } else {
                        Some(content)
                    }
                }
            }
            "custom_message" => Some(full_content(&entry["content"])),
            "compaction" | "branch_summary" => {
                entry.get("summary").and_then(Value::as_str).map(str::to_owned)
            }
            _ => None,
        };
        text.filter(|text| !text.trim().is_empty())
    }

    /// The label's time, formatted the way pi formats it: a time today, a date this year, a short date
    /// otherwise.
    pub(crate) fn label_timestamp(&self, index: usize) -> Option<String> {
        let node = self.tree.node(self.visible.get(index)?.node);
        node.label.as_ref()?;
        node.label_timestamp.as_deref().map(format_label_timestamp)
    }
}

/// Whether a message body holds any text at all, which is how pi decides a tool-call-only assistant
/// message is not a place to return to.
fn has_text(content: &Value) -> bool {
    match content {
        Value::String(text) => !text.trim().is_empty(),
        Value::Array(blocks) => blocks.iter().any(|block| {
            block.get("type").and_then(Value::as_str) == Some("text")
                && block
                    .get("text")
                    .and_then(Value::as_str)
                    .is_some_and(|text| !text.trim().is_empty())
        }),
        _ => false,
    }
}

/// pi's `extractFullContent`: the text blocks of a content array, joined.
fn full_content(content: &Value) -> String {
    match content {
        Value::String(text) => text.clone(),
        Value::Array(blocks) => blocks
            .iter()
            .filter_map(|block| block.get("text").and_then(Value::as_str))
            .collect::<Vec<_>>()
            .join(""),
        _ => String::new(),
    }
}

/// pi's `extractContent`: the full text, cut to {limit} characters for a row.
fn preview_content(content: &Value, limit: usize) -> String {
    full_content(content).chars().take(limit).collect()
}

/// pi's `normalize`: newlines and tabs become spaces, then trim.
fn normalize(text: &str) -> String {
    text.replace(['\n', '\t'], " ").trim().to_owned()
}

/// pi's `formatToolCall`: a tool result row names the call, so `[read: src/app.ts:1-20]` rather than the
/// file's contents.
fn format_tool_call(name: &str, arguments: &Value) -> String {
    let string = |keys: &[&str]| -> String {
        keys.iter()
            .find_map(|key| arguments.get(*key).and_then(Value::as_str))
            .unwrap_or_default()
            .to_owned()
    };
    let path = |keys: &[&str]| shorten_home_path(&string(keys));
    match name {
        "read" => format!(
            "[read: {}{}]",
            path(&["path", "file_path"]),
            read_line_range(&arguments["offset"], &arguments["limit"])
        ),
        "write" => format!("[write: {}]", path(&["path", "file_path"])),
        "edit" => format!("[edit: {}]", path(&["path", "file_path"])),
        "bash" => {
            let raw = string(&["command"]);
            let command: String = normalize(&raw).chars().take(50).collect();
            format!("[bash: {command}{}]", if raw.chars().count() > 50 { "..." } else { "" })
        }
        "grep" => format!(
            "[grep: /{}/ in {}]",
            string(&["pattern"]),
            path(&["path"])
        ),
        "find" => format!("[find: {} in {}]", string(&["pattern"]), path(&["path"])),
        "ls" => format!("[ls: {}]", path(&["path"])),
        other => {
            let rendered = serde_json::to_string(arguments).unwrap_or_default();
            let cut: String = rendered.chars().take(40).collect();
            format!("[{other}: {cut}{}]", if rendered.chars().count() > 40 { "..." } else { "" })
        }
    }
}

/// pi's `shortenHomePath`: a path under the home directory reads `~/…`.
fn shorten_home_path(path: &str) -> String {
    let Some(home) = pi_storage::paths::home() else {
        return path.to_owned();
    };
    let home_path = path_clean(&home.to_string_lossy());
    if home_path.is_empty() || !path.starts_with(&home_path) {
        return path.to_owned();
    }
    let rest = path[home_path.len()..].trim_start_matches('/');
    if rest.is_empty() {
        "~".to_owned()
    } else {
        format!("~/{rest}")
    }
}

fn path_clean(path: &str) -> String {
    path.trim_end_matches('/').to_owned()
}

/// pi's `formatReadLineRange`: `:12` for an offset alone, `:12-31` with a limit, nothing when neither is
/// given.
fn read_line_range(offset: &Value, limit: &Value) -> String {
    let number = |value: &Value| -> Option<u64> {
        value
            .as_u64()
            .or_else(|| value.as_str().and_then(|text| text.parse().ok()))
    };
    if offset.is_null() && limit.is_null() {
        return String::new();
    }
    let Some(start) = offset.is_null().then_some(1).or_else(|| number(offset)) else {
        return String::new();
    };
    if limit.is_null() {
        return format!(":{start}");
    }
    let Some(count) = number(limit) else {
        return String::new();
    };
    let end = start + count.saturating_sub(1);
    if end == start {
        format!(":{start}")
    } else {
        format!(":{start}-{end}")
    }
}

/// pi's `formatLabelTimestamp`, from the session's ISO timestamp in the system time zone.
fn format_label_timestamp(stamp: &str) -> String {
    use jiff::tz::TimeZone;

    let Ok(timestamp) = stamp.parse::<jiff::Timestamp>() else {
        return String::new();
    };
    let zone = TimeZone::system();
    let then = timestamp.to_zoned(zone.clone());
    let now = jiff::Timestamp::now().to_zoned(zone);
    let (year, month, day) = (then.year(), then.month(), then.day());
    let time = then.strftime("%H:%M").to_string();
    if (year, month, day) == (now.year(), now.month(), now.day()) {
        time
    } else if year == now.year() {
        format!("{month}/{day} {time}")
    } else {
        format!("{:02}/{month}/{day} {time}", year % 100)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    /// A `get_tree` answer from entry values, nested by each entry's own `parentId`.
    fn wire(entries: Vec<Value>, leaf: Option<&str>) -> Value {
        fn build(id: &str, entries: &[Value]) -> Value {
            let entry = entries
                .iter()
                .find(|entry| entry["id"].as_str() == Some(id))
                .cloned()
                .expect("every id names an entry");
            let children: Vec<Value> = entries
                .iter()
                .filter(|entry| entry["parentId"].as_str() == Some(id))
                .map(|entry| build(entry["id"].as_str().unwrap_or_default(), entries))
                .collect();
            json!({ "entry": entry, "children": children })
        }
        let roots: Vec<Value> = entries
            .iter()
            .filter(|entry| entry["parentId"].is_null())
            .map(|entry| build(entry["id"].as_str().unwrap_or_default(), &entries))
            .collect();
        json!({ "tree": roots, "leafId": leaf })
    }

    fn msg(id: &str, parent: Option<&str>, role: &str, text: &str) -> Value {
        json!({
            "id": id,
            "parentId": parent,
            "type": "message",
            "timestamp": "2026-12-04T00:00:00Z",
            "message": { "role": role, "content": [{ "type": "text", "text": text }] },
        })
    }

    fn bookkeeping(id: &str, parent: Option<&str>, kind: &str) -> Value {
        json!({
            "id": id,
            "parentId": parent,
            "type": kind,
            "timestamp": "2026-12-04T00:00:00Z",
            "modelId": "m",
            "thinkingLevel": "high",
        })
    }

    fn tool_call(id: &str, parent: Option<&str>, call: &str) -> Value {
        json!({
            "id": id,
            "parentId": parent,
            "type": "message",
            "timestamp": "2026-12-04T00:00:00Z",
            "message": { "role": "assistant", "content": [
                { "type": "toolCall", "id": call, "name": "read", "arguments": { "path": "/tmp/a.ts" } }
            ] },
        })
    }

    #[test]
    fn a_single_child_chain_stays_flat() {
        let tree = Tree::from_wire(&wire(
            vec![
                msg("a", None, "user", "one"),
                msg("b", Some("a"), "assistant", "two"),
                msg("c", Some("b"), "user", "three"),
            ],
            Some("c"),
        ));
        let rows = tree.flat();
        assert_eq!(rows.len(), 3);
        assert!(rows.iter().all(|row| row.indent == 0));
        assert!(rows.iter().all(|row| !row.show_connector));
        assert_eq!(tree.leaf(), Some("c"));
    }

    #[test]
    fn a_branch_indents_its_children_and_keeps_the_active_branch_first() {
        let tree = Tree::from_wire(&wire(
            vec![
                msg("a", None, "user", "root"),
                msg("b", Some("a"), "assistant", "left"),
                msg("c", Some("b"), "assistant", "left-left"),
                msg("d", Some("a"), "assistant", "right"),
            ],
            Some("c"),
        ));
        let rows = tree.flat();
        let ids: Vec<&str> = rows.iter().map(|row| tree.node(row.node)).map(|node| node.id.as_str()).collect();
        assert_eq!(ids, ["a", "b", "c", "d"], "the branch holding the leaf comes first");
        assert_eq!(rows[1].indent, 1, "a branch point indents its children");
        assert!(rows[1].show_connector && !rows[1].is_last);
        assert!(rows[3].show_connector && rows[3].is_last);
        assert_eq!(rows[1].gutters, Vec::new());
    }

    #[test]
    fn a_gutter_keeps_the_ancestor_column_open_for_a_sibling() {
        let tree = Tree::from_wire(&wire(
            vec![
                msg("a", None, "user", "root"),
                msg("b", Some("a"), "assistant", "left"),
                msg("c", Some("b"), "assistant", "left-left"),
                msg("d", Some("a"), "assistant", "right"),
            ],
            Some("c"),
        ));
        let rows = tree.flat();
        let with_gutter: Vec<&FlatRow> = rows.iter().filter(|row| !row.gutters.is_empty()).collect();
        assert_eq!(with_gutter.len(), 1, "only the descendant of a branching row keeps a column");
        assert_eq!(with_gutter[0].gutters[0].0, 0, "the ancestor's connector column");
        assert!(with_gutter[0].gutters[0].1, "a first sibling keeps the column drawn");
    }

    #[test]
    fn the_default_filter_hides_bookkeeping_and_tool_call_only_answers() {
        let entries = vec![
            msg("u", None, "user", "hello"),
            tool_call("call", Some("u"), "t1"),
            bookkeeping("m", Some("call"), "model_change"),
            msg("a", Some("m"), "assistant", "answer"),
        ];
        let (view, selected) = Rows::new(Tree::from_wire(&wire(entries.clone(), Some("a"))), FilterMode::Default);
        let ids: Vec<&str> = (0..view.len()).filter_map(|index| view.node_id(index)).collect();
        assert_eq!(ids, ["u", "a"]);
        assert_eq!(selected, 1, "the cursor lands on the nearest visible row at or above the leaf");

        let (view, _) = Rows::new(Tree::from_wire(&wire(entries, Some("a"))), FilterMode::All);
        // pi hides a tool-call-only answer in every mode (the check runs before the mode switch), so `all`
        // adds the bookkeeping row and not that one.
        assert_eq!(view.len(), 3);
        let ids: Vec<&str> = (0..view.len()).filter_map(|index| view.node_id(index)).collect();
        assert_eq!(ids, ["u", "m", "a"]);
    }

    #[test]
    fn a_filtered_row_shows_and_copies_its_own_entry() {
        // A hidden bookkeeping entry above the messages makes the row positions and the node indices
        // disagree: a row drawn or copied by node index would show the hidden entry in its place.
        let entries = vec![
            bookkeeping("m", None, "model_change"),
            msg("u", Some("m"), "user", "hello there"),
            msg("a", Some("u"), "assistant", "an answer"),
        ];
        let (view, _) = Rows::new(Tree::from_wire(&wire(entries, Some("a"))), FilterMode::Default);
        assert_eq!(view.len(), 2, "the model-change row is hidden");
        let first: String = view.display(0).iter().map(|segment| segment.text.clone()).collect();
        assert!(first.starts_with("user:"), "the first visible row is the user message: {first}");
        assert_eq!(view.copy_text(0).as_deref(), Some("hello there"));
        assert_eq!(view.copy_text(1).as_deref(), Some("an answer"));
    }

    #[test]
    fn the_leaf_stays_visible_even_when_it_is_a_tool_call() {
        let entries = vec![msg("u", None, "user", "hello"), tool_call("call", Some("u"), "t1")];
        let (view, selected) = Rows::new(Tree::from_wire(&wire(entries, Some("call"))), FilterMode::Default);
        assert_eq!(view.len(), 2);
        assert_eq!(selected, 1);
    }

    #[test]
    fn the_other_modes_filter_as_pi_does() {
        let entries = vec![
            msg("u", None, "user", "hello"),
            msg("t", Some("u"), "toolResult", "output"),
            msg("a", Some("t"), "assistant", "answer"),
        ];
        let tree = || Tree::from_wire(&wire(entries.clone(), Some("a")));
        let (user_only, _) = Rows::new(tree(), FilterMode::UserOnly);
        assert_eq!(user_only.len(), 1);
        let (no_tools, _) = Rows::new(tree(), FilterMode::NoTools);
        assert_eq!(no_tools.len(), 2, "every message but the tool result");
        let (labeled, _) = Rows::new(tree(), FilterMode::LabeledOnly);
        assert_eq!(labeled.len(), 0);
    }

    #[test]
    fn a_fold_hides_a_subtree_until_it_is_unfolded() {
        let entries = vec![
            msg("a", None, "user", "root"),
            msg("b", Some("a"), "assistant", "left"),
            msg("c", Some("b"), "assistant", "left-left"),
            msg("d", Some("a"), "assistant", "right"),
        ];
        let (mut view, _) = Rows::new(Tree::from_wire(&wire(entries, Some("c"))), FilterMode::Default);
        assert!(view.is_foldable("a"));
        view.fold("a", Some("a"));
        let ids: Vec<&str> = (0..view.len()).filter_map(|index| view.node_id(index)).collect();
        assert_eq!(ids, ["a"]);
        view.unfold("a", Some("a"));
        assert_eq!(view.len(), 4);
    }

    #[test]
    fn a_search_ands_its_tokens_over_the_entries_own_text() {
        let entries = vec![
            msg("u", None, "user", "please fix the parser"),
            msg("a", Some("u"), "assistant", "the parser is fixed"),
        ];
        let (mut view, _) = Rows::new(Tree::from_wire(&wire(entries, Some("a"))), FilterMode::Default);
        view.set_query("parser fixed".into(), Some("a"));
        assert_eq!(view.len(), 1, "both tokens must appear in one entry");
        view.set_query("parser".into(), Some("a"));
        assert_eq!(view.len(), 2);
    }

    #[test]
    fn a_tool_result_row_names_the_call_that_issued_it() {
        let entries = vec![
            msg("u", None, "user", "read it"),
            json!({
                "id": "call", "parentId": "u", "type": "message", "timestamp": "2026-12-04T00:00:00Z",
                "message": { "role": "assistant", "content": [
                    { "type": "toolCall", "id": "t1", "name": "read",
                      "arguments": { "path": "/tmp/a.ts", "offset": 10, "limit": 5 } }
                ] },
            }),
            json!({
                "id": "result", "parentId": "call", "type": "message", "timestamp": "2026-12-04T00:00:00Z",
                "message": { "role": "toolResult", "toolCallId": "t1", "toolName": "read",
                    "content": [{ "type": "text", "text": "the file" }] },
            }),
        ];
        let (view, _) = Rows::new(Tree::from_wire(&wire(entries, Some("result"))), FilterMode::All);
        // The tool-call-only assistant row is hidden in every mode, so the result is the second row.
        assert_eq!(view.len(), 2);
        let text: String = view.display(1).iter().map(|segment| segment.text.clone()).collect();
        assert!(text.starts_with("[read: "), "names the call, not the output: {text}");
        assert!(text.ends_with(":10-14]"), "and keeps pi's line range: {text}");
    }

    #[test]
    fn a_pick_copy_text_is_the_whole_message() {
        let entries = vec![
            msg("u", None, "user", "hello there"),
            msg("a", Some("u"), "assistant", "an answer"),
        ];
        let (view, _) = Rows::new(Tree::from_wire(&wire(entries, Some("a"))), FilterMode::Default);
        assert_eq!(view.copy_text(0).as_deref(), Some("hello there"));
        assert_eq!(view.copy_text(1).as_deref(), Some("an answer"));
    }

    #[test]
    fn the_filter_cycle_walks_pis_order_both_ways() {
        assert_eq!(FilterMode::Default.next(), FilterMode::NoTools);
        assert_eq!(FilterMode::All.next(), FilterMode::Default);
        assert_eq!(FilterMode::Default.previous(), FilterMode::All);
        assert_eq!(FilterMode::All.tag(), " [all]");
        assert_eq!(FilterMode::Default.tag(), "");
    }

    #[test]
    fn a_labeled_row_is_the_labeled_mode_and_the_active_path_is_the_leafs_chain() {
        let wire = json!({
            "tree": [{
                "entry": { "id": "u", "parentId": null, "type": "message", "timestamp": "2026-12-04T00:00:00Z",
                    "message": { "role": "user", "content": [{ "type": "text", "text": "hi" }] } },
                "children": [{
                    "entry": { "id": "b", "parentId": "u", "type": "message", "timestamp": "2026-12-04T00:00:00Z",
                        "message": { "role": "assistant", "content": [{ "type": "text", "text": "answer" }] } },
                    "children": [],
                    "label": "the good one",
                    "labelTimestamp": "2026-12-04T10:00:00Z",
                }],
            }],
            "leafId": "b",
        });
        let tree = Tree::from_wire(&wire);
        let (view, _) = Rows::new(tree, FilterMode::LabeledOnly);
        assert_eq!(view.len(), 1);
        assert_eq!(view.label(0), Some("the good one"));
        assert!(view.label_timestamp(0).is_some());
        assert!(view.tree().is_on_active_path("b") && view.tree().is_on_active_path("u"));
    }

    #[test]
    fn a_leaf_timestamp_formats_as_a_time_today() {
        let stamp = "2026-12-04T10:00:00Z";
        let text = format_label_timestamp(stamp);
        assert!(text.len() <= 18, "a label time is short: {text}");
        assert!(!text.is_empty());
    }
}
