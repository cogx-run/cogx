// 本模块单元测试：覆盖令牌生成解析、统一令牌表的签发/定位/生命周期/连接与授权快照。

use super::Token;
use super::TokenIdentity;
use crate::contract::AuthRecord;
use crate::contract::PluginMode;
use crate::contract::PluginName;
use crate::contract::SourceId;
use crate::contract::WorkspaceId;

mod connections;
mod table;
mod token;

fn parse_token(value: &str) -> anyhow::Result<Token> {
    Token::parse(value)
}

fn plugin_identity(
    workspace_id: WorkspaceId,
    plugin_name: PluginName,
    mode: PluginMode,
    window_label: &str,
) -> anyhow::Result<TokenIdentity> {
    Ok(TokenIdentity::plugin(
        workspace_id,
        SourceId::local(),
        plugin_name,
        mode,
        window_label.to_string(),
    )
    .into_instance(1765584000123, AuthRecord::default()))
}
