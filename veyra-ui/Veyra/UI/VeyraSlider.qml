import QtQuick
import QtQuick.Layouts

Item {
    id: root

    property real from: 0.0
    property real to: 100.0
    property real stepSize: 1.0
    property real value: 0.0
    property string unit: ""
    property int decimals: 0

    signal moved(real newValue)

    implicitWidth: 240
    implicitHeight: 36
    activeFocusOnTab: enabled
    opacity: enabled ? 1.0 : 0.45

    readonly property real span: Math.max(0.0001, to - from)
    readonly property real norm: Math.max(0.0, Math.min(1.0, (value - from) / span))

    function quantizeAndEmit(rawVal: real): void {
        if (!enabled)
            return;
        const clamped = Math.max(from, Math.min(to, rawVal));
        const snapped = stepSize > 0 ? from + Math.round((clamped - from) / stepSize) * stepSize : clamped;
        const bounded = Math.max(from, Math.min(to, snapped));
        const factor = Math.pow(10, Math.max(0, decimals));
        const rounded = Math.round(bounded * factor) / factor;
        moved(rounded);
    }

    Accessible.role: Accessible.Slider
    Accessible.name: "Slider"

    Keys.onLeftPressed: event => {
        event.accepted = true;
        quantizeAndEmit(value - (stepSize > 0 ? stepSize : span / 20));
    }
    Keys.onRightPressed: event => {
        event.accepted = true;
        quantizeAndEmit(value + (stepSize > 0 ? stepSize : span / 20));
    }

    RowLayout {
        anchors.fill: parent
        spacing: Tokens.spaceMedium

        Item {
            id: trackWrap

            Layout.fillWidth: true
            Layout.preferredHeight: 32

            StyledRect {
                anchors.verticalCenter: parent.verticalCenter
                width: parent.width
                height: 6
                radius: 3
                color: Theme.surfaceHighest

                StyledRect {
                    width: Math.max(height, parent.width * root.norm)
                    height: parent.height
                    radius: parent.radius
                    color: Theme.primary
                }
            }

            Rectangle {
                id: handle

                width: 18
                height: 18
                radius: 9
                x: Math.max(0, Math.min(trackWrap.width - width, root.norm * (trackWrap.width - width)))
                anchors.verticalCenter: parent.verticalCenter
                color: Theme.primary
                border.width: root.activeFocus ? 2 : 0
                border.color: Theme.ink
            }

            MouseArea {
                anchors.fill: parent
                enabled: root.enabled
                cursorShape: enabled ? Qt.PointingHandCursor : Qt.ArrowCursor
                onPressed: mouse => {
                    root.forceActiveFocus();
                    const usable = Math.max(1, trackWrap.width - handle.width);
                    const ratio = Math.max(0, Math.min(1, (mouse.x - handle.width / 2) / usable));
                    root.quantizeAndEmit(root.from + ratio * root.span);
                }
                onPositionChanged: mouse => {
                    if (!pressed)
                        return;
                    const usable = Math.max(1, trackWrap.width - handle.width);
                    const ratio = Math.max(0, Math.min(1, (mouse.x - handle.width / 2) / usable));
                    root.quantizeAndEmit(root.from + ratio * root.span);
                }
            }
        }

        StyledRect {
            color: Theme.surfaceHighest
            radius: Tokens.radiusSmall
            implicitWidth: Math.max(54, valText.implicitWidth + Tokens.spaceSmall * 2)
            implicitHeight: 26

            VeyraText {
                id: valText

                anchors.centerIn: parent
                text: `${Number(root.value).toFixed(root.decimals)}${root.unit}`
                font.family: Tokens.fontMono
                font.pointSize: Tokens.pointLabelSmall
                color: Theme.ink
            }
        }
    }
}
