// Release-scoped feature flags.
//
// Keep each flag in step with its Rust counterpart: the backend is the
// authority and refuses a withheld feature regardless of what the UI shows.

/**
 * Local MCP is withheld from this release.
 *
 * Stage F's durable replay protection and editor identity are unqualified
 * (plan sections 11, 19 and 22). To re-enable, set this to true AND set
 * `RELEASE_ENABLED` in `src-tauri/src/mcp.rs`.
 */
export const MCP_RELEASE_ENABLED = false;
