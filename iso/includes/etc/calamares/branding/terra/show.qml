import QtQuick 2.15

Rectangle {
    color: "black"
    function onActivate() {}
    function onLeave() {}
    Image { id: logo; anchors.centerIn: parent; width: 220; height: 220; source: "logo.png" }
    Text {
        anchors { top: logo.bottom; topMargin: 20; horizontalCenter: parent.horizontalCenter }
        text: "Giving this computer a second life\nTake out the USB stick or disc when it restarts"
        horizontalAlignment: Text.AlignHCenter
        color: "white"
        font.pixelSize: 24
    }
}
