# Processes

Type `/ps` (optionally followed by keywords) to search running processes (uses `ps` from procps).

- **Enter** asks for confirmation, then sends SIGTERM to the selected PID.
- **Alt+Enter** asks for confirmation, then sends SIGKILL.
- Subtitle shows PID, CPU%, memory%, RSS and the command line.
- Sorting is controlled by `options.sort`: `cpu` (default) or `mem`.

## Spec

- **ID:** `ps`
- **Version:** `1.0.0`
- **API:** `4`
- **Enabled by default:** `true`
- **Kind:** executable plugin
- **Executable:** `ps` (bundled as `extras/ps/ps`)
- **Triggers/command prefixes:** `/ps`
- **Options:**
  - `limit`: `10`
  - `sort`: `"cpu"` (`cpu` | `mem`)
