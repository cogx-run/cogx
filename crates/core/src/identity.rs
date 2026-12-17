use std::collections::HashMap;
use std::fmt;

use crate::contract::ErrorCode;
use crate::contract::InstanceState;
use crate::contract::PageConnectionId;
use crate::contract::PluginId;
use crate::contract::PluginMode;
use crate::contract::PluginName;
use crate::contract::SourceId;
use crate::contract::WorkspaceId;
use crate::error::CogxError;

pub const HOST_DOMAIN: &str = "cogx.localhost";
const TOKEN_BYTES: usize = 16;
const TOKEN_HEX_LEN: usize = 32;
const TOKEN_ISSUE_ATTEMPTS: usize = 8;
const HEX_DIGITS: &[u8; 16] = b"0123456789abcdef";

/// 实例令牌。
///
/// 只在内存中流转，不实现序列化；`Debug` 固定脱敏，避免误进日志。
#[derive(Clone, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct Token(String);

impl Token {
    pub fn generate() -> anyhow::Result<Self> {
        let mut bytes = [0u8; TOKEN_BYTES];
        // 使用系统安全随机源；失败直接当内部错误上抛，不降级。
        getrandom::fill(&mut bytes).map_err(|error| {
            CogxError::new(
                ErrorCode::Internal,
                format!("failed to read system random source: {error}"),
            )
        })?;
        Ok(Self::from_bytes(&bytes))
    }

    pub fn parse(value: &str) -> anyhow::Result<Self> {
        let bytes = value.as_bytes();
        if bytes.len() != TOKEN_HEX_LEN {
            return Err(CogxError::new(
                ErrorCode::InvalidArgument,
                "token must be 32 lowercase hex characters",
            )
            .into());
        }
        for byte in bytes {
            let valid = byte.is_ascii_digit() || (b'a'..=b'f').contains(byte);
            if !valid {
                return Err(CogxError::new(
                    ErrorCode::InvalidArgument,
                    "token must be 32 lowercase hex characters",
                )
                .into());
            }
        }
        Ok(Self(value.to_string()))
    }

    fn from_bytes(bytes: &[u8]) -> Self {
        let mut output = String::with_capacity(TOKEN_HEX_LEN);
        for byte in bytes {
            output.push(HEX_DIGITS[(byte >> 4) as usize] as char);
            output.push(HEX_DIGITS[(byte & 0x0f) as usize] as char);
        }
        Self(output)
    }

    pub fn as_str(&self) -> &str {
        &self.0
    }
}

impl fmt::Debug for Token {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter.write_str("Token(***)")
    }
}

/// 令牌表里保存的身份信息。
///
/// 宿主与插件共用同一套结构，不额外加角色字段；宿主令牌只有 `domain`，
/// 插件令牌填齐其余字段。
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TokenIdentity {
    pub domain: String,
    pub workspace_id: Option<WorkspaceId>,
    pub plugin_id: Option<PluginId>,
    pub source: Option<SourceId>,
    pub plugin_name: Option<PluginName>,
    pub mode: Option<PluginMode>,
    pub window_label: Option<String>,
}

impl TokenIdentity {
    pub fn host() -> Self {
        Self {
            domain: HOST_DOMAIN.to_string(),
            workspace_id: None,
            plugin_id: None,
            source: None,
            plugin_name: None,
            mode: None,
            window_label: None,
        }
    }
}

/// 运行实例：内存结构，不落盘、不序列化。
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RunningInstance {
    pub workspace_id: WorkspaceId,
    pub plugin_id: PluginId,
    pub source: SourceId,
    pub plugin_name: PluginName,
    pub mode: PluginMode,
    pub window_label: String,
    pub token: Token,
    pub page_connections: Vec<PageConnectionId>,
    pub started_at: i64,
    pub state: InstanceState,
}

impl RunningInstance {
    pub fn new(
        workspace_id: WorkspaceId,
        source: SourceId,
        plugin_name: PluginName,
        mode: PluginMode,
        window_label: String,
        token: Token,
        started_at: i64,
    ) -> Self {
        // 插件标识在这里一次拼好，运行期查询不再拆分 source 与 plugin_name。
        let plugin_id = PluginId::from_parts(&source, &plugin_name);
        Self {
            workspace_id,
            plugin_id,
            source,
            plugin_name,
            mode,
            window_label,
            token,
            page_connections: Vec::new(),
            started_at,
            state: InstanceState::Loading,
        }
    }

    pub fn mark_ready(&mut self) -> anyhow::Result<()> {
        self.state.transition(InstanceState::Ready)
    }
}

/// 令牌内存表：宿主与插件共用同一张表。
#[derive(Debug, Default)]
pub struct TokenTable {
    entries: HashMap<Token, TokenIdentity>,
}

impl TokenTable {
    pub fn new() -> Self {
        Self {
            entries: HashMap::new(),
        }
    }

    /// 生成新令牌并登记身份；撞 token 时重新生成。
    pub fn issue(&mut self, identity: TokenIdentity) -> anyhow::Result<Token> {
        for _ in 0..TOKEN_ISSUE_ATTEMPTS {
            let token = Token::generate()?;
            if self.entries.contains_key(&token) {
                continue;
            }
            self.entries.insert(token.clone(), identity.clone());
            return Ok(token);
        }
        Err(CogxError::new(ErrorCode::Internal, "failed to issue unique token").into())
    }

    pub fn lookup(&self, token: &Token) -> Option<&TokenIdentity> {
        self.entries.get(token)
    }

    /// 移除指定令牌；返回它是否原本存在。
    pub fn revoke(&mut self, token: &Token) -> bool {
        self.entries.remove(token).is_some()
    }

    /// 实例结束或被禁用时，按工作区与插件标识清掉对应令牌。
    pub fn revoke_instance(
        &mut self,
        workspace_id: &WorkspaceId,
        plugin_id: &PluginId,
    ) -> usize {
        let mut targets = Vec::new();
        for (token, identity) in &self.entries {
            let same_workspace = identity.workspace_id.as_ref() == Some(workspace_id);
            let same_plugin = identity.plugin_id.as_ref() == Some(plugin_id);
            if same_workspace && same_plugin {
                targets.push(token.clone());
            }
        }
        let mut removed = 0;
        for token in targets {
            if self.entries.remove(&token).is_some() {
                removed += 1;
            }
        }
        removed
    }

    pub fn len(&self) -> usize {
        self.entries.len()
    }

    pub fn is_empty(&self) -> bool {
        self.entries.is_empty()
    }
}

#[cfg(test)]
mod tests {
    use super::RunningInstance;
    use super::Token;
    use super::TokenIdentity;
    use super::TokenTable;
    use crate::contract::InstanceState;
    use crate::contract::PluginId;
    use crate::contract::PluginMode;
    use crate::contract::PluginName;
    use crate::contract::SourceId;
    use crate::contract::WorkspaceId;

    fn plugin_identity(
        workspace_id: WorkspaceId,
        plugin_name: PluginName,
        domain: &str,
    ) -> anyhow::Result<TokenIdentity> {
        let source = SourceId::local();
        let plugin_id = PluginId::from_parts(&source, &plugin_name);
        Ok(TokenIdentity {
            domain: domain.to_string(),
            workspace_id: Some(workspace_id),
            plugin_id: Some(plugin_id),
            source: Some(source),
            plugin_name: Some(plugin_name),
            mode: Some(PluginMode::Dock),
            window_label: Some("workspace-w-00".to_string()),
        })
    }

    fn parse_token(value: &str) -> anyhow::Result<Token> {
        Token::parse(value)
    }

    #[test]
    fn token_generates_32_lowercase_hex_chars() -> anyhow::Result<()> {
        let token = Token::generate()?;
        let value = token.as_str();
        assert_eq!(value.len(), 32);
        for byte in value.bytes() {
            assert!(byte.is_ascii_digit() || (b'a'..=b'f').contains(&byte));
        }
        assert_eq!(Token::parse(value)?, token);
        Ok(())
    }

    #[test]
    fn token_rejects_malformed_values() {
        assert!(Token::parse("").is_err());
        assert!(Token::parse("abc").is_err());
        assert!(Token::parse(&"0".repeat(31)).is_err());
        assert!(Token::parse(&"0".repeat(33)).is_err());
        assert!(Token::parse(&"G".repeat(32)).is_err());
        assert!(Token::parse(&"A".repeat(32)).is_err());
    }

    #[test]
    fn token_debug_redacts_secret() -> anyhow::Result<()> {
        let token = parse_token("0123456789abcdef0123456789abcdef")?;
        let debug = format!("{token:?}");
        assert_eq!(debug, "Token(***)");
        assert!(!debug.contains("0123456789"));
        Ok(())
    }

    #[test]
    fn running_instance_starts_loading_and_becomes_ready() -> anyhow::Result<()> {
        let workspace_id = WorkspaceId::parse("w-00")?;
        let source = SourceId::local();
        let plugin_name = PluginName::parse("my-tool")?;
        let token = parse_token("0123456789abcdef0123456789abcdef")?;
        let mut instance = RunningInstance::new(
            workspace_id,
            source,
            plugin_name,
            PluginMode::Dock,
            "workspace-w-00".to_string(),
            token,
            1765584000123,
        );

        assert_eq!(instance.plugin_id, PluginId::parse("local.my-tool")?);
        assert_eq!(instance.source.as_str(), "local");
        assert_eq!(instance.plugin_name.as_str(), "my-tool");
        assert_eq!(instance.state, InstanceState::Loading);
        assert!(instance.page_connections.is_empty());

        instance.mark_ready()?;
        assert_eq!(instance.state, InstanceState::Ready);
        // 重复握手保持 ready
        instance.mark_ready()?;
        assert_eq!(instance.state, InstanceState::Ready);
        Ok(())
    }

    #[test]
    fn token_table_issues_and_looks_up_host_and_plugin_tokens() -> anyhow::Result<()> {
        let mut table = TokenTable::new();
        assert!(table.is_empty());

        let host_token = table.issue(TokenIdentity::host())?;
        let host_identity = table.lookup(&host_token);
        assert!(host_identity.is_some());
        if let Some(identity) = host_identity {
            assert_eq!(identity.domain, "cogx.localhost");
            assert_eq!(identity.workspace_id, None);
            assert_eq!(identity.plugin_id, None);
        }

        let workspace_id = WorkspaceId::parse("w-00")?;
        let plugin_name = PluginName::parse("my-tool")?;
        let identity = plugin_identity(workspace_id.clone(), plugin_name, "my-tool.local.w-00.localhost")?;
        let plugin_token = table.issue(identity)?;
        assert_ne!(plugin_token, host_token);
        let plugin_identity = table.lookup(&plugin_token);
        assert!(plugin_identity.is_some());
        if let Some(identity) = plugin_identity {
            assert_eq!(identity.domain, "my-tool.local.w-00.localhost");
            assert_eq!(
                identity.plugin_id,
                Some(PluginId::parse("local.my-tool")?)
            );
        }
        assert_eq!(table.len(), 2);
        Ok(())
    }

    #[test]
    fn token_table_revokes_single_token() -> anyhow::Result<()> {
        let mut table = TokenTable::new();
        let host_token = table.issue(TokenIdentity::host())?;
        let workspace_id = WorkspaceId::parse("w-00")?;
        let plugin_name = PluginName::parse("my-tool")?;
        let identity = plugin_identity(
            workspace_id,
            plugin_name,
            "my-tool.local.w-00.localhost",
        )?;
        let plugin_token = table.issue(identity)?;

        assert!(table.revoke(&plugin_token));
        assert!(table.lookup(&plugin_token).is_none());
        assert!(table.lookup(&host_token).is_some());
        assert!(!table.revoke(&plugin_token));
        Ok(())
    }

    #[test]
    fn token_table_revoke_instance_keeps_host_and_other_plugins() -> anyhow::Result<()> {
        let mut table = TokenTable::new();
        let host_token = table.issue(TokenIdentity::host())?;

        let workspace_id = WorkspaceId::parse("w-00")?;
        let plugin_a = PluginName::parse("pet")?;
        let plugin_b = PluginName::parse("clock")?;
        let identity_a = plugin_identity(
            workspace_id.clone(),
            plugin_a.clone(),
            "pet.local.w-00.localhost",
        )?;
        let identity_b = plugin_identity(
            workspace_id.clone(),
            plugin_b.clone(),
            "clock.local.w-00.localhost",
        )?;
        let token_a = table.issue(identity_a)?;
        let token_b = table.issue(identity_b)?;

        let removed = table.revoke_instance(
            &workspace_id,
            &PluginId::from_parts(&SourceId::local(), &plugin_a),
        );
        assert_eq!(removed, 1);
        assert!(table.lookup(&token_a).is_none());
        assert!(table.lookup(&token_b).is_some());
        assert!(table.lookup(&host_token).is_some());
        assert_eq!(table.len(), 2);
        Ok(())
    }
}
