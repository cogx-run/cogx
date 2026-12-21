use std::fs;
use std::path::Path;
use std::path::PathBuf;

use super::layout::WorkspaceLayoutOutcome;
use super::layout::ensure_workspace_layout;
use super::layout::has_hidden_component;
use crate::contract::WorkspaceId;
use crate::contract::WorkspaceRecord;
use crate::error::CogxError;
use crate::file::load_json_array_file;
use crate::file::normalize_path_key;
use crate::file::path_to_text;
use crate::file::write_json_atomic;
use crate::time::now_unix_ms;

/// 重新打开工作区后的结果。
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct WorkspaceOpenOutcome {
    /// 打开后的工作区登记记录。
    pub record: WorkspaceRecord,
    /// 打开时 `.cogx/` 整个缺失并已重建默认结构。
    pub layout_rebuilt: bool,
}

/// 工作区登记表：`workspaces.json` 的内存镜像，也是短 ID 的唯一真相。
#[derive(Debug, Clone)]
pub struct WorkspaceRegistry {
    /// `workspaces.json` 的落盘路径。
    path: PathBuf,
    /// 内存镜像；写入顺序即工作区数组顺序。
    records: Vec<WorkspaceRecord>,
    /// 加载阶段发现的损坏或无效记录提示，供上层记日志。
    load_warning: Option<String>,
}

impl WorkspaceRegistry {
    /// 从磁盘加载登记表；文件缺失或损坏时按空数组处理并记录一条警告。
    pub fn load(path: PathBuf) -> Self {
        let (records, load_warning) =
            load_json_array_file::<WorkspaceRecord>(&path, "workspaces file");
        Self {
            path,
            records,
            load_warning,
        }
    }

    /// 登记表在磁盘上的位置。
    pub fn path(&self) -> &Path {
        &self.path
    }

    /// 当前内存中的工作区列表，顺序即数组顺序（启动顺序）。
    pub fn records(&self) -> &[WorkspaceRecord] {
        &self.records
    }

    /// 加载阶段发现损坏或无效记录时的警告，供上层记日志。
    pub fn load_warning(&self) -> Option<&str> {
        self.load_warning.as_deref()
    }

    /// 登记工作区：初始化 `.cogx/`、分配短 ID、原子写盘成功后才更新内存。
    ///
    /// 思路：先规范化路径并完成去重校验，再分配最小可用短 ID 与落盘，最后替换内存记录。
    pub fn register(
        &mut self,
        directory: &Path,
        name: Option<&str>,
        open_on_startup: bool,
    ) -> anyhow::Result<WorkspaceRecord> {
        if directory.as_os_str().is_empty() {
            return Err(
                CogxError::invalid_argument("workspace directory must not be empty").into(),
            );
        }
        let canonical = fs::canonicalize(directory).map_err(|error| {
            CogxError::not_found(format!(
                "workspace directory is unavailable: {} ({error})",
                directory.display()
            ))
        })?;
        let metadata = fs::metadata(&canonical).map_err(|error| {
            CogxError::not_found(format!(
                "workspace directory is unavailable: {} ({error})",
                canonical.display()
            ))
        })?;
        if !metadata.is_dir() {
            return Err(CogxError::invalid_argument(format!(
                "workspace path is not a directory: {}",
                canonical.display()
            ))
            .into());
        }
        if has_hidden_component(&canonical) {
            return Err(CogxError::invalid_argument(format!(
                "workspace directory must not be inside a dot directory: {}",
                canonical.display()
            ))
            .into());
        }
        let path_text = path_to_text(&canonical)?;
        let path_key = normalize_path_key(&path_text);
        for record in &self.records {
            if normalize_path_key(&record.path) == path_key {
                return Err(CogxError::invalid_argument(format!(
                    "workspace path is already registered: {path_text}"
                ))
                .into());
            }
        }
        let workspace_name = match name {
            Some(value) => {
                let trimmed = value.trim();
                if trimmed.is_empty() {
                    return Err(
                        CogxError::invalid_argument("workspace name must not be empty").into(),
                    );
                }
                trimmed.to_string()
            }
            None => {
                let file_name = match canonical.file_name() {
                    Some(value) => value.to_string_lossy().into_owned(),
                    None => {
                        return Err(CogxError::invalid_argument(
                            "workspace directory must have a directory name",
                        )
                        .into());
                    }
                };
                if file_name.trim().is_empty() {
                    return Err(
                        CogxError::invalid_argument("workspace name must not be empty").into(),
                    );
                }
                file_name
            }
        };
        for record in &self.records {
            if record.name == workspace_name {
                return Err(CogxError::invalid_argument(format!(
                    "workspace name is already taken: {workspace_name}"
                ))
                .into());
            }
        }
        let mut used_ids: Vec<WorkspaceId> = Vec::new();
        for record in &self.records {
            used_ids.push(record.workspace_id.clone());
        }
        let workspace_id = WorkspaceId::allocate(&used_ids)?;
        let now_ms = now_unix_ms();
        ensure_workspace_layout(&canonical, now_ms)?;
        let record = WorkspaceRecord {
            workspace_id,
            name: workspace_name,
            path: path_text,
            last_opened_at: Some(now_ms),
            open_on_startup,
        };
        let mut next_records = self.records.clone();
        next_records.push(record.clone());
        self.persist(&next_records)?;
        self.records = next_records;
        Ok(record)
    }

    /// 重新打开工作区：按短 ID → 名称 → 绝对路径寻址，更新最后打开时间并写盘。
    ///
    /// 路径失效返回 `NOT_FOUND` 且不静默重建目录；`.cogx/` 整个缺失时重建默认结构。
    pub fn open(&mut self, reference: &str) -> anyhow::Result<WorkspaceOpenOutcome> {
        if reference.trim().is_empty() {
            return Err(CogxError::not_found("workspace reference must not be empty").into());
        }
        let index = match self.find_record_index(reference) {
            Some(value) => value,
            None => {
                return Err(
                    CogxError::not_found(format!("workspace not found: {reference}")).into(),
                );
            }
        };
        let current = self.records[index].clone();
        let workspace_path = PathBuf::from(&current.path);
        let metadata = fs::metadata(&workspace_path).map_err(|error| {
            CogxError::not_found(format!(
                "workspace path is unavailable: {} ({error})",
                current.path
            ))
        })?;
        if !metadata.is_dir() {
            return Err(CogxError::not_found(format!(
                "workspace path is not a directory: {}",
                current.path
            ))
            .into());
        }
        let canonical = fs::canonicalize(&workspace_path).map_err(|error| {
            CogxError::not_found(format!(
                "workspace path is unavailable: {} ({error})",
                current.path
            ))
        })?;
        if has_hidden_component(&canonical) {
            return Err(CogxError::not_found(format!(
                "workspace path is inside a dot directory: {}",
                current.path
            ))
            .into());
        }
        let path_text = path_to_text(&canonical)?;
        let now_ms = now_unix_ms();
        let outcome = ensure_workspace_layout(&canonical, now_ms)?;
        let mut next_records = self.records.clone();
        next_records[index].path = path_text;
        next_records[index].last_opened_at = Some(now_ms);
        self.persist(&next_records)?;
        self.records = next_records;
        let record = self.records[index].clone();
        Ok(WorkspaceOpenOutcome {
            record,
            layout_rebuilt: outcome == WorkspaceLayoutOutcome::Created,
        })
    }

    /// 设置指定工作区是否随 CogX 启动自动打开；先写盘成功再更新内存。
    pub fn set_open_on_startup(
        &mut self,
        workspace_id: &WorkspaceId,
        open_on_startup: bool,
    ) -> anyhow::Result<WorkspaceRecord> {
        let index = match self
            .records
            .iter()
            .position(|item| &item.workspace_id == workspace_id)
        {
            Some(value) => value,
            None => {
                return Err(CogxError::not_found(format!(
                    "workspace not found: {}",
                    workspace_id.as_str()
                ))
                .into());
            }
        };
        if self.records[index].open_on_startup == open_on_startup {
            return Ok(self.records[index].clone());
        }
        let mut next_records = self.records.clone();
        next_records[index].open_on_startup = open_on_startup;
        self.persist(&next_records)?;
        self.records = next_records;
        Ok(self.records[index].clone())
    }

    /// 按短 ID 取登记记录快照。
    pub fn record(&self, workspace_id: &WorkspaceId) -> Option<WorkspaceRecord> {
        self.records
            .iter()
            .find(|item| &item.workspace_id == workspace_id)
            .cloned()
    }

    /// 重命名工作区：名称去空白后必须非空且全局唯一；只改显示名，不动路径与短 ID。
    pub fn rename(
        &mut self,
        workspace_id: &WorkspaceId,
        name: &str,
    ) -> anyhow::Result<WorkspaceRecord> {
        let index = self.find_index(workspace_id)?;
        let trimmed = name.trim();
        if trimmed.is_empty() {
            return Err(CogxError::invalid_argument("workspace name must not be empty").into());
        }
        for (other_index, record) in self.records.iter().enumerate() {
            if other_index != index && record.name == trimmed {
                return Err(CogxError::invalid_argument(format!(
                    "workspace name is already taken: {trimmed}"
                ))
                .into());
            }
        }
        if self.records[index].name == trimmed {
            return Ok(self.records[index].clone());
        }
        let mut next_records = self.records.clone();
        next_records[index].name = trimmed.to_string();
        self.persist(&next_records)?;
        self.records = next_records;
        Ok(self.records[index].clone())
    }

    /// 注销工作区：从登记表移除记录并回收短 ID；磁盘文件一个不动。
    pub fn unregister(&mut self, workspace_id: &WorkspaceId) -> anyhow::Result<WorkspaceRecord> {
        let index = self.find_index(workspace_id)?;
        let removed = self.records[index].clone();
        let mut next_records = self.records.clone();
        next_records.remove(index);
        self.persist(&next_records)?;
        self.records = next_records;
        Ok(removed)
    }

    /// 重新定位失效工作区：把登记路径指向新的现有目录，短 ID 与其它字段不变。
    pub fn relocate(
        &mut self,
        workspace_id: &WorkspaceId,
        directory: &Path,
    ) -> anyhow::Result<WorkspaceRecord> {
        let index = self.find_index(workspace_id)?;
        let canonical = fs::canonicalize(directory).map_err(|error| {
            CogxError::not_found(format!(
                "workspace directory is unavailable: {} ({error})",
                directory.display()
            ))
        })?;
        let metadata = fs::metadata(&canonical).map_err(|error| {
            CogxError::not_found(format!(
                "workspace directory is unavailable: {} ({error})",
                canonical.display()
            ))
        })?;
        if !metadata.is_dir() {
            return Err(CogxError::invalid_argument(format!(
                "workspace path is not a directory: {}",
                canonical.display()
            ))
            .into());
        }
        if has_hidden_component(&canonical) {
            return Err(CogxError::invalid_argument(format!(
                "workspace directory must not be inside a dot directory: {}",
                canonical.display()
            ))
            .into());
        }
        let path_text = path_to_text(&canonical)?;
        let path_key = normalize_path_key(&path_text);
        for (other_index, record) in self.records.iter().enumerate() {
            if other_index != index && normalize_path_key(&record.path) == path_key {
                return Err(CogxError::invalid_argument(format!(
                    "workspace path is already registered: {path_text}"
                ))
                .into());
            }
        }
        let mut next_records = self.records.clone();
        next_records[index].path = path_text;
        self.persist(&next_records)?;
        self.records = next_records;
        Ok(self.records[index].clone())
    }

    /// 移动工作区目录：更新登记路径，短 ID 与站点数据保留。
    ///
    /// `target` 已存在且为目录时视为目标父目录，工作区搬入其下并保留原目录名；
    /// 否则视为新的完整路径。目标已存在时拒绝，避免覆盖任何文件。
    pub fn move_to(
        &mut self,
        workspace_id: &WorkspaceId,
        target: &Path,
    ) -> anyhow::Result<WorkspaceRecord> {
        if target.as_os_str().is_empty() {
            return Err(
                CogxError::invalid_argument("workspace target path must not be empty").into(),
            );
        }
        let index = self.find_index(workspace_id)?;
        let source_path = PathBuf::from(&self.records[index].path);
        let source_meta = fs::metadata(&source_path).map_err(|error| {
            CogxError::not_found(format!(
                "workspace path is unavailable: {} ({error})",
                source_path.display()
            ))
        })?;
        if !source_meta.is_dir() {
            return Err(CogxError::not_found(format!(
                "workspace path is not a directory: {}",
                source_path.display()
            ))
            .into());
        }
        let source_canonical = fs::canonicalize(&source_path).map_err(|error| {
            CogxError::not_found(format!(
                "workspace path is unavailable: {} ({error})",
                source_path.display()
            ))
        })?;
        let destination = match fs::symlink_metadata(target) {
            Ok(metadata) if metadata.is_dir() => {
                let file_name = source_canonical.file_name().ok_or_else(|| {
                    CogxError::invalid_argument("workspace directory must have a directory name")
                })?;
                target.join(file_name)
            }
            Ok(_) => {
                return Err(CogxError::invalid_argument(format!(
                    "workspace move target already exists: {}",
                    target.display()
                ))
                .into());
            }
            Err(error) if error.kind() == std::io::ErrorKind::NotFound => target.to_path_buf(),
            Err(error) => {
                return Err(CogxError::internal(format!(
                    "failed to inspect workspace move target {}: {error}",
                    target.display()
                ))
                .into());
            }
        };
        if fs::symlink_metadata(&destination).is_ok() {
            return Err(CogxError::invalid_argument(format!(
                "workspace move target already exists: {}",
                destination.display()
            ))
            .into());
        }
        if let Some(parent) = destination.parent()
            && !parent.as_os_str().is_empty()
        {
            fs::create_dir_all(parent).map_err(|error| {
                CogxError::internal(format!(
                    "failed to create workspace move parent {}: {error}",
                    parent.display()
                ))
            })?;
        }
        let parent = destination.parent().unwrap_or_else(|| Path::new(""));
        let canonical_parent = fs::canonicalize(parent).map_err(|error| {
            CogxError::internal(format!(
                "failed to resolve workspace move parent {}: {error}",
                parent.display()
            ))
        })?;
        let file_name = destination.file_name().ok_or_else(|| {
            CogxError::invalid_argument("workspace move target must have a directory name")
        })?;
        let resolved_destination = canonical_parent.join(file_name);
        if has_hidden_component(&resolved_destination) {
            return Err(CogxError::invalid_argument(format!(
                "workspace directory must not be inside a dot directory: {}",
                resolved_destination.display()
            ))
            .into());
        }
        if resolved_destination.starts_with(&source_canonical) {
            return Err(
                CogxError::invalid_argument("workspace cannot be moved inside itself").into(),
            );
        }
        let destination_text = path_to_text(&resolved_destination)?;
        let destination_key = normalize_path_key(&destination_text);
        for (other_index, record) in self.records.iter().enumerate() {
            if other_index != index && normalize_path_key(&record.path) == destination_key {
                return Err(CogxError::invalid_argument(format!(
                    "workspace path is already registered: {destination_text}"
                ))
                .into());
            }
        }
        fs::rename(&source_canonical, &resolved_destination).map_err(|error| {
            CogxError::internal(format!("failed to move workspace directory: {error}"))
        })?;
        let mut next_records = self.records.clone();
        next_records[index].path = destination_text;
        if let Err(error) = self.persist(&next_records) {
            let _ = fs::rename(&resolved_destination, &source_canonical);
            return Err(error);
        }
        self.records = next_records;
        Ok(self.records[index].clone())
    }

    /// 按给定短 ID 顺序重排工作区；必须与现有记录构成同一集合，否则拒绝。
    pub fn reorder(&mut self, ordered: &[WorkspaceId]) -> anyhow::Result<Vec<WorkspaceRecord>> {
        if ordered.len() != self.records.len() {
            return Err(CogxError::invalid_argument(
                "workspace order must include every registered workspace exactly once",
            )
            .into());
        }
        let mut next_records: Vec<WorkspaceRecord> = Vec::with_capacity(ordered.len());
        let mut used: Vec<usize> = Vec::new();
        for workspace_id in ordered {
            let index = match self
                .records
                .iter()
                .position(|item| &item.workspace_id == workspace_id)
            {
                Some(value) => value,
                None => {
                    return Err(CogxError::invalid_argument(format!(
                        "workspace not found: {}",
                        workspace_id.as_str()
                    ))
                    .into());
                }
            };
            if used.contains(&index) {
                return Err(CogxError::invalid_argument(format!(
                    "duplicate workspace in order: {}",
                    workspace_id.as_str()
                ))
                .into());
            }
            used.push(index);
            next_records.push(self.records[index].clone());
        }
        self.persist(&next_records)?;
        self.records = next_records;
        Ok(self.records.clone())
    }

    // 按短 ID 定位记录下标；不存在返回 NOT_FOUND。
    fn find_index(&self, workspace_id: &WorkspaceId) -> anyhow::Result<usize> {
        match self
            .records
            .iter()
            .position(|item| &item.workspace_id == workspace_id)
        {
            Some(value) => Ok(value),
            None => Err(CogxError::not_found(format!(
                "workspace not found: {}",
                workspace_id.as_str()
            ))
            .into()),
        }
    }

    /// 取最近一次打开的工作区记录（`last_opened_at` 最大者）；从未打开时为空。
    pub fn last_opened_record(&self) -> Option<WorkspaceRecord> {
        let mut best: Option<&WorkspaceRecord> = None;
        for record in &self.records {
            let Some(opened_at) = record.last_opened_at else {
                continue;
            };
            match best {
                None => best = Some(record),
                Some(current) => {
                    let current_at = current.last_opened_at.unwrap_or(i64::MIN);
                    if opened_at > current_at {
                        best = Some(record);
                    }
                }
            }
        }
        best.cloned()
    }

    /// 刷新工作区的最后打开时间并写盘；用于恢复上次工作区偏好。
    pub fn touch_opened(&mut self, workspace_id: &WorkspaceId) -> anyhow::Result<()> {
        let index = match self
            .records
            .iter()
            .position(|item| &item.workspace_id == workspace_id)
        {
            Some(value) => value,
            None => return Ok(()),
        };
        let now_ms = now_unix_ms();
        let mut next_records = self.records.clone();
        next_records[index].last_opened_at = Some(now_ms);
        self.persist(&next_records)?;
        self.records = next_records;
        Ok(())
    }

    /// 寻址顺序固定：短 ID → 名称 → 绝对路径（路径按平台大小写规则归一化比较）。
    fn find_record_index(&self, reference: &str) -> Option<usize> {
        for (index, record) in self.records.iter().enumerate() {
            if record.workspace_id.as_str() == reference {
                return Some(index);
            }
        }
        for (index, record) in self.records.iter().enumerate() {
            if record.name == reference {
                return Some(index);
            }
        }
        let key = normalize_path_key(reference);
        for (index, record) in self.records.iter().enumerate() {
            if normalize_path_key(&record.path) == key {
                return Some(index);
            }
        }
        None
    }

    /// 原子写回 `workspaces.json`；成功返回后才允许调用方替换内存记录。
    fn persist(&self, records: &[WorkspaceRecord]) -> anyhow::Result<()> {
        write_json_atomic(&self.path, &records)
    }
}

// ============================================================================
// 单元测试
// ============================================================================

#[cfg(test)]
mod tests;
