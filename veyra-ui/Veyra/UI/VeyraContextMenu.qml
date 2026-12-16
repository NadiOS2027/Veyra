pragma ComponentBehavior: Bound

import QtQuick
import QtQuick.Controls
import QtQuick.Layouts

Popup {
    id: root

    property var actions: []
    property real requestedX: 0
    property real requestedY: 0

    signal triggered(string actionId, var itemData)

    function openAt(anchorItem: Item, px: real, py: real, items: var): void {
        actions = items || [];
        const pt = (anchorItem && root.parent) ? anchorItem.mapToItem(root.parent, px, py) : Qt.point(px, py);
        requestedX = pt.x;
        requestedY = pt.y;
        clampPosition();
        root.focus = true;
        open();
        Qt.callLater(clampPosition);
    }

    function clampPosition(): void {
        if (!root.parent) {
            x = requestedX;
            y = requestedY;
            return;
        }
        const pad = 10;
        const maxX = Math.max(pad, root.parent.width - implicitWidth - pad);
        const maxY = Math.max(pad, root.parent.height - implicitHeight - pad);
        x = Math.max(pad, Math.min(requestedX, maxX));
        y = Math.max(pad, Math.min(requestedY, maxY));
    }

    padding: 6
    modal: false
    focus: true
    closePolicy: Popup.CloseOnEscape | Popup.CloseOnPressOutside

    enter: Transition {
        NumberAnimation { property: "opacity"; from: 0.0; to: 1.0; duration: Tokens.animFastEffects; easing.type: Easing.BezierSpline; easing.bezierCurve: Tokens.curveExpressiveFastEffects }
        NumberAnimation { property: "scale"; from: 0.94; to: 1.0; duration: Tokens.animFastEffects; easing.type: Easing.BezierSpline; easing.bezierCurve: Tokens.curveExpressiveFastEffects }
    }

    exit: Transition {
        NumberAnimation { property: "opacity"; from: 1.0; to: 0.0; duration: 110 }
    }

    background: StyledRect {
        radius: Tokens.radiusLargeIncreased
        color: Theme.surfaceHigh
        border.width: 1
        border.color: Theme.outlineVariant
    }

    contentItem: ColumnLayout {
        id: menuCol

        implicitWidth: Math.max(228, menuCol.childrenRect.width)
        spacing: 2

        Repeater {
            model: root.actions

            delegate: Item {
                id: entryWrap

                required property var modelData
                readonly property bool isSep: Boolean(modelData && modelData.type === "separator")
                readonly property bool itemEnabled: modelData?.enabled !== false
                readonly property bool isDestructive: Boolean(modelData?.destructive)

                Layout.fillWidth: true
                Layout.preferredWidth: isSep ? 160 : Math.max(244, rowLayout.implicitWidth + 24)
                Layout.preferredHeight: isSep ? 9 : 44

                Rectangle {
                    visible: entryWrap.isSep
                    anchors.left: parent.left
                    anchors.right: parent.right
                    anchors.verticalCenter: parent.verticalCenter
                    anchors.leftMargin: Tokens.spaceSmall
                    anchors.rightMargin: Tokens.spaceSmall
                    height: 1
                    color: Theme.outlineVariant
                }

                StyledRect {
                    visible: !entryWrap.isSep
                    anchors.fill: parent
                    radius: Tokens.radiusMedium
                    color: "transparent"
                    opacity: entryWrap.itemEnabled ? 1.0 : 0.42

                    RowLayout {
                        id: rowLayout

                        anchors.fill: parent
                        anchors.leftMargin: Tokens.spaceMedium
                        anchors.rightMargin: Tokens.spaceMedium
                        spacing: Tokens.spaceMedium

                        VeyraIcon {
                            visible: Boolean(entryWrap.modelData?.icon)
                            text: String(entryWrap.modelData?.icon || "")
                            fill: entryWrap.modelData?.checked ? 1.0 : 0.0
                            color: entryWrap.isDestructive
                                ? Theme.error
                                : (entryWrap.modelData?.checked ? Theme.primary : Theme.ink)
                            font.pointSize: Tokens.pointIconSmall
                            opticalSize: 20
                        }

                        VeyraText {
                            Layout.fillWidth: true
                            text: String(entryWrap.modelData?.text || "")
                            color: entryWrap.isDestructive ? Theme.error : Theme.ink
                            font.pointSize: Tokens.pointBodyMedium
                            font.weight: entryWrap.modelData?.checked ? Font.DemiBold : Font.Normal
                        }

                        VeyraIcon {
                            visible: Boolean(entryWrap.modelData?.checked)
                            text: "check"
                            color: Theme.primary
                            font.pointSize: Tokens.pointIconSmall
                            opticalSize: 20
                        }

                        VeyraText {
                            visible: Boolean(entryWrap.modelData?.shortcut)
                            text: String(entryWrap.modelData?.shortcut || "")
                            color: Theme.inkMuted
                            font.family: Tokens.fontMono
                            font.pointSize: Tokens.pointLabelSmall
                        }
                    }

                    StateLayer {
                        radius: Tokens.radiusMedium
                        disabled: !entryWrap.itemEnabled
                        color: entryWrap.isDestructive ? Theme.error : Theme.ink
                        onClicked: mouse => {
                            if (mouse.button !== Qt.LeftButton || !entryWrap.itemEnabled)
                                return;
                            const id = String(entryWrap.modelData?.id || "");
                            const data = entryWrap.modelData?.data;
                            root.focus = false;
                            root.close();
                            root.triggered(id, data);
                        }
                    }
                }
            }
        }
    }
}
