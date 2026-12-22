//! 平台适配层：连续时钟、进程指标等平台相关实现，Core 只依赖对应端口。

pub mod clock;
pub mod metrics;
