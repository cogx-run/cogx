use serde::{Deserialize, Serialize};
use ts_rs::TS;

use crate::contract::ErrorCode;
use crate::error::CogxError;

/// 实例生命周期状态。
///
/// 令牌登记完成即为 `Loading`；`window.cogx` 握手通过后转 `Ready`。
/// `Ready` 是终态，页面重载/多页跳转只重复确认，不回退到 `Loading`。
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default, Serialize, Deserialize, TS)]
#[serde(rename_all = "lowercase")]
#[ts(export)]
pub enum InstanceState {
    #[default]
    Loading,
    Ready,
}

impl InstanceState {
    /// 状态只允许前进：loading 可进 ready，ready 是终态不可回退。
    pub fn can_transition_to(self, next: Self) -> bool {
        match (self, next) {
            (Self::Loading, Self::Loading) => true,
            (Self::Loading, Self::Ready) => true,
            (Self::Ready, Self::Ready) => true,
            (Self::Ready, Self::Loading) => false,
        }
    }

    /// 校验合法后原地切换状态；非法迁移返回参数错误且状态不变。
    pub fn transition(&mut self, next: Self) -> anyhow::Result<()> {
        if !self.can_transition_to(next) {
            return Err(CogxError::new(
                ErrorCode::InvalidArgument,
                format!("invalid instance state transition: {self:?} -> {next:?}"),
            )
            .into());
        }
        *self = next;
        Ok(())
    }
}

/// 页面连接标识，仅内存使用，单调递增。
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize, TS)]
#[serde(transparent)]
#[ts(export)]
pub struct PageConnectionId(pub u64);

// ============================================================================
// 单元测试
// ============================================================================

// ============================================================================
// 单元测试
// ============================================================================

#[cfg(test)]
mod tests {
    use super::InstanceState;
    use super::PageConnectionId;

    // 覆盖：实例状态序列化为小写文本，未知值反序列化失败。
    #[test]
    fn instance_state_serializes_lowercase() -> anyhow::Result<()> {
        assert_eq!(InstanceState::default(), InstanceState::Loading);
        assert_eq!(
            serde_json::to_string(&InstanceState::Loading)?,
            "\"loading\""
        );
        assert_eq!(serde_json::to_string(&InstanceState::Ready)?, "\"ready\"");
        assert_eq!(
            serde_json::from_str::<InstanceState>("\"ready\"")?,
            InstanceState::Ready
        );
        assert!(serde_json::from_str::<InstanceState>("\"ended\"").is_err());
        Ok(())
    }

    // 覆盖：重复握手保持 ready，ready 回退 loading 被拒。
    #[test]
    fn instance_state_only_moves_forward() -> anyhow::Result<()> {
        let mut state = InstanceState::Loading;
        state.transition(InstanceState::Loading)?;
        assert_eq!(state, InstanceState::Loading);

        state.transition(InstanceState::Ready)?;
        assert_eq!(state, InstanceState::Ready);

        // ready 是终态，后续重复握手保持 ready
        state.transition(InstanceState::Ready)?;
        assert_eq!(state, InstanceState::Ready);

        assert!(state.transition(InstanceState::Loading).is_err());
        assert_eq!(state, InstanceState::Ready);
        Ok(())
    }

    // 覆盖：页面连接标识透明序列化为数字。
    #[test]
    fn page_connection_id_serializes_as_number() -> anyhow::Result<()> {
        let id = PageConnectionId(7);
        assert_eq!(serde_json::to_string(&id)?, "7");
        assert_eq!(serde_json::from_str::<PageConnectionId>("7")?, id);
        Ok(())
    }
}
