//! A bench links this crate from outside, so the few private items it needs
//! to build an `App` and drive its input get a public door here.

use std::sync::Arc;

use pi_config::UiConfig;
use pi_providers::{Model, ModelPricing};
use pi_storage::StateDir;
use tokio::sync::mpsc::unbounded_channel;

use crate::OpenSession;
use crate::app::App;
use crate::components::streaming_content::StreamingContent;
use crate::components::tool_display::{RoleStyle, assistant_style, thinking_style};
use crate::storage_writer::StorageWriter;
use crate::styled::{SnapshotSpan, SpanStyle};
use crate::text_buffer::{Decoration, Mark, VirtTextPos};

const CWD: &str = "/tmp";
const INPUT_HISTORY_SIZE: usize = 100;
const PLUGIN: &str = "bench";
const PROVIDER: &str = "anthropic";
const MARK_LEN: usize = 6;
const KIND_EVERY: usize = 10;
const GHOST: &str = "ghost";
const STYLE: &str = "bold";
const LANG: &str = "rust";
const INSTANT_REVEAL: u64 = 0;
const MODEL_ID: &str = "bench-model";
const CONTEXT_WINDOW: u32 = 200_000;
const MAX_TOKENS: u32 = 8_192;

/// No host and no driver, so the numbers are the UI's own work. The model is a stand-in with the wire's
/// shape — the bench renders, it never asks the host what a model costs. {storage} should be a scratch dir,
/// because the fresh session takes a claim in it.
pub fn app(storage: StateDir) -> App {
    let model = bench_model();
    let tab = OpenSession::fresh(&model.spec(), CWD, &storage);
    let writer = Arc::new(StorageWriter::new(storage.clone(), unbounded_channel().0));
    App::new(
        &model,
        tab,
        storage,
        Arc::default(),
        Arc::default(),
        writer,
        UiConfig::default(),
        INPUT_HISTORY_SIZE,
        Arc::from([]),
    )
}

fn bench_model() -> Model {
    Model {
        provider: PROVIDER.into(),
        id: MODEL_ID.into(),
        name: MODEL_ID.into(),
        api: None,
        context_window: CONTEXT_WINDOW,
        max_tokens: MAX_TOKENS,
        pricing: ModelPricing::default(),
        input: vec![pi_providers::model::InputModality::Text],
        reasoning: false,
        thinking_level_map: Default::default(),
    }
}

pub fn input_value(app: &App) -> &str {
    app.input_box.buffer.value()
}

/// Lands a whole prompt the way a restored draft does, with the caret at its
/// end.
pub fn set_input(app: &mut App, text: &str) {
    app.input_box.set_input(text);
}

/// Spreads {count} marks evenly over the input, as one namespace.
/// Most are highlights, and one in ten each is inline virtual text, end of
/// line virtual text, or a `lang` range, so every kind is drawn and the
/// inline ones take part in wrapping.
pub fn decorate(app: &mut App, count: usize) {
    let text = app.input_box.buffer.value();
    let virt = |pos| {
        Arc::new(Decoration {
            virt_text: vec![SnapshotSpan {
                text: GHOST.into(),
                style: SpanStyle::Named(STYLE.into()),
            }],
            virt_text_pos: pos,
            ..Decoration::default()
        })
    };
    let looks = [
        virt(VirtTextPos::Inline),
        virt(VirtTextPos::Eol),
        Arc::new(Decoration {
            lang: Some(LANG.into()),
            ..Decoration::default()
        }),
        Arc::new(styled()),
    ];
    let marks = (0..count)
        .map(|i| {
            let start = text.floor_char_boundary(i * text.len() / count);
            let look = &looks[(i % KIND_EVERY).min(looks.len() - 1)];
            let stop = text.floor_char_boundary((start + MARK_LEN).min(text.len()));
            Mark {
                start,
                stop: (look.virt_text.is_empty() && stop > start).then_some(stop),
                decoration: Arc::clone(look),
            }
        })
        .collect();
    let version = app.input_box.buffer.version();
    app.input_box
        .set_marks(version, PLUGIN, PLUGIN, marks)
        .expect("marks fit the input");
}

fn styled() -> Decoration {
    Decoration {
        hl: Some(SpanStyle::Named(STYLE.into())),
        ..Decoration::default()
    }
}

pub fn set_cursor(app: &mut App, line: usize, x: usize) {
    app.input_box.buffer.set_cursor(line, x);
}

/// A reply as the transcript streams it. The typewriter shows each push at
/// once, so the numbers are the render work alone.
pub struct LiveMessage(StreamingContent);

impl LiveMessage {
    pub fn text() -> Self {
        Self::styled(assistant_style())
    }

    pub fn thinking() -> Self {
        Self::styled(thinking_style())
    }

    fn styled(style: RoleStyle) -> Self {
        Self(StreamingContent::new(
            style.label,
            style.text_style,
            style.label_style(),
            INSTANT_REVEAL,
        ))
    }

    pub fn push(&mut self, text: &str) {
        self.0.push(text);
    }

    /// Lines of the whole message, the way a reply is drawn.
    pub fn render(&mut self, width: u16) -> usize {
        self.0.render_lines(width).len()
    }

    /// Lines of the collapsed tail, the way live thinking is drawn.
    pub fn render_tail(&mut self, rows: usize, width: u16) -> usize {
        self.0.render_tail(rows, width).map_or(0, <[_]>::len)
    }
}
