//! Only provider failures may interrupt a run for sign-in. Messages from the
//! model, tool output and authentication errors from MCP servers are data.
use super::*;

#[derive(Debug)]
pub(super) struct Expired;
impl std::fmt::Display for Expired {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("Provider sign-in required")
    }
}

#[derive(Debug)]
pub(super) struct Deferred(pub String, pub String);
impl std::fmt::Display for Deferred {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(
            f,
            "{} sign-in deferred. HydraDek will retry this assignment after sign-in. Leave it pending. Do not ask for credentials, retry it or change providers.",
            self.1
        )
    }
}

fn auth_error(error: &Value) -> bool {
    if error.is_null() {
        return false;
    }
    let value = error.to_string().to_ascii_lowercase();
    if [
        "mcp server",
        "invalid_api_key",
        "invalid api key",
        "permission denied",
        "rate_limit",
        "insufficient_quota",
    ]
    .iter()
    .any(|t| value.contains(t))
    {
        return false;
    }
    [
        "oauth session expired",
        "authentication_failed",
        "authentication_error",
        "refresh_token_reused",
        "refresh_token_expired",
        "refresh_token_invalidated",
        "refresh token has expired",
        "your refresh token",
        "token_expired",
        "invalid_grant",
        "session has expired",
        "please log in again",
        "please run /login",
        "not logged in",
        "401 unauthorized",
        "\"unauthorized\"",
        "\"httpstatuscode\":401",
        "\"status\":401",
        "\"status_code\":401",
    ]
    .iter()
    .any(|t| value.contains(t))
}

pub(super) fn rejected(v: &Value, claude: bool) -> bool {
    if claude {
        if !v["parent_tool_use_id"].is_null() {
            return false;
        }
        return match text(&v["type"]) {
            "assistant" => auth_error(&v["error"]),
            "result" if v["is_error"] == true => {
                v["api_error_status"] == 401 || auth_error(&v["result"]) || auth_error(&v["errors"])
            }
            _ => false,
        };
    }
    let params = &v["params"];
    match text(&v["method"]) {
        "" if v["id"].as_u64().is_some_and(|id| id <= 3) => auth_error(&v["error"]),
        "error" if params["willRetry"] != true => auth_error(&params["error"]),
        "turn/completed" if params["turn"]["status"] == "failed" => {
            auth_error(&params["turn"]["error"])
        }
        _ => false,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn only_terminal_provider_failures_trigger_login() {
        let expired = "Failed to authenticate: OAuth session expired and could not be refreshed";
        assert!(rejected(
            &json!({"type":"result","is_error":true,"result":expired}),
            true
        ));
        assert!(rejected(
            &json!({"type":"assistant","error":"authentication_failed"}),
            true
        ));
        assert!(rejected(
            &json!({"id":3,"error":{"message":"Your refresh token has expired"}}),
            false
        ));
        assert!(rejected(
            &json!({"method":"turn/completed","params":{"turn":{"status":"failed","error":{"codexErrorInfo":{"httpConnectionFailed":{"httpStatusCode":401}}}}}}),
            false
        ));
        assert!(!rejected(
            &json!({"type":"assistant","message":{"content":[{"text":expired}]}}),
            true
        ));
        assert!(!rejected(&json!({"type":"result","result":expired}), true));
        assert!(!rejected(
            &json!({"method":"error","params":{"willRetry":true,"error":{"message":expired}}}),
            false
        ));
        assert!(!rejected(
            &json!({"method":"item/completed","params":{"item":{"error":expired}}}),
            false
        ));
        for reason in [
            "Invalid API key",
            "MCP server 401 Unauthorized",
            "quota exceeded",
            "Tool failed",
            "permission denied",
        ] {
            assert!(!rejected(
                &json!({"type":"result","is_error":true,"result":reason}),
                true
            ));
        }
    }
}
