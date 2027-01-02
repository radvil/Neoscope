# Launch Indicator

Data-only builtin plugin that provides the default visual feedback inside the
search field while a launch is waiting for its window.

## Spec

- **ID:** `launch-indicator`
- **Version:** `1.0.0`
- **API:** `4`
- **Enabled by default:** `true`
- **Kind:** data-only plugin (no `exec`)
- **UI slot:** `launchIndicator` → `loading.qml`

## Replacing the visual

Any extras or user plugin with a different plugin id can replace this visual by
declaring its own `uiSlots.launchIndicator` in `plugin.json`:

```json
"uiSlots": {
  "launchIndicator": "my-loading.qml"
}
```

Global UI-slot precedence is User > Extras > Builtin, so the extras plugin wins
over this builtin. The slot component receives `running`, `message`,
`themePal`, `uiScale`, `searchBarIcon`, `targetName`, and `targetIcon`, and
exposes `placeholder`, `spinLeadingIcon`, `iconSource`, and `borderColor` to
the search field.
