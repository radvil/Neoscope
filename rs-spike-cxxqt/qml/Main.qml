import QtQuick
import QtQuick.Controls
import QtQuick.Layouts
import com.example.neoscope_spike

ApplicationWindow {
    id: root

    property Backend backend: Backend {}

    visible: true
    width: 560
    height: 420
    title: qsTr("Neoscope bridge spike (CXX-Qt)")

    Component.onCompleted: backend.greet()

    ColumnLayout {
        anchors.fill: parent
        anchors.margins: 16
        spacing: 12

        Text {
            text: qsTr("backend.message:")
        }

        Text {
            Layout.fillWidth: true
            text: root.backend.message
            wrapMode: Text.WordWrap
        }

        Text {
            text: qsTr("backend.count: %1").arg(root.backend.count)
        }

        Text {
            id: pingLabel
            Layout.fillWidth: true
            text: qsTr("(no ping signal received yet)")
            wrapMode: Text.WordWrap
        }

        Button {
            text: qsTr("Call Rust: backend.greet()")
            onClicked: root.backend.greet()
        }

        Button {
            text: qsTr("Call Rust: backend.sayHello()")
            onClicked: root.backend.sayHello()
        }

        RowLayout {
            spacing: 8

            Image {
                source: "image://theme/actions/search"
                sourceSize.width: 32
                sourceSize.height: 32
                fillMode: Image.PreserveAspectFit

                onStatusChanged: {
                    if (status === Image.Error)
                        console.log("SPIKE image://theme FAILED status=", status, "source=", source);
                    else if (status === Image.Ready)
                        console.log("SPIKE image://theme OK");
                }
            }

            Text {
                text: qsTr("image://theme/actions/search (icon should be visible at left)")
            }
        }

        Loader {
            id: pluginLoader

            Layout.fillWidth: true
            source: Qt.resolvedUrl("PluginPanel.qml")

            onLoaded: {
                if (status === Loader.Ready)
                    item.backend = root.backend;
            }
        }

        Item {
            Layout.fillHeight: true
        }
    }

    Connections {
        target: root.backend

        function onPinged(msg) {
            console.log("SPIKE pinged signal:", msg);
            pingLabel.text = qsTr("signal pinged: %1").arg(msg);
        }
    }
}
