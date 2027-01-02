import QtQuick

import "components"

Window {
    id: root

    // === Screen & scale ===
    readonly property int screenW: (root.screen && root.screen.width > 0) ? root.screen.width : 2560
    readonly property int screenH: (root.screen && root.screen.height > 0) ? root.screen.height : 1440

    // Layout was designed at 2560x1440 (uiScale == 1 there, so sizes are
    // unchanged at that resolution); other screens shrink/grow to fit,
    // clamped so the overlay stays usable on very small/large displays.
    readonly property real uiScale: Math.max(0.6, Math.min(1.4, Math.min(screenW / 2560, screenH / 1440)))

    // === Search bar position ===
    // "top" | "center" (default) | "bottom", from config.json,
    // refreshed on reload_config (paletteChanged).
    property string searchPosition: backend.searchPosition()
    // Live position toggle (Ctrl+J/Ctrl+K by default): searchPosition is
    // the live value; savedSearchPosition is the persisted config value.
    // The live value is saved only on submit (launchRow), never per
    // keypress; Escape/cancel discards it.
    property string savedSearchPosition: backend.searchPosition()
    property bool searchPositionDirty: false
    property string searchPositionCycleDown: backend.searchPositionCycleDown()
    property string searchPositionCycleUp: backend.searchPositionCycleUp()
    property bool animateSearchPosition: backend.animateSearchPosition()
    property bool animateSearch: backend.animateSearch()
    property bool hideCursorOnShow: backend.hideCursorOnShow()
    property bool cursorHidePending: false
    property bool cursorHidePosSet: false
    property point cursorHidePos: Qt.point(0, 0)
    // "top"/"center" sit a little above their nominal anchor points.
    property int searchY: searchPosition === "top"
        ? Math.max(Math.round(80 * uiScale), Math.round(screenH * 0.20))
        : searchPosition === "bottom"
            ? screenH - searchHeight - Math.round(80 * uiScale)
            : Math.round(screenH / 2 - searchHeight / 2)

    Behavior on searchY {
        enabled: root.animateSearchPosition
        NumberAnimation { duration: 200; easing.type: Easing.OutCubic }
    }

    // === Layout metrics ===
    // Equal block & inline padding around the search pill
    readonly property int panelPad: 0
    readonly property int searchHeight: Math.round(90 * uiScale)
    readonly property int searchRadius: Math.round((searchHeight + panelPad * 2) / 2)

    readonly property int rowHeight: Math.round(80 * uiScale)
    readonly property int rowSpacing: Math.round(8 * uiScale)
    readonly property int listPad: Math.round(16 * uiScale)
    property int maxVisibleRows: backend.maxVisibleRows()

    readonly property int maxListHeight: maxVisibleRows * rowHeight + (maxVisibleRows - 1) * rowSpacing + listPad
    readonly property int visibleRowCount: Math.min(results.length, maxVisibleRows)
    readonly property int activeListHeight: results.length === 0
        ? 0
        : Math.min(maxListHeight, visibleRowCount * rowHeight + Math.max(0, visibleRowCount - 1) * rowSpacing + listPad)

    readonly property int listGap: Math.round(16 * uiScale)

    // Results grow downward, unless that would overflow the screen
    // (always upward for "bottom", where there is no room below).
    readonly property bool listAbove: {
        if (searchPosition === "bottom")
            return true
        if (searchPosition !== "center")
            return false
        const belowSpace = screenH - (searchY + searchHeight + listGap)
        const aboveSpace = searchY - listGap
        return belowSpace < activeListHeight && aboveSpace > belowSpace
    }

    // Full-height, pinned window: geometry never changes while
    // searching, so the compositor cannot reposition the window and
    // the search pill stays put at its anchor. All motion (entrance,
    // list growth, flip) happens inside.
    width: Math.round(960 * uiScale)
    height: screenH
    // Pin top-center (honored on X11; Wayland may ignore, where the
    // constant size above still guarantees no repositioning).
    x: Math.round((screenW - width) / 2)
    y: 0
    visible: false
    flags: Qt.FramelessWindowHint | Qt.WindowStaysOnTopHint | Qt.Tool
    color: "transparent"

    // === State ===
    property var pal: backend.currentPalette()
    property var results: []
    property int selectedIndex: 0
    property bool dropdownShown: false
    property string commandPrefix: ""
    property string commandIcon: ""
    property string commandPlaceholder: ""
    readonly property bool commandMode: commandPrefix !== ""
    property bool suppressTextEdit: false
    // Set by query injection with submit: launch result 0 as soon as the
    // (async) search for the injected text lands.
    property bool pendingSubmit: false
    // Alt variant of a pending submit (remembered Enter or injection).
    property bool pendingSecondary: false
    // True from requestResults until that request's final (non-apps-stage)
    // results arrive: whatever is on screen still belongs to the previous
    // query, so Enter must be remembered for the final results rather
    // than launching a stale row.
    property bool searchPending: false
    // Async launch/action state (T6): launches run off the UI thread and
    // complete via launchFinished/actionFinished. resultsGeneration is
    // bumped by every new search/reset so a completion captured before
    // typing cannot annotate (or refresh) rows that no longer match.
    property bool launchInFlight: false
    property bool actionInFlight: false
    property int resultsGeneration: 0
    // Generation of the request that produced the currently displayed results.
    // Used to avoid merging stale plugin rows from a previous query into a new
    // apps-stage result (T4).
    property int resultsSourceGeneration: -1
    property int pendingLaunchRow: -1
    property int pendingLaunchGeneration: -1
    property string pendingLaunchIndicator: "default"
    property string pendingLaunchMessage: "Please wait…"
    property string pendingLaunchTargetName: ""
    property string pendingLaunchTargetIcon: ""
    property bool pendingLaunchSpin: true
    property bool pendingLaunchAnimateBorder: true
    property int pendingActionRow: -1
    property int pendingActionGeneration: -1
    // Debug timing logs (NEO_SCOPE_DEBUG_TIMING env, off by default).
    readonly property bool timingEnabled: backend.timingEnabled()

    readonly property int panelBaseY: searchPanel.y + searchPanel.height + listGap
    readonly property int resultsY: listAbove ? searchY - listGap - activeListHeight : panelBaseY
    readonly property int slideOffset: Math.round(18 * uiScale)

    // Search-bar icon API: when the selected/hovered result comes from
    // a plugin declaring a searchBarIcon, the leading icon swaps to it.
    readonly property var selectedResult: (results.length > 0 && selectedIndex >= 0 && selectedIndex < results.length)
        ? results[selectedIndex] : null
    readonly property string searchBarIcon: root.commandMode
        ? root.commandIcon
        : ((selectedResult && selectedResult.searchBarIcon) ? selectedResult.searchBarIcon : "")

    // Generic searchbar decoration for the selected result (task B1):
    // canonical ui.searchBar only; the legacy top-level ui.border mirror
    // emitted by the backend is deliberately not read here.
    readonly property var searchBarDecoration: (selectedResult && selectedResult.ui && selectedResult.ui.searchBar)
        ? selectedResult.ui.searchBar : ({})

    // Plugin QML detail slot for the selected result (task C2, ADR):
    // {} when the result's plugin registered no detail slot.
    readonly property var detailSlot: selectedResult ? backend.uiSlotForResult(selectedResult, "detail") : ({})
    property int detailGeneration: 0

    // Plugin QML searchbar slot for the selected result (task C3, ADR):
    // {} when the result's plugin registered no searchbar slot. While
    // loaded it overlays the pill; on error/absent the declarative
    // ui.searchBar decoration below remains the fallback.
    readonly property var searchbarSlot: selectedResult ? backend.uiSlotForResult(selectedResult, "searchbar") : ({})

    // Global launch indicator slot (User > Extras > Builtin), refreshed on
    // config/theme generation changes; empty falls back to LoadingSpinner.
    readonly property var launchIndicatorSlot: {
        root.detailGeneration
        return backend.globalUiSlot("launchIndicator")
    }

    // Push read-only context into the loaded detail-slot component.
    readonly property var syncDetailItem: () => {
        const item = detailLoader.item
        if (!item)
            return
        try {
            item.result = root.selectedResult
            item.payload = root.selectedResult ? (root.selectedResult.payload || ({})) : ({})
            item.themePal = root.pal
            item.uiScale = root.uiScale
        } catch (e) {
            console.warn("neoscope detail slot context failed:", e)
        }
    }

    // Push read-only context into the loaded searchbar-slot component.
    readonly property var syncSearchbarItem: () => {
        const item = searchbarLoader.item
        if (!item)
            return
        try {
            item.result = root.selectedResult
            item.payload = root.selectedResult ? (root.selectedResult.payload || ({})) : ({})
            item.themePal = root.pal
            item.uiScale = root.uiScale
        } catch (e) {
            console.warn("neoscope searchbar slot context failed:", e)
        }
    }

    // Push palette/scale into the shared Theme singleton (components
    // read it from there instead of receiving them as properties).
    onPalChanged: {
        Theme.pal = pal
        root.syncDetailItem()
        root.syncSearchbarItem()
    }
    onUiScaleChanged: {
        Theme.uiScale = uiScale
        root.detailGeneration += 1
        root.syncDetailItem()
        root.syncSearchbarItem()
    }
    onSelectedResultChanged: {
        root.syncDetailItem()
        root.syncSearchbarItem()
    }
    Component.onCompleted: {
        Theme.pal = pal
        Theme.uiScale = uiScale
    }

    // === Functions ===
    function refreshTheme() {
        root.pal = backend.currentPalette()
        const saved = backend.searchPosition()
        root.savedSearchPosition = saved
        // A palette refresh mid-session (theme preview) must not revert
        // an unsaved live position toggle.
        if (!root.searchPositionDirty)
            root.searchPosition = saved
        root.searchPositionCycleDown = backend.searchPositionCycleDown()
        root.searchPositionCycleUp = backend.searchPositionCycleUp()
        root.animateSearchPosition = backend.animateSearchPosition()
        root.maxVisibleRows = backend.maxVisibleRows()
        root.animateSearch = backend.animateSearch()
        root.hideCursorOnShow = backend.hideCursorOnShow()
        root.syncDetailItem()
        root.syncSearchbarItem()
    }

    function resetToEmpty() {
        hideDebounce.stop()
        backend.clearColorschemePreview()
        backend.cancelSearches()
        root.pendingSubmit = false
        root.pendingSecondary = false
        root.searchPending = false
        root.resultsGeneration += 1
        root.resultsSourceGeneration = -1
        root.pendingLaunchRow = -1
        root.pendingLaunchGeneration = -1
        root.pendingActionRow = -1
        root.pendingActionGeneration = -1
        resultsPanel.collapse()
        // Discard any unsaved live position (submit already persisted it
        // in launchRow; cancel/Escape lands here without persisting).
        root.searchPosition = root.savedSearchPosition
        root.searchPositionDirty = false
        positionDebounce.stop()
        root.commandPrefix = ""
        root.commandIcon = ""
        root.commandPlaceholder = ""
        root.suppressTextEdit = true
        searchPanel.text = ""
        root.suppressTextEdit = false
        root.results = []
        root.selectedIndex = 0
        root.dropdownShown = false
    }

    function previewSelectedTheme() {
        if (!backend.colorschemeLivePreview())
            return
        const row = root.selectedResult
        const payload = (row && row.payload) ? row.payload : ({})
        if (row && (row.kind === "theme" || row.plugin === "theme")) {
            if (payload.action === "follow-system") {
                backend.previewColorscheme("auto")
            } else if (payload.action === "set-colorscheme" && payload.name) {
                backend.previewColorscheme(payload.name)
            } else {
                backend.clearColorschemePreview()
            }
        } else {
            backend.clearColorschemePreview()
        }
    }

    // Launch results[rowIndex] in the background (T6). Blocked while a
    // launch is already in flight (double-submit guard, mirrored in the
    // backend). Completion annotates the captured row via onLaunchFinished.
    function launchRow(rowIndex, secondary) {
        if (root.launchInFlight || rowIndex < 0 || rowIndex >= root.results.length)
            return
        // Query finished: persist a live position toggle now (once, not
        // per keypress). Escape/cancel never reaches here, so it discards.
        if (root.searchPositionDirty) {
            backend.persistSearchPosition(root.searchPosition)
            root.savedSearchPosition = root.searchPosition
            root.searchPositionDirty = false
        }
        backend.clearColorschemePreview()
        const row = root.results[rowIndex]
        const launch = (row && row.launch && typeof row.launch === "object") ? row.launch : ({})
        const targetName = (row && row.title) ? String(row.title) : ""
        const targetIcon = launch.icon ? String(launch.icon) : ""
        root.pendingLaunchIndicator = launch.indicator ? String(launch.indicator) : "default"
        root.pendingLaunchTargetName = targetName
        root.pendingLaunchTargetIcon = targetIcon
        root.pendingLaunchSpin = launch.spinLeadingIcon !== false
        root.pendingLaunchAnimateBorder = launch.animateBorder !== false
        root.pendingLaunchMessage = launch.message
            ? String(launch.message)
            : (targetName !== "" ? "Opening " + targetName + "..." : "Please wait…")
        root.launchInFlight = true
        root.pendingLaunchRow = rowIndex
        root.pendingLaunchGeneration = root.resultsGeneration
        backend.launchResultAsync(row, secondary, rowIndex)
    }

    function cancelLaunchVisual() {
        root.launchInFlight = false
        root.pendingLaunchRow = -1
        root.pendingLaunchGeneration = -1
        root.pendingLaunchIndicator = "default"
        root.pendingLaunchMessage = "Please wait…"
        root.pendingLaunchTargetName = ""
        root.pendingLaunchTargetIcon = ""
        root.pendingLaunchSpin = true
        root.pendingLaunchAnimateBorder = true
    }

    function handleLaunchStatus(res, rowIndex) {
        if (!res)
            return
        if (res.setQuery) {
            root.pendingSubmit = false
            root.pendingSecondary = false
                // Leave any active command mode first: the new query may use a
            // different prefix (e.g. switching from "/ls" to ":w").
            root.exitCommandMode()
            root.suppressTextEdit = true
            searchPanel.text = res.setQuery
            searchPanel.cursorPosition = searchPanel.text.length
            root.suppressTextEdit = false
            searchPanel.forceInputFocus()
            root.handleSearchTextEdited(searchPanel.text)
            return
        }
        if (res.armed) {
            const i = rowIndex
            if (i >= 0 && i < root.results.length) {
                const updated = root.results.slice()
                const item = Object.assign({}, updated[i])
                const payload = Object.assign({}, item.payload || {})
                payload.armed = true
                item.payload = payload
                item.title = "Confirm: " + (item.title || "command") + "?"
                item.subtitle = res.message || "Press Enter again to confirm"
                item.badges = ["⚠ Confirm"]
                const ui = Object.assign({}, item.ui || {})
                const row = Object.assign({}, ui.row || {})
                row.badgeTone = "warning"
                ui.row = row
                item.ui = ui
                updated[i] = item
                root.results = updated
            }
            return
        }
        if (res.ok === false && res.error) {
            const i = rowIndex
            if (i >= 0 && i < root.results.length) {
                const updated = root.results.slice()
                const item = Object.assign({}, updated[i])
                item.subtitle = "Error: " + res.error
                updated[i] = item
                root.results = updated
            }
        }
    }

    function syncResults(nextResults) {
        const hadResults = root.results.length > 0
        root.results = nextResults
        root.selectedIndex = 0
        root.resultsSourceGeneration = root.resultsGeneration

        if (nextResults.length === 0) {
            root.dropdownShown = false
            resultsPanel.collapseAnimated()
        } else if (!hadResults) {
            root.dropdownShown = true
            resultsPanel.reveal()
        } else {
            resultsPanel.snapOpen()
        }
    }

    function exitCommandMode() {
        root.commandPrefix = ""
        root.commandIcon = ""
        root.commandPlaceholder = ""
    }

    // Start an async search, disarming any pending submit first: only the
    // injection flow may arm submit (after its own request starts, see
    // onQueryInjected), so a superseded submit search can never launch a
    // later, unrelated result. The backend generation guard drops the
    // superseded response itself; this clears the intent it may have armed.
    // Typing also flows through here, so further typing cancels a
    // remembered Enter. searchPending stays set until the final results
    // land (apps-stage arrivals don't clear it).
    function requestResults(text, preserveSelection) {
        if (root.launchInFlight)
            return
        backend.clearColorschemePreview()
        root.pendingSubmit = false
        root.pendingSecondary = false
        root.searchPending = true
        root.resultsGeneration += 1
        backend.searchAsync(text, preserveSelection)
    }

    function handleSearchTextEdited(text) {
        const startedMs = root.timingEnabled ? Date.now() : 0
        root.handleSearchTextEditedImpl(text)
        if (root.timingEnabled)
            console.info("[timing] gui typing handled ms=" + (Date.now() - startedMs).toFixed(2) + " len=" + text.length)
    }

    function handleSearchTextEditedImpl(text) {
        if (root.suppressTextEdit || root.launchInFlight)
            return
        if (root.commandMode) {
            // trimStart() is unavailable in some Qt QML JS engines; use regex.
            if (String(text).replace(/^\s+/, "").startsWith("/")) {
                const switched = backend.commandModeForQuery(text)
                if (switched && switched.active) {
                    root.commandPrefix = switched.prefix || ""
                    root.commandIcon = switched.icon || ""
                    root.commandPlaceholder = switched.placeholder || ""
                    root.suppressTextEdit = true
                    searchPanel.text = switched.remainder || ""
                    searchPanel.cursorPosition = searchPanel.text.length
                    root.suppressTextEdit = false
                    root.requestResults(root.commandPrefix + searchPanel.text, false)
                    return
                }
            }
            root.requestResults(root.commandPrefix + text, false)
            return
        }
        const mode = backend.commandModeForQuery(text)
        if (mode && mode.active) {
            root.commandPrefix = mode.prefix || ""
            root.commandIcon = mode.icon || ""
            root.commandPlaceholder = mode.placeholder || ""
            root.suppressTextEdit = true
            searchPanel.text = mode.remainder || ""
            searchPanel.cursorPosition = searchPanel.text.length
            root.suppressTextEdit = false
            root.requestResults(root.commandPrefix + searchPanel.text, false)
            return
        }
        root.requestResults(text, false)
    }

    // QML has no Qt.keyToString (that is a C++ QKeySequence helper):
    // build "Ctrl+Alt+Shift+Meta+<key>" ourselves. Returns "" for keys
    // without a name, so they can never match a plugin binding.
    function keyCombo(modifiers, key) {
        let name = ""
        if (key >= Qt.Key_A && key <= Qt.Key_Z)
            name = String.fromCharCode(key)
        else if (key >= Qt.Key_0 && key <= Qt.Key_9)
            name = String.fromCharCode(key)
        else if (key === Qt.Key_Space)
            name = "Space"
        else if (key === Qt.Key_Escape)
            name = "Escape"
        else if (key === Qt.Key_Return || key === Qt.Key_Enter)
            name = "Return"
        else if (key === Qt.Key_Backspace)
            name = "Backspace"
        else if (key === Qt.Key_Delete)
            name = "Delete"
        else if (key === Qt.Key_Down)
            name = "Down"
        else if (key === Qt.Key_Up)
            name = "Up"
        else if (key === Qt.Key_Left)
            name = "Left"
        else if (key === Qt.Key_Right)
            name = "Right"
        else if (key === Qt.Key_BracketLeft)
            name = "["
        else if (key === Qt.Key_BracketRight)
            name = "]"
        if (name === "")
            return ""
        const parts = []
        if ((modifiers & Qt.ControlModifier) !== 0) parts.push("Ctrl")
        if ((modifiers & Qt.AltModifier) !== 0) parts.push("Alt")
        if ((modifiers & Qt.ShiftModifier) !== 0) parts.push("Shift")
        if ((modifiers & Qt.MetaModifier) !== 0) parts.push("Meta")
        parts.push(name)
        return parts.join("+")
    }

    // After a plugin-handled custom action (e.g. delete): re-query
    // asynchronously and keep the selection index (clamped), overlay
    // stays open. Applied in onSearchResultsReady on arrival.
    function refreshResultsPreservingSelection() {
        const q = root.commandMode ? (root.commandPrefix + searchPanel.text) : searchPanel.text
        root.requestResults(q, true)
    }

    // === Keyboard ===
    // Live position toggle: move one step (top->center->bottom), clamped
    // at the edges (no wrap). Spam is debounced 1s: presses while the
    // guard runs are ignored, so each accepted press lands immediately
    // but a held/repeated key cannot tunnel through all positions.
    function cycleSearchPosition(delta) {
        if (positionDebounce.running)
            return false
        const order = ["top", "center", "bottom"]
        let i = order.indexOf(root.searchPosition)
        if (i < 0)
            i = 1
        const next = Math.max(0, Math.min(order.length - 1, i + delta))
        if (next === i)
            return false
        root.searchPosition = order[next]
        root.searchPositionDirty = root.searchPosition !== root.savedSearchPosition
        positionDebounce.restart()
        return true
    }

    // Google multi-provider cycling: Tab/Shift+Tab moves the selection
    // within the google plugin's provider rows only (Google first, so index
    // 0 after a fresh search is always the default). The search-bar icon
    // follows the selected row automatically.
    function cycleSearchProvider(delta) {
        const idx = []
        for (let i = 0; i < root.results.length; i++) {
            const r = root.results[i]
            if (r && r.plugin === "google" && r.payload && r.payload.provider)
                idx.push(i)
        }
        if (idx.length < 2)
            return false
        let pos = idx.indexOf(root.selectedIndex)
        if (pos < 0)
            return false
        pos = (pos + delta + idx.length) % idx.length
        root.selectedIndex = idx[pos]
        return true
    }

    function handleKey(event) {
        const ctrl = (event.modifiers & Qt.ControlModifier) !== 0
        if (root.launchInFlight) {
            if (event.key === Qt.Key_Escape || (ctrl && event.key === Qt.Key_BracketLeft)) {
                hideDebounce.stop()
                root.visible = false
                root.cancelLaunchVisual()
                root.resetToEmpty()
                backend.notifyHidden()
            }
            event.accepted = true
            return
        }
        // Position toggle first (configurable combos, default Ctrl+K/Ctrl+J):
        // must win over plugin keybindings, whose lookup runs below.
        const combo0 = root.keyCombo(event.modifiers, event.key)
        if (combo0 !== "" && root.searchPositionCycleDown !== "" && combo0.toLowerCase() === root.searchPositionCycleDown.toLowerCase()) {
            root.cycleSearchPosition(1)
            event.accepted = true
            return
        }
        if (combo0 !== "" && root.searchPositionCycleUp !== "" && combo0.toLowerCase() === root.searchPositionCycleUp.toLowerCase()) {
            root.cycleSearchPosition(-1)
            event.accepted = true
            return
        }
        const providerCycle = event.key === Qt.Key_Tab || event.key === Qt.Key_Backtab
        if (providerCycle && root.results.length > 0) {
            const delta = event.key === Qt.Key_Backtab ? -1 : 1
            if (root.cycleSearchProvider(delta)) {
                event.accepted = true
                return
            }
        }

        // Per-plugin keybindings (e.g. clipboard Ctrl+D delete):
        // only for the selected result's plugin. Skip the FFI lookup for
        // navigation/editing keys handled by the shell itself.
        const isNavKey = event.key === Qt.Key_Up || event.key === Qt.Key_Down
            || event.key === Qt.Key_PageUp || event.key === Qt.Key_PageDown
            || event.key === Qt.Key_Home || event.key === Qt.Key_End
            || event.key === Qt.Key_Left || event.key === Qt.Key_Right
            || event.key === Qt.Key_Tab || event.key === Qt.Key_Backtab
            || event.key === Qt.Key_Return || event.key === Qt.Key_Enter
            || event.key === Qt.Key_Escape || event.key === Qt.Key_Backspace
        const combo = root.keyCombo(event.modifiers, event.key)
        const pluginAction = (!isNavKey && combo !== "" && root.results.length > 0)
            ? backend.keybindingAction(root.results[root.selectedIndex], combo) : ""

        if (pluginAction) {
            if (!root.actionInFlight) {
                root.actionInFlight = true
                root.pendingActionRow = root.selectedIndex
                root.pendingActionGeneration = root.resultsGeneration
                backend.activateActionAsync(root.results[root.selectedIndex], pluginAction, root.selectedIndex)
            }
            event.accepted = true
        } else if (event.key === Qt.Key_Backspace && root.commandMode && searchPanel.text.length === 0) {
            root.exitCommandMode()
            root.requestResults("", false)
            event.accepted = true
        } else if (event.key === Qt.Key_Escape || (ctrl && event.key === Qt.Key_BracketLeft)) {
            hideDebounce.stop()
            root.visible = false
            root.resetToEmpty()
            backend.notifyHidden()
            event.accepted = true
        } else if (event.key === Qt.Key_Return || event.key === Qt.Key_Enter) {
            if (root.searchPending) {
                // On-screen results belong to the previous query: remember
                // the Enter (and Alt) for the final results instead.
                root.pendingSubmit = true
                root.pendingSecondary = (event.modifiers & Qt.AltModifier) !== 0
            } else if (root.results.length > 0) {
                root.launchRow(root.selectedIndex, (event.modifiers & Qt.AltModifier) !== 0)
            }
            event.accepted = true
        } else if (event.key === Qt.Key_Down || (ctrl && event.key === Qt.Key_N)) {
            if (root.results.length > 0) {
                root.selectedIndex = (root.selectedIndex + 1) % root.results.length
                root.previewSelectedTheme()
            }
            event.accepted = true
        } else if (event.key === Qt.Key_Up || (ctrl && event.key === Qt.Key_P)) {
            if (root.results.length > 0) {
                root.selectedIndex = (root.selectedIndex - 1 + root.results.length) % root.results.length
                root.previewSelectedTheme()
            }
            event.accepted = true
        }
    }

    // === Backend events ===
    Connections {
        target: backend
        function onPaletteChanged() {
            root.detailGeneration += 1
            root.refreshTheme()
        }
        function onVisibilityChanged(vis) {
            root.visible = vis
            if (vis) {
                root.refreshTheme()
                root.resetToEmpty()
                content.opacity = 1
                content.scale = 1.0
                if (root.hideCursorOnShow) {
                    root.cursorHidePending = true
                    root.cursorHidePosSet = false
                    backend.setCursorHidden(true)
                }
                searchPanel.forceInputFocus()
            } else {
                root.cursorHidePending = false
                root.cursorHidePosSet = false
                backend.setCursorHidden(false)
                root.resetToEmpty()
            }
        }
        function onQueryInjected(text, submit) {
            if (root.launchInFlight)
                return
            root.exitCommandMode()
            root.suppressTextEdit = true
            searchPanel.text = text
            searchPanel.cursorPosition = text.length
            root.suppressTextEdit = false
            root.handleSearchTextEdited(text)
            // Arm submit only after this injection's own request has
            // started (its requestResults cleared any prior intent).
            // Same synchronous turn: the queued result signal cannot be
            // delivered in between, and any later superseding request
            // clears this again via requestResults.
            root.pendingSubmit = submit
            root.pendingSecondary = false
            }
        // Async search landed (backend already dropped stale generations).
        // Apps stage (progressive): apply app results now, keep waiting
        // for the final full results (pendingSubmit only fires on final).
        // Non-preserve: existing syncResults semantics (selection reset).
        // Preserve: clamped selection kept (post-action refresh).
        function onSearchResultsReady(nextResults, preserveSelection, appsStage) {
            if (root.launchInFlight)
                return
            const startedMs = root.timingEnabled ? Date.now() : 0
            if (appsStage) {
                // Progressive apps stage (T4): runs per keystroke while the
                // full search is debounced. Show the new app rows merged
                // ahead of previous plugin rows only when those rows belong to
                // the same request generation; stale plugin rows from a previous
                // query must not leak into this query (backspace/clear case).
                const canCarryPluginRows = root.resultsSourceGeneration === root.resultsGeneration
                const pluginRows = canCarryPluginRows ? root.results.filter(r => r.kind !== "app") : []
                const merged = nextResults.concat(pluginRows)
                if (merged.length === 0) {
                    if (root.timingEnabled)
                        console.info("[timing] gui results skipped empty apps stage")
                    return
                }
                root.syncResults(merged)
                if (root.timingEnabled)
                    console.info("[timing] gui results applied (apps) ms=" + (Date.now() - startedMs).toFixed(2) + " results=" + merged.length)
                return
            }
            // Final results for the latest request: on-screen results now
            // match the typed text, so a remembered Enter may fire below.
            root.searchPending = false
            if (preserveSelection) {
                const idx = root.selectedIndex
                root.results = nextResults
                root.resultsSourceGeneration = root.resultsGeneration
                if (nextResults.length === 0) {
                    root.selectedIndex = 0
                    root.dropdownShown = false
                    resultsPanel.collapseAnimated()
                } else {
                    root.selectedIndex = Math.min(idx, nextResults.length - 1)
                    root.dropdownShown = true
                    resultsPanel.snapOpen()
                }
            } else {
                root.syncResults(nextResults)
            }
            if (root.pendingSubmit) {
                const secondary = root.pendingSecondary
                root.pendingSubmit = false
                root.pendingSecondary = false
                if (nextResults.length > 0) {
                    root.selectedIndex = 0
                    // Async completion annotates this row via
                    // handleLaunchStatus (two-press confirmation, T6).
                    root.launchRow(0, secondary)
                }
            } else {
                root.pendingSecondary = false
            }
            if (root.timingEnabled)
                console.info("[timing] gui results applied (full) ms=" + (Date.now() - startedMs).toFixed(2) + " results=" + nextResults.length)
        }
        // Streaming search chunk (T9): a finished plugin's rows append
        // without moving the selection; the initial apps chunk merges
        // like the apps stage (T4). searchPending/pendingSubmit are
        // untouched here — only the final results clear/fire them (T2).
        function onSearchChunkReady(chunkResults, pluginId, preserveSelection) {
            if (root.launchInFlight)
                return
            if (chunkResults.length === 0)
                return
            if (pluginId === "") {
                const canCarryPluginRows = root.resultsSourceGeneration === root.resultsGeneration
                const pluginRows = canCarryPluginRows ? root.results.filter(r => r.kind !== "app") : []
                const merged = chunkResults.concat(pluginRows)
                if (merged.length === 0)
                    return
                if (preserveSelection) {
                    root.results = merged
                    root.resultsSourceGeneration = root.resultsGeneration
                    if (root.selectedIndex >= merged.length)
                        root.selectedIndex = merged.length - 1
                    root.dropdownShown = true
                    resultsPanel.snapOpen()
                } else {
                    root.syncResults(merged)
                }
                return
            }
            const wasEmpty = root.results.length === 0
            root.results = root.results.concat(chunkResults)
            root.resultsSourceGeneration = root.resultsGeneration
            if (root.selectedIndex >= root.results.length)
                root.selectedIndex = root.results.length - 1
            if (wasEmpty) {
                root.dropdownShown = true
                resultsPanel.reveal()
            } else {
                resultsPanel.snapOpen()
            }
        }
        // Async launch landed (T6): annotate only if the captured row
        // still belongs to the current results generation.
        function onLaunchFinished(res, rowIndex) {
            const annotate = rowIndex === root.pendingLaunchRow
                && root.pendingLaunchGeneration === root.resultsGeneration
            root.launchInFlight = false
            root.pendingLaunchRow = -1
            root.pendingLaunchGeneration = -1
            root.pendingLaunchIndicator = "default"
            root.pendingLaunchMessage = "Please wait…"
            root.pendingLaunchTargetName = ""
            root.pendingLaunchTargetIcon = ""
            root.pendingLaunchSpin = true
            root.pendingLaunchAnimateBorder = true
            if (annotate)
                root.handleLaunchStatus(res, rowIndex)
        }
        // Async plugin action landed (T6): refresh preserving selection
        // only on success against the current results generation.
        function onActionFinished(ok, rowIndex) {
            const valid = rowIndex === root.pendingActionRow
                && root.pendingActionGeneration === root.resultsGeneration
            root.actionInFlight = false
            root.pendingActionRow = -1
            root.pendingActionGeneration = -1
            if (ok && valid)
                root.refreshResultsPreservingSelection()
        }
    }

    // Auto-hide when the overlay loses focus, debounced (T8): a transient
    // focus flicker (compositor panel grabs, activation races) that
    // returns within the interval cancels the hide instead of closing;
    // sustained focus loss hides as before, just 40 ms later.
    // 250ms spam guard for live position cycling (see cycleSearchPosition).
    Timer {
        id: positionDebounce
        interval: 250
        repeat: false
    }

    Timer {
        id: hideDebounce
        interval: 40
        repeat: false
        onTriggered: {
            if (!root.active && root.visible && !root.launchInFlight) {
                root.visible = false
                root.resetToEmpty()
                backend.notifyHidden()
            }
        }
    }

    onActiveChanged: {
        if (!active && visible && !root.launchInFlight) {
            hideDebounce.restart()
        } else if (active) {
            hideDebounce.stop()
        }
    }

    Item {
        id: content
        anchors.fill: parent
        transformOrigin: root.searchPosition === "bottom" ? Item.Bottom : Item.Top

        // Restore cursor on mouse movement (hideCursorOnShow only hides initially).
        HoverHandler {
            enabled: root.visible && root.hideCursorOnShow && root.cursorHidePending
            onPointChanged: {
                const p = point.position
                if (!root.cursorHidePosSet) {
                    root.cursorHidePos = Qt.point(p.x, p.y)
                    root.cursorHidePosSet = true
                    return
                }
                if (Math.abs(p.x - root.cursorHidePos.x) > 2 || Math.abs(p.y - root.cursorHidePos.y) > 2) {
                    root.cursorHidePending = false
                    backend.setCursorHidden(false)
                }
            }
        }

        SearchPanel {
            id: searchPanel
            y: root.searchY
            height: root.searchHeight
            radius: root.searchRadius
            searchBarIcon: root.searchBarIcon
            placeholder: root.commandPlaceholder !== "" ? root.commandPlaceholder : "Search…"
            decorationBorder: root.searchBarDecoration.border || ""
            decorationColor: root.searchBarDecoration.borderColor || ""
            decorationWidth: root.searchBarDecoration.borderWidth || 0
            decorationSuppressed: searchbarLoader.status === Loader.Ready
            animateDecor: root.animateSearch
            busy: root.launchInFlight && root.pendingLaunchIndicator !== "none"
            locked: root.launchInFlight
            busyMessage: root.pendingLaunchMessage
            targetName: root.pendingLaunchTargetName
            targetIcon: root.pendingLaunchTargetIcon
            spinIcon: root.pendingLaunchSpin
            animateBorder: root.pendingLaunchAnimateBorder
            indicatorSlot: root.launchIndicatorSlot
            indicatorGeneration: root.detailGeneration

            onTextEdited: (text) => root.handleSearchTextEdited(text)
            onClearRequested: {
                root.resetToEmpty()
                searchPanel.forceInputFocus()
            }
            onKeyPressed: (event) => root.handleKey(event)
        }

        // Plugin QML searchbar slot (task C3): display-only component for
        // the selected result's plugin, overlaid exactly on the search
        // pill. Any load/bind failure hides it; the declarative
        // ui.searchBar decoration underneath remains the fallback.
        Loader {
            id: searchbarLoader
            y: root.searchY
            width: parent ? parent.width : 0
            height: root.searchHeight
            active: !!(root.searchbarSlot && root.searchbarSlot.source)
            source: active ? root.searchbarSlot.source + "?reload=" + root.detailGeneration : ""
            asynchronous: true
            visible: status === Loader.Ready && item !== null

            onLoaded: root.syncSearchbarItem()
            onStatusChanged: {
                if (status === Loader.Error)
                    console.warn("neoscope searchbar slot failed:", root.searchbarSlot.plugin, root.searchbarSlot.slot, source)
            }
        }

        ResultsPanel {
            id: resultsPanel
            panelY: root.resultsY
            listHeight: root.activeListHeight
            slideOffset: root.slideOffset
            rowHeight: root.rowHeight
            rowSpacing: root.rowSpacing
            rowRadius: root.searchRadius
            slotGeneration: root.detailGeneration
            animateReveal: root.animateSearch
            animatePosition: root.animateSearchPosition
            hoverSuppressed: root.hideCursorOnShow && root.cursorHidePending
            results: root.results
            selectedIndex: root.selectedIndex

            onEntryActivated: (entry, index) => root.launchRow(index, false)
            onEntryHovered: (index) => {
                if (root.hideCursorOnShow && root.cursorHidePending)
                    return
                root.selectedIndex = index
                backend.clearColorschemePreview()
            }
        }

        // Plugin QML detail slot (task C2): display-only component for the
        // selected result's plugin, below the results list (above it when
        // the list flips up). Any load/bind failure hides it (fallback: no
        // panel); the overlay and daemon are unaffected.
        Loader {
            id: detailLoader
            y: root.listAbove
                ? resultsPanel.y - detailLoader.height - root.listGap
                : resultsPanel.y + resultsPanel.height + root.listGap
            width: parent ? parent.width : 0
            height: item ? (item["implicitHeight"] || 0) : 0
            active: !!(root.detailSlot && root.detailSlot.source)
            source: active ? root.detailSlot.source + "?reload=" + root.detailGeneration : ""
            asynchronous: true
            visible: status === Loader.Ready && item !== null

            onLoaded: root.syncDetailItem()
            onStatusChanged: {
                if (status === Loader.Error)
                    console.warn("neoscope detail slot failed:", root.detailSlot.plugin, root.detailSlot.slot, source)
            }
        }

    }

}
