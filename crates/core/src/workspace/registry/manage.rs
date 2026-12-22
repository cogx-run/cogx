use cogx_fs as fs;
use std::path::Path;
use std::path::PathBuf;

use super::super::layout::has_hidden_component;
use super::WorkspaceRegistry;
use crate::contract::WorkspaceId;
use crate::contract::WorkspaceRecord;
use crate::error::CogxError;
use crate::file::normalize_path_key;
use crate::file::path_to_text;
use crate::time::now_unix_ms;

impl WorkspaceRegistry {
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
}
