import QtQuick

// Core fallback launch indicator used only when no plugin provides a
// global `launchIndicator` UI slot. Mirrors the slot contract.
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
    property string borderColor: running && animateBorder
        ? (themePal && themePal.accent ? String(themePal.accent) : "#89b4fa")
        : ""
}
