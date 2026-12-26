# Privacy Policy - DevStackBox

DevStackBox runs on your computer. Project files and databases are stored locally. Optional integrations can share information with services you choose.

## Summary

- No telemetry
- No accounts
- No required internet for daily development

## Network use

| When | Destination | Why |
| ---- | ----------- | --- |
| Manual check or enabled automatic update checks | GitHub Releases API | Show latest version |
| You install an update | GitHub release downloads | Download the installer and verify its updater signature |
| Check or download PHP | Official PHP release services | Find versions and fetch selected builds |
| Composer audit or install (v0.1.23 preview) | Configured repositories and advisory providers | Check packages or fetch dependencies. Audit can send package names and versions. |
| Local MCP (v0.1.23 preview) | A paired client on this PC | Access depends on session permissions. The client may forward results to its AI provider. Disconnect in Settings to end access. |
| Normal use | None | Stack runs offline |

## Data locations

| Data | Location |
| ---- | -------- |
| Web projects | Your selected folders or the default `C:\devstackbox\www` |
| Config, logs, MySQL data | `%LOCALAPPDATA%\devstackbox\` |

## Contact

hello@devstackbox.com
