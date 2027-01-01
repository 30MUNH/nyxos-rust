//! Only classify diagnostics from the provider transport, never chat or tool output.
use crate::model::{AccessIssue, Provider};
use anyhow::Result;
use serde_json::Value;
use std::fmt;

impl fmt::Display for AccessIssue {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.label())
    }
}
impl std::error::Error for AccessIssue {}

impl AccessIssue {
    pub fn guidance(self, provider: Provider, key_env: &str) -> String {
        if matches!(self, Self::Forbidden | Self::Permission) {
            return t!(
                "Check that the account or key can use this model, project and organization.",
                "Kiểm tra quyền dùng model, dự án và tổ chức của tài khoản hoặc khóa."
            )
            .into();
        }
        match provider {
            Provider::Api(_) if key_env.is_empty() => {
                t!("If the server needs a key, open AI connections → Edit key variable and enter the environment variable name.", "Nếu máy chủ yêu cầu khóa, vào Kết nối AI → Sửa biến khóa và nhập tên biến môi trường.").into()
            }
            Provider::Api(_) => tf!("Check or replace the key in {key_env}, then reopen NyxOS from the updated environment.", "Kiểm tra hoặc thay khóa trong biến {key_env}, rồi mở lại NyxOS từ môi trường đã cập nhật."
            ),
            Provider::Plugin(_) => {
                t!("Sign in with the agent's own CLI, or update the key in the adapter configuration.", "Đăng nhập bằng CLI của agent, hoặc cập nhật khóa trong cấu hình adapter.").into()
            }
            _ if self.key_problem() => {
                t!("Check the API key used by the CLI, then reopen NyxOS.", "Kiểm tra khóa API dùng cho CLI rồi mở lại NyxOS.").into()
            }
            Provider::Codex | Provider::Claude => {
                let command = if provider == Provider::Codex { "codex login" } else { "claude auth login" };
                let mut help = tf!("Run {command} in a terminal to sign in again.", "Chạy {command} trong Terminal để đăng nhập lại.");
                if self == Self::Unauthorized {
                    help.push_str(t!(" If you use an API key, check the CLI's key.", " Nếu dùng khóa API, kiểm tra khóa của CLI."));
                }
                help
            }
        }
    }

    pub(crate) fn key_problem(self) -> bool {
        matches!(self, Self::MissingKey | Self::InvalidKey | Self::ExpiredKey)
    }

    pub fn message(self, provider: Provider, key_env: &str) -> String {
        format!(
            "{} · {}. {}",
            provider.label(),
            self.label(),
            self.guidance(provider, key_env)
        )
    }
}

// Keep the underlying type for the queue and replace any untrusted diagnostic text.
pub(crate) fn explain(error: anyhow::Error, provider: Provider, key_env: &str) -> anyhow::Error {
    match error.downcast_ref::<AccessIssue>() {
        Some(&issue) => anyhow::Error::new(issue).context(issue.message(provider, key_env)),
        None => error,
    }
}

pub(crate) fn diagnostic(message: &str) -> Option<AccessIssue> {
    use AccessIssue::*;
    let message = message.trim();
    let lower = message[..message.floor_char_boundary(2048)].to_ascii_lowercase();
    let text = lower
        .trim_start_matches("error: ")
        .trim_start_matches("api error: ")
        .trim_start_matches("unexpected status ")
        .trim_start_matches("http ");
    match text {
        "401" | "unauthorized" | "unauthenticated" => return Some(Unauthorized),
        "403" | "forbidden" => return Some(Forbidden),
        "permission_error" | "permission_denied" | "access_denied" | "insufficient_permissions" => {
            return Some(Permission);
        }
        "authentication_error"
        | "authentication_failed"
        | "auth_error"
        | "auth_required"
        | "authentication_required"
        | "auth_expired"
        | "token_revoked"
        | "login_required"
        | "not_authenticated"
        | "invalid_token"
        | "token_expired"
        | "session_expired"
        | "refresh_token_reused"
        | "refresh_token_expired"
        | "refresh_token_invalidated"
        | "invalid_grant"
        | "invalid_authentication" => return Some(Login),
        "api_key_expired" | "expired_api_key" | "expired_key" => return Some(ExpiredKey),
        "invalid_api_key" | "invalid_x_api_key" | "api_key_invalid" | "api_key_revoked"
        | "invalid_key" => return Some(InvalidKey),
        "missing_api_key" => return Some(MissingKey),
        _ => {}
    }
    if text.starts_with("401 ") || text.starts_with("401:") {
        return Some(Unauthorized);
    }
    if text.starts_with("403 ") || text.starts_with("403:") {
        return Some(Forbidden);
    }
    if text.starts_with("missing api key") || text.starts_with("no api key provided") {
        return Some(MissingKey);
    }
    if [
        "api key expired",
        "api key has expired",
        "your api key has expired",
        "expired api key",
    ]
    .iter()
    .any(|prefix| text.starts_with(prefix))
    {
        return Some(ExpiredKey);
    }
    if [
        "invalid api key",
        "invalid x-api-key",
        "incorrect api key",
        "your api key is invalid",
        "your api key has been revoked",
        "api key not valid",
    ]
    .iter()
    .any(|phrase| text.starts_with(phrase))
    {
        return Some(InvalidKey);
    }
    if [
        "not logged in",
        "please run /login",
        "please log in",
        "please sign in",
        "login required",
        "authentication required",
        "your session has expired",
        "your refresh token has expired",
        "your access token has expired",
        "your authentication token has expired",
        "your access token could not be refreshed",
        "invalid authentication credentials",
        "invalid bearer token",
        "invalid oauth token",
        "you are not authenticated",
        "token has expired",
        "failed to refresh token",
        "failed to refresh access token",
        "oauth token has expired",
        "session expired",
        "authentication failed",
        "you are not logged in",
        "requires chatgpt authentication",
    ]
    .iter()
    .any(|phrase| text.starts_with(phrase))
        || text.contains("please log out and sign in again")
        || text.contains("please run codex login")
        || text.contains("please run `codex login`")
        || text.contains("please run claude auth login")
    {
        return Some(Login);
    }
    None
}

pub(crate) fn issue(value: &Value) -> Option<AccessIssue> {
    fn parse(value: &Value, depth: u8) -> Option<AccessIssue> {
        if depth > 4 {
            return None;
        }
        match value {
            Value::String(text) => diagnostic(text),
            Value::Number(number) => match number.as_u64()? {
                401 => Some(AccessIssue::Unauthorized),
                403 => Some(AccessIssue::Forbidden),
                _ => None,
            },
            Value::Array(rows) => rows.iter().take(8).find_map(|item| parse(item, depth + 1)),
            Value::Object(obj) => [
                "httpStatusCode",
                "status_code",
                "status",
                "code",
                "codexErrorInfo",
                "type",
                "error",
                "data",
                "httpConnectionFailed",
                "responseStreamConnectionFailed",
                "responseStreamDisconnected",
                "responseTooManyFailedAttempts",
                "reason",
                "details",
                "subtype",
                "message",
            ]
            .iter()
            .filter_map(|key| parse(obj.get(*key)?, depth + 1))
            // A precise key error can accompany a generic authentication status.
            .max_by_key(|reason| match reason {
                AccessIssue::ExpiredKey => 3,
                AccessIssue::InvalidKey | AccessIssue::MissingKey => 2,
                AccessIssue::Unauthorized | AccessIssue::Forbidden => 1,
                _ => 0,
            }),
            _ => None,
        }
    }
    parse(value, 0)
}

pub(crate) fn check(value: &Value) -> Result<()> {
    if let Some(reason) = issue(value) {
        return Err(reason.into());
    }
    Ok(())
}

pub(crate) fn claude(row: &Value) -> Result<()> {
    if !row["parent_tool_use_id"].is_null() {
        return Ok(());
    }
    match row["type"].as_str() {
        Some("assistant" | "auth_status" | "system") if !row["error"].is_null() => {
            check(&row["error"])?;
        }
        Some("control_response") if row["response"]["subtype"] == "error" => {
            check(&row["response"])?
        }
        Some("result") if row["is_error"] == true || row["subtype"] != "success" => {
            check(row)?;
            check(&row["result"])?;
            for error in row["errors"].as_array().into_iter().flatten().take(12) {
                check(error)?;
            }
        }
        Some("error") => check(row)?,
        _ => {}
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn recognizes_provider_failures_only() {
        use AccessIssue::*;
        for (payload, expected) in [
            (
                json!({"codexErrorInfo":{"responseStreamConnectionFailed":{"httpStatusCode":401}}}),
                Unauthorized,
            ),
            (
                json!({"data":{"codexErrorInfo":{"responseTooManyFailedAttempts":{"httpStatusCode":403}}}}),
                Forbidden,
            ),
            (json!({"type":"permission_error"}), Permission),
            (
                json!({"details":[{"reason":"API_KEY_INVALID"}]}),
                InvalidKey,
            ),
            (
                json!({"message":"Your access token could not be refreshed. Please log out and sign in again."}),
                Login,
            ),
            (
                json!({"message":"Not logged in · Please run /login"}),
                Login,
            ),
            (json!({"code":"API_KEY_EXPIRED"}), ExpiredKey),
        ] {
            assert_eq!(issue(&payload), Some(expected));
        }
        for payload in [
            json!({"type":"assistant","message":{"content":[{"text":"Not logged in · Please run /login"}]}}),
            json!({"type":"user","message":{"content":[{"type":"tool_result","is_error":true,"content":"HTTP 403"}]}}),
            json!({"type":"assistant","parent_tool_use_id":"child","error":"authentication_failed"}),
            json!({"type":"result","subtype":"success","is_error":false,"result":"API Error: 401 Unauthorized"}),
            json!({"type":"result","is_error":true,"error":"rate_limit_error","result":"Your access token has 15 minutes remaining"}),
        ] {
            assert!(claude(&payload).is_ok());
        }
        for payload in [
            json!({"type":"result","subtype":"error_during_execution","errors":["API Error: 401 Unauthorized"]}),
            json!({"type":"control_response","response":{"subtype":"error","error":"invalid_api_key"}}),
            json!({"type":"auth_status","error":"invalid_grant"}),
        ] {
            assert!(claude(&payload).unwrap_err().is::<AccessIssue>());
        }
        for status in [429, 503] {
            let response = json!({"status":status,"body":{"error":{"message":"Invalid API key"}}});
            assert!(
                !crate::api::response_body(&response)
                    .unwrap_err()
                    .is::<AccessIssue>()
            );
        }
        let response = json!({"status":401,"body":{"error":{"code":"api_key_expired"}}});
        assert_eq!(
            crate::api::response_body(&response)
                .unwrap_err()
                .downcast_ref::<AccessIssue>(),
            Some(&ExpiredKey)
        );
    }
}
