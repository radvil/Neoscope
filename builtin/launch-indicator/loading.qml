import QtQuick

// Default launch indicator slot. Display/logic-only component: SearchPanel
// reads placeholder, spinLeadingIcon, iconSource and borderColor from here
// and applies them to the search field visuals.
Item {
    id: root

    property bool running: false
    property string message: "Please wait…"
    property var themePal: ({})
    property real uiScale: 1
    property string searchBarIcon: ""
    property string targetName: ""
    property string targetIcon: ""
    property bool spinIcon: true
    property bool animateBorder: true

    property string placeholder: running ? (message !== "" ? message : "Please wait…") : ""
    property bool spinLeadingIcon: running && spinIcon
    property string iconSource: running
        ? (targetIcon !== "" ? targetIcon : "emblem-synchronizing")
        : ""
    property int colorIndex: 0

    readonly property var borderColors: [
        "#89b4fa", "#a6e3a1", "#f9e2af", "#fab387", "#f38ba8", "#cba6f7", "#89dceb"
    ]
    property string borderColor: running && animateBorder
        ? String(borderColors[colorIndex % borderColors.length])
        : ""

    Timer {
        interval: 500
        repeat: true
        running: root.running && root.animateBorder
        onTriggered: root.colorIndex = (root.colorIndex + 1) % root.borderColors.length
    }
}
