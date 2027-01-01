import QtQuick

// Dropdown results list with reveal/collapse motion. Positioning and
// sizing inputs come from Main.qml (which owns the screen/flip math).
Rectangle {
    id: panel

    property var results: []
    property int selectedIndex: 0
    property int panelY: 0
    property int listHeight: 0
    property int slideOffset: 0
    property int rowHeight: 0
    property int rowSpacing: 0
    property int rowRadius: 0
    property int slotGeneration: 0
    property bool animateReveal: false
    // Live position-toggle animation (top-level animateSearchPosition);
    // independent of animateReveal so it can be enabled on its own.
    property bool animatePosition: false

    Behavior on panelY {
        enabled: panel.animatePosition
        NumberAnimation { duration: 200; easing.type: Easing.OutCubic }
    }
    property bool hoverSuppressed: false

    signal entryActivated(var entry, int index)
    signal entryHovered(int index)

    // True while playing the close animation after results became empty.
    property bool closing: false

    // Collapse instantly (hidden/empty list, or window hide/reset).
    function collapse() {
        closing = false
        dropdownReveal.stop()
        dropdownCollapse.stop()
        opacity = 0
        y = panelY + slideOffset
    }

    // Animated collapse for non-empty -> empty transitions (cancelable).
    function collapseAnimated() {
        dropdownReveal.stop()
        if (!animateReveal || opacity <= 0) {
            collapse()
            return
        }
        closing = true
        collapseOpacityAnim.from = opacity
        collapseYAnim.from = y
        dropdownCollapse.restart()
    }

    // First results: slide + fade in (one-shot; no per-keystroke relayout).
    function reveal() {
        closing = false
        dropdownCollapse.stop()
        if (!animateReveal) {
            snapOpen()
            return
        }
        revealOpacityAnim.from = opacity
        revealYAnim.from = y
        dropdownReveal.restart()
    }

    // Results already visible: snap open, keep position.
    function snapOpen() {
        closing = false
        dropdownReveal.stop()
        dropdownCollapse.stop()
        opacity = 1
        y = panelY
    }

    visible: results.length > 0 || closing || dropdownReveal.running
    x: 0
    y: panelY + slideOffset
    opacity: 0
    width: parent ? parent.width : 0
    height: listHeight
    radius: rowRadius
    color: Theme.panelBg
    clip: true

    // Keep position correct when layout flips while visible/snapped (no y Behavior).
    onPanelYChanged: {
        if (!dropdownReveal.running)
            y = results.length > 0 && opacity > 0 ? panelY : panelY + slideOffset
    }

    // Reveal animation only (triggered by reveal()). Height/y are NOT given
    // Behaviors on purpose: height changes every time result count changes
    // during typing, and animating layout would add per-frame relayout cost.
    ParallelAnimation {
        id: dropdownReveal

        NumberAnimation {
            id: revealOpacityAnim
            target: panel
            property: "opacity"
            to: 1
            duration: 180
            easing.type: Easing.OutCubic
        }

        NumberAnimation {
            id: revealYAnim
            target: panel
            property: "y"
            to: panel.panelY
            duration: 180
            easing.type: Easing.OutCubic
        }
    }

    // Collapse animation for non-empty -> 0 transitions (cancelable, gated by animateReveal).
    ParallelAnimation {
        id: dropdownCollapse

        onFinished: {
            panel.closing = false
            panel.opacity = 0
            panel.y = panel.panelY + panel.slideOffset
        }

        NumberAnimation {
            id: collapseOpacityAnim
            target: panel
            property: "opacity"
            to: 0
            duration: 140
            easing.type: Easing.InCubic
        }

        NumberAnimation {
            id: collapseYAnim
            target: panel
            property: "y"
            to: panel.panelY + panel.slideOffset
            duration: 140
            easing.type: Easing.InCubic
        }
    }

    ListView {
        id: resultsList
        anchors.fill: parent
        anchors.margins: Math.round(8 * Theme.uiScale)
        clip: true
        spacing: panel.rowSpacing
        model: panel.results
        currentIndex: panel.selectedIndex
        highlightMoveDuration: 100

        delegate: ResultRow {
            entry: modelData
            isSelected: index === panel.selectedIndex
            rowHeight: panel.rowHeight
            rowRadius: panel.rowRadius
            slotGeneration: panel.slotGeneration
            hoverSuppressed: panel.hoverSuppressed
            onActivated: (entry) => panel.entryActivated(entry, index)
            onHovered: panel.entryHovered(index)
        }
    }
}
