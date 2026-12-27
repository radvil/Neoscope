import QtQuick
import QtQuick.Controls

Rectangle {
    id: panel

    property var backend

    implicitHeight: 72
    color: "#2b2b3d"
    radius: 6

    Text {
        anchors.centerIn: parent
        color: "white"
        text: panel.backend ? qsTr("PluginPanel.qml loaded; backend.count = %1").arg(panel.backend.count) : qsTr("PluginPanel.qml loaded; backend not set yet")
    }
}
