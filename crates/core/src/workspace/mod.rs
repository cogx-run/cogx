mod layout;
mod registry;

pub use layout::COGX_DIR_NAME;
pub use layout::RECOMMENDED_GITIGNORE;
pub use layout::WORKSPACE_SUBDIRS;
pub use layout::WORKSPACES_FILE_NAME;
pub use layout::WorkspaceLayoutOutcome;
pub use layout::ensure_workspace_layout;
pub use layout::has_hidden_component;
pub use layout::read_workspace_meta;
pub use layout::update_main_window_state;
pub use layout::write_workspace_meta;
pub use registry::WorkspaceOpenOutcome;
pub use registry::WorkspaceRegistry;
