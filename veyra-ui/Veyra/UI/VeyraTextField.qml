import QtQuick

StyledRect {
    id: root

    property string text: ""
    property string placeholderText: ""
    property bool monospace: false
    readonly property alias currentText: input.text
    readonly property alias inputFocused: input.activeFocus

    signal committed(string value)
    signal accepted(string value)

    function setText(value: string): void {
        root.text = value;
        if (input.text !== value)
            input.text = value;
    }

    function focusInput(selectAllText: bool): void {
        input.forceActiveFocus();
        if (selectAllText)
            input.selectAll();
    }

    function focusInputRange(startPos: int, endPos: int): void {
        input.forceActiveFocus();
        const clampedStart = Math.max(0, Math.min(startPos, input.text.length));
        const clampedEnd = Math.max(clampedStart, Math.min(endPos, input.text.length));
        input.select(clampedStart, clampedEnd);
    }

    Component.onCompleted: {
        input.text = root.text;
    }

    onTextChanged: {
        if (input.text !== root.text)
            input.text = root.text;
    }

    onActiveFocusChanged: {
        if (activeFocus)
            input.forceActiveFocus();
    }

    implicitWidth: 240
    implicitHeight: 38
    radius: Tokens.radiusSmall
    color: Theme.surfaceLowest
    border.width: input.activeFocus ? 2 : 1
    border.color: input.activeFocus ? Theme.primary : Theme.outlineVariant
    opacity: enabled ? 1.0 : 0.45

    Accessible.role: Accessible.EditableText
    Accessible.name: placeholderText.length > 0 ? placeholderText : text

    TextInput {
        id: input

        anchors.fill: parent
        anchors.leftMargin: Tokens.spaceMedium
        anchors.rightMargin: Tokens.spaceMedium
        verticalAlignment: TextInput.AlignVCenter
        enabled: root.enabled
        color: Theme.ink
        selectionColor: Theme.primaryContainer
        selectedTextColor: Theme.primaryContainerInk
        font.family: root.monospace ? Tokens.fontMono : Tokens.fontSans
        font.pointSize: Tokens.pointBodySmall
        clip: true
        selectByMouse: true
        activeFocusOnTab: root.enabled

        onAccepted: {
            root.text = input.text;
            root.committed(input.text);
            root.accepted(input.text);
        }
        onActiveFocusChanged: {
            if (!activeFocus && input.text !== root.text) {
                root.text = input.text;
                root.committed(input.text);
            }
        }

        VeyraText {
            anchors.fill: parent
            verticalAlignment: Text.AlignVCenter
            text: root.placeholderText
            color: Theme.inkMuted
            font: input.font
            visible: input.text.length === 0 && !input.activeFocus
            elide: Text.ElideRight
        }
    }
}
