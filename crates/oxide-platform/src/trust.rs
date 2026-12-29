//! Workspace Trust gating mirroring `vs/platform/workspace/common/workspaceTrust.ts`.

use serde::{Deserialize, Serialize};
use std::sync::RwLock;

/// Trust status of the active workspace (ADR-0012).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum WorkspaceTrustState {
    Trusted,
    Restricted,
}

/// Extension declaration from `package.json` `capabilities.untrustedWorkspaces.supported`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum UntrustedWorkspaceSupport {
    Supported,
    Limited,
    Unsupported,
}

/// Enforces Restricted Mode policies for untrusted repositories.
pub struct WorkspaceTrustService {
    state: RwLock<WorkspaceTrustState>,
}

impl Default for WorkspaceTrustService {
    fn default() -> Self {
        Self::new(WorkspaceTrustState::Restricted)
    }
}

impl WorkspaceTrustService {
    pub fn new(initial: WorkspaceTrustState) -> Self {
        Self {
            state: RwLock::new(initial),
        }
    }

    pub fn state(&self) -> WorkspaceTrustState {
        self.state
            .read()
            .map(|g| *g)
            .unwrap_or(WorkspaceTrustState::Restricted)
    }

    pub fn set_trusted(&self, trusted: bool) {
        if let Ok(mut guard) = self.state.write() {
            *guard = if trusted {
                WorkspaceTrustState::Trusted
            } else {
                WorkspaceTrustState::Restricted
            };
        }
    }

    /// Returns `true` if an extension with the given untrusted-workspace support may activate.
    pub fn can_activate_extension(&self, support: UntrustedWorkspaceSupport) -> bool {
        match self.state() {
            WorkspaceTrustState::Trusted => true,
            WorkspaceTrustState::Restricted => {
                matches!(
                    support,
                    UntrustedWorkspaceSupport::Supported | UntrustedWorkspaceSupport::Limited
                )
            }
        }
    }
}
