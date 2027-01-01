//! Read token counts from the latest provider call. Separately count text
//! observed by HydraDek without saving tool output or inspecting session files.
use super::*;

// Older Claude builds ignore "summary" and can perform full token counting.
// Request a local summary only on versions that implement the option.
pub(super) fn local_summary_supported(version: &str) -> bool {
    let mut parts = version.split('.').take(3).map(|s| s.parse::<u32>());
    matches!((parts.next(),parts.next(),parts.next()),
        (Some(Ok(a)), Some(Ok(b)), Some(Ok(c))) if (a,b,c) >= (2,1,257))
}

impl ContextUsage {
    pub(super) fn compacted(&mut self) {
        *self = Self {
            limit: self.limit,
            ..Self::default()
        };
    }

    pub(super) fn codex_usage(&mut self, usage: &Value) {
        let last = &usage["last"];
        self.used = last["totalTokens"].as_u64();
        let input = last["inputTokens"].as_u64();
        self.output = last["outputTokens"].as_u64().filter(|&n| {
            self.used
                .is_some_and(|total| total >= n && input.is_none_or(|i| i == total - n))
        });
        // Cache hits are a subset of input. Reasoning is already in output.
        self.cached = last["cachedInputTokens"].as_u64().filter(|&n| {
            self.used
                .is_some_and(|total| n <= total - self.output.unwrap_or(0))
                && input.is_none_or(|i| n <= i)
        });
        if let Some(limit) = usage["modelContextWindow"].as_u64().filter(|n| *n > 0) {
            self.limit = Some(limit);
        }
    }

    pub(super) fn claude_summary(&mut self, summary: &Value) {
        if let Some(limit) = summary["maxTokens"].as_u64().filter(|n| *n > 0) {
            self.limit = Some(limit);
        }
        // A response to our startup probe may arrive after a newer API call.
        if self.used.is_none() {
            self.claude_usage(&summary["apiUsage"]);
        }
    }

    pub(super) fn claude_window(&mut self, models: &Value, name: &str) {
        let Some(models) = models.as_object() else {
            return;
        };
        // An alias may differ from the resolved ID in the billing ledger.
        // Never pick an arbitrary window when multiple models were billed.
        let row = models
            .get(name)
            .or_else(|| models.get(name.trim_end_matches("[1m]")))
            .or_else(|| {
                if models.len() == 1 {
                    models.values().next()
                } else {
                    None
                }
            });
        if let Some(limit) = row
            .and_then(|m| m["contextWindow"].as_u64())
            .filter(|n| *n > 0)
        {
            self.limit = Some(limit);
        }
    }

    pub(super) fn claude_usage(&mut self, usage: &Value) {
        // Claude's final usage sums several calls. Use the last assistant
        // input, including cache creation, matching the board's TOK meter.
        if let Some(input) = usage["input_tokens"].as_u64() {
            let cached = usage["cache_read_input_tokens"].as_u64();
            let used = input
                .saturating_add(cached.unwrap_or(0))
                .saturating_add(usage["cache_creation_input_tokens"].as_u64().unwrap_or(0));
            // Local CLI commands and synthetic messages report placeholder zeros.
            if used > 0 {
                self.cached = cached;
                self.output = None;
                self.used = Some(used);
            }
        }
    }

    pub(super) fn prompt(&mut self, bytes: usize, attachments: usize) {
        let stats = self.observed.get_or_insert_default();
        stats.prompts = stats.prompts.saturating_add(bytes as u64);
        stats.attachments = stats.attachments.saturating_add(attachments as u64);
    }

    pub(super) fn reply(&mut self, bytes: usize) {
        let stats = self.observed.get_or_insert_default();
        stats.replies = stats.replies.saturating_add(bytes as u64);
    }

    pub(super) fn tool(&mut self, content: &Value) {
        let bytes = if let Some(parts) = content.as_array() {
            parts.iter().map(|part| text(&part["text"]).len()).sum()
        } else {
            text(content).len()
        };
        let stats = self.observed.get_or_insert_default();
        stats.results = stats.results.saturating_add(1);
        stats.tools = stats.tools.saturating_add(bytes as u64);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn claude_uses_local_summary_and_a_single_unambiguous_window() {
        for version in ["", "2.1.256", "unknown"] {
            assert!(!local_summary_supported(version));
        }
        assert!(local_summary_supported("2.1.257"));
        let mut c = ContextUsage::default();
        c.claude_summary(&json!({"maxTokens":200000,"totalTokens":5,"apiUsage":{"input_tokens":80,"cache_creation_input_tokens":20,"cache_read_input_tokens":500}}));
        assert_eq!(c.used.zip(c.limit), Some((600, 200000)));
        c.claude_usage(&json!({"input_tokens":0}));
        c.claude_window(
            &json!({"a":{"contextWindow":2},"b":{"contextWindow":3}}),
            "alias",
        );
        assert_eq!(c.used.zip(c.limit), Some((600, 200000)));
        c.claude_window(&json!({"resolved":{"contextWindow":1000000}}), "alias");
        assert_eq!(c.limit, Some(1000000));
    }

    #[test]
    fn scoped_specialist_prompts_use_fewer_observed_bytes() {
        use crate::{data::Specialty::*, workflow};
        for operation in [Coder, Tester, Reviewer, Planner] {
            let mut old = ContextUsage::default();
            old.prompt(workflow::SHARED.len() + workflow::ROLES.len(), 0);
            let mut scoped = ContextUsage::default();
            scoped.prompt(workflow::SHARED.len() + workflow::role(operation).len(), 0);
            assert!(scoped.observed.unwrap().prompts < old.observed.unwrap().prompts);
        }
    }
    #[test]
    fn readings_use_one_request_and_clear_on_compaction() {
        let mut c = ContextUsage::default();
        c.prompt(400, 1);
        c.tool(&json!([{"type":"text","text":"okay"}, {"type":"image","data":"private"}]));
        c.reply(39);
        c.codex_usage(&json!({"total":{"totalTokens":8000}, "last":{
            "inputTokens":1200,"outputTokens":300,"cachedInputTokens":800,
            "reasoningOutputTokens":200,"totalTokens":1500},"modelContextWindow":16000}));
        assert_eq!(
            (c.used, c.cached, c.output),
            (Some(1500), Some(800), Some(300))
        );
        assert_eq!(c.observed.unwrap().tools, 4);
        c.codex_usage(&json!({"last":{"totalTokens":500,"cachedInputTokens":1800}}));
        assert_eq!((c.used, c.cached, c.output), (Some(500), None, None));
        c.compacted();
        assert_eq!(
            c,
            ContextUsage {
                limit: Some(16000),
                ..Default::default()
            }
        );
        c.claude_usage(&json!({"input_tokens":120,"output_tokens":900,
            "cache_creation_input_tokens":20,"cache_read_input_tokens":500}));
        assert_eq!((c.used, c.cached, c.output), (Some(640), Some(500), None));
    }
}
