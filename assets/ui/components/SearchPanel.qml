import QtQuick
import QtQuick.Controls.Basic
import QtQuick.Layouts

// The search pill: leading icon (default glyph or plugin search-bar icon),
// the query field, and the clear button.
Item {
    id: root

    property string searchBarIcon: ""
    property string placeholder: "Search…"

    // Generic searchbar decoration from result.ui.searchBar (task B1):
    // decorationBorder "" = default theme frame, "none" = no frame,
    // "solid" = decorationColor frame. (Rainbow is provided by plugin
    // QML searchbar slot, not a core preset.)
    // decorationWidth 0 = unset
    // (theme default frame thickness, 3 units at uiScale 1).
    property string decorationBorder: ""
    property string decorationColor: ""
    property int decorationWidth: 0
    // When a plugin QML searchbar slot is loaded, suppress the
    // declarative frame so the slot provides the decoration (task C3).
    property bool decorationSuppressed: false
    property bool animateDecor: false

    // Launch loading state: `locked` blocks editing/search input, `busy`
    // additionally shows the loader visual (indicator: "none" waits locked
    // without a visual).
    property bool busy: false
    property bool locked: false
    property string busyMessage: "Please wait…"
    property string targetName: ""
    property string targetIcon: ""
    property bool spinIcon: true
    property bool animateBorder: true
    property var indicatorSlot: ({})
    property int indicatorGeneration: 0

    readonly property bool solidActive: decorationBorder === "solid"
    readonly property int frameMargin: Math.round((decorationWidth > 0 ? decorationWidth : 3) * Theme.uiScale)
    property real radius: Math.round(height / 2)

    readonly property string indicatorPlaceholder: {
        if (!root.busy)
            return ""
        const item = indicatorLoader.item
        if (item && item.placeholder && String(item.placeholder).length > 0)
            return String(item.placeholder)
        return root.busyMessage !== "" ? root.busyMessage : "Please wait…"
    }
    readonly property bool indicatorSpin: root.busy && indicatorLoader.item !== null
        && indicatorLoader.item.spinLeadingIcon === true
    readonly property string indicatorIconSource: {
        if (!root.busy)
            return ""
        const item = indicatorLoader.item
        return (item && item.iconSource) ? String(item.iconSource) : ""
    }
    readonly property string indicatorBorderColor: {
        if (!root.busy)
            return ""
        const item = indicatorLoader.item
        return (item && item.borderColor) ? String(item.borderColor) : ""
    }

    property alias text: queryInput.text
    property alias cursorPosition: queryInput.cursorPosition

    signal keyPressed(var event)
    signal textEdited(string text)
    signal clearRequested()

    function forceInputFocus() {
        queryInput.forceActiveFocus()
    }

    function resolveIconSource(src) {
        if (src === "")
            return ""
        if (src.indexOf(":") >= 0 || src.charAt(0) === "/")
            return src
        return "image://theme/" + encodeURIComponent(src)
    }

    function syncIndicatorItem() {
        const item = indicatorLoader.item
        if (!item)
            return
        try {
            item.running = root.busy
            item.message = root.busyMessage
            item.themePal = Theme.pal
            item.uiScale = Theme.uiScale
            item.searchBarIcon = root.searchBarIcon
            item.targetName = root.targetName
            item.targetIcon = root.targetIcon
            item.spinIcon = root.spinIcon
            item.animateBorder = root.animateBorder
        } catch (e) {
            console.warn("neoscope launch indicator slot context failed:", e)
        }
    }

    onBusyChanged: {
        if (!root.busy)
            leadingIcon.rotation = 0
        root.syncIndicatorItem()
    }
    onIndicatorSpinChanged: {
        if (!root.indicatorSpin)
            leadingIcon.rotation = 0
    }
    onBusyMessageChanged: root.syncIndicatorItem()
    onTargetNameChanged: root.syncIndicatorItem()
    onTargetIconChanged: root.syncIndicatorItem()
    onSpinIconChanged: root.syncIndicatorItem()
    onAnimateBorderChanged: root.syncIndicatorItem()
    onIndicatorSlotChanged: root.syncIndicatorItem()
    onSearchBarIconChanged: root.syncIndicatorItem()
    Component.onCompleted: root.syncIndicatorItem()

    x: 0
    width: parent ? parent.width : 0
    height: Math.round(90 * Theme.uiScale)

    // Opaque panel background.
    Rectangle {
        id: panelBackground
        anchors.fill: parent
        radius: root.radius
        color: root.decorationBorder === "none" ? Theme.fieldBg : Theme.panelBg
    }

    // Border frame (same inset to avoid layout shift).
    Rectangle {
        id: normalBorder
        anchors.fill: parent
        radius: root.radius
        color: root.indicatorBorderColor !== "" ? root.indicatorBorderColor
            : (root.solidActive && root.decorationColor !== "" ? root.decorationColor
            : (queryInput.activeFocus ? Theme.accentColor : Theme.borderColor))
        opacity: (root.decorationBorder === "none" || root.decorationSuppressed) ? 0 : 1
        visible: opacity > 0

        Behavior on color {
            enabled: root.animateDecor && root.indicatorBorderColor === ""
            ColorAnimation { duration: 240; easing.type: Easing.OutCubic }
        }
    }

    Rectangle {
        id: innerPanel
        anchors.fill: parent
        anchors.margins: root.frameMargin
        radius: Math.round(height / 2)
        color: Theme.fieldBg
        border.color: "transparent"
        border.width: 0

        RowLayout {
            anchors.fill: parent
            anchors.leftMargin: Math.round(32 * Theme.uiScale)
            anchors.rightMargin: Math.round(24 * Theme.uiScale)
            spacing: Math.round(20 * Theme.uiScale)

            Item {
                id: leadingIcon
                Layout.preferredWidth: Math.round(56 * Theme.uiScale)
                Layout.preferredHeight: Math.round(56 * Theme.uiScale)
                transformOrigin: Item.Center

                NumberAnimation on rotation {
                    running: root.indicatorSpin
                    from: 0
                    to: 360
                    duration: 900
                    loops: Animation.Infinite
                }

                Text {
                    anchors.centerIn: parent
                    text: "⌕"
                    color: queryInput.activeFocus ? Theme.accentColor : Theme.mutedColor
                    font.pixelSize: Math.round(56 * Theme.uiScale)
                    opacity: root.searchBarIcon === "" && root.indicatorIconSource === "" ? 1 : 0
                    visible: opacity > 0

                    Behavior on opacity {
                        enabled: root.animateDecor
                        NumberAnimation {
                            duration: 150
                            easing.type: Easing.OutCubic
                        }
                    }
                }

                Image {
                    anchors.centerIn: parent
                    width: Math.round(44 * Theme.uiScale)
                    height: Math.round(44 * Theme.uiScale)
                    sourceSize.width: Math.round(44 * Theme.uiScale)
                    sourceSize.height: Math.round(44 * Theme.uiScale)
                    source: root.searchBarIcon !== "" && root.indicatorIconSource === ""
                        ? "image://theme/" + encodeURIComponent(root.searchBarIcon) : ""
                    asynchronous: true
                    opacity: status === Image.Ready && root.indicatorIconSource === "" ? 1 : 0
                    visible: opacity > 0

                    Behavior on opacity {
                        enabled: root.animateDecor
                        NumberAnimation {
                            duration: 150
                            easing.type: Easing.OutCubic
                        }
                    }
                }

                Image {
                    anchors.centerIn: parent
                    width: Math.round(44 * Theme.uiScale)
                    height: Math.round(44 * Theme.uiScale)
                    sourceSize.width: Math.round(44 * Theme.uiScale)
                    sourceSize.height: Math.round(44 * Theme.uiScale)
                    source: root.indicatorIconSource !== ""
                        ? root.resolveIconSource(root.indicatorIconSource) : ""
                    asynchronous: true
                    opacity: status === Image.Ready && root.indicatorIconSource !== "" ? 1 : 0
                    visible: opacity > 0
                }
            }

            TextField {
                id: queryInput
                Layout.fillWidth: true
                placeholderText: root.busy ? "" : root.placeholder
                color: root.busy ? "transparent" : Theme.fgColor
                placeholderTextColor: Theme.mutedColor
                selectedTextColor: Theme.fgColor
                selectionColor: Theme.itemActiveBg
                font.pixelSize: Math.round(30 * Theme.uiScale)
                readOnly: root.busy || root.locked
                selectByMouse: !root.busy && !root.locked
                cursorVisible: !(root.busy || root.locked)
                background: Item {}

                onTextChanged: root.textEdited(text)
                Keys.onPressed: (event) => root.keyPressed(event)

                Text {
                    anchors.fill: parent
                    verticalAlignment: Text.AlignVCenter
                    text: root.indicatorPlaceholder
                    color: Theme.mutedColor
                    font.pixelSize: Math.round(30 * Theme.uiScale)
                    elide: Text.ElideRight
                    visible: root.busy
                    z: 2
                }
            }

            Rectangle {
                opacity: queryInput.text.length > 0 && !root.busy && !root.locked ? 1 : 0
                visible: opacity > 0
                Layout.preferredWidth: Math.round(48 * Theme.uiScale)
                Layout.preferredHeight: Math.round(48 * Theme.uiScale)
                radius: Math.round(24 * Theme.uiScale)
                color: clearArea.containsMouse ? Theme.itemHoverBg : "transparent"

                Behavior on opacity {
                    NumberAnimation {
                        duration: 120
                        easing.type: Easing.OutCubic
                    }
                }

                Text {
                    anchors.centerIn: parent
                    text: "×"
                    color: Theme.mutedColor
                    font.pixelSize: Math.round(28 * Theme.uiScale)
                }

                MouseArea {
                    id: clearArea
                    anchors.fill: parent
                    enabled: queryInput.text.length > 0 && !root.busy && !root.locked
                    hoverEnabled: true
                    onClicked: root.clearRequested()
                }
            }
        }
    }

    // Global launchIndicator UI slot; falls back to the core spinner if no
    // plugin provides one. The loaded component is data-only and drives the
    // search field visuals through its properties.
    Loader {
        id: indicatorLoader
        width: 0
        height: 0
        active: root.busy
        asynchronous: true
        visible: false
        source: active
            ? (root.indicatorSlot && root.indicatorSlot.source
                ? root.indicatorSlot.source + "?reload=" + root.indicatorGeneration
                : "LoadingSpinner.qml")
            : ""
        onLoaded: root.syncIndicatorItem()
        onStatusChanged: {
            if (status === Loader.Error)
                console.warn("neoscope launch indicator slot failed:", root.indicatorSlot && root.indicatorSlot.plugin ? root.indicatorSlot.plugin : "fallback", source)
        }
    }

}
