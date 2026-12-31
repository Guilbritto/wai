//! Per-session context size: a 1M Claude session loads and forks with this `_meta`.

use gpui_kit::*;

use super::choices::Choice;
use super::model::TurnState;
use super::view::{ChatEvent, ChatSession};

/// The `_meta` that lifts the user's `CLAUDE_CODE_DISABLE_1M_CONTEXT` for one session (flag
/// settings win over the user's) and keeps idle compaction off until 1M. `None` for 200k.
pub(crate) fn context_meta(long: bool) -> Option<wai_agent::Meta> {
    let meta = serde_json::json!({"claudeCode": {"options": {
        "settings": {"env": {"CLAUDE_CODE_DISABLE_1M_CONTEXT": "0"}},
        "env": {"CLAUDE_CODE_IDLE_COMPACT_MIN_TOKENS": "1000000"}
    }}});
    match meta {
        serde_json::Value::Object(map) if long => Some(map),
        _ => None,
    }
}

/// The context size's id among the box's choices.
pub(super) const CONTEXT: &str = "context";

/// Its values, 200k first: `SIZES[long as usize]`.
pub(super) const SIZES: [&str; 2] = ["200k", "1M"];

impl ChatSession {
    /// Claude's context size, one of the box's choices. Not before the agent said the others: they
    /// come together.
    pub(super) fn context_choice(&self) -> Option<Choice> {
        let locked = self.context_locked();
        let early = locked && self.model.config.is_empty();
        (self.agent == "claude" && !early).then(|| Choice {
            id: CONTEXT.into(),
            name: "Context size".into(),
            values: SIZES.map(|size| (size.into(), size.into())).into(),
            current: Some(SIZES[self.long_context as usize].into()),
            locked: locked.then_some("Not during a turn"),
            note: None,
            quiet: true,
        })
    }

    /// Runs this session at 1M (`long`) or 200k: the agent loads it again, history and all, with
    /// or without `context_meta`. Not while a turn or a load runs.
    pub(crate) fn set_long_context(
        &mut self,
        long: bool,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if long == self.long_context || self.context_locked() {
            return;
        }
        self.long_context = long;
        self.retake = true;
        cx.emit(ChatEvent::ContextChanged);
        self.load(false, window, cx);
    }

    /// A turn or a load is running: the size stays.
    pub(crate) fn context_locked(&self) -> bool {
        matches!(self.model.state, TurnState::Working | TurnState::NeedsYou)
    }
}

#[cfg(test)]
mod tests {
    use super::context_meta;

    #[test]
    fn only_one_million_carries_a_meta() {
        assert_eq!(context_meta(false), None);
        let meta = serde_json::Value::Object(context_meta(true).unwrap());
        let expected = serde_json::json!({"claudeCode": {"options": {
            "settings": {"env": {"CLAUDE_CODE_DISABLE_1M_CONTEXT": "0"}},
            "env": {"CLAUDE_CODE_IDLE_COMPACT_MIN_TOKENS": "1000000"}
        }}});
        assert_eq!(meta, expected);
    }
}
