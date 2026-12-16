import QtQuick
import QtQuick.Controls
import QtQuick.Layouts
MDialog {
    id:dialog;objectName:"homeEditor";title:Theme.t("Customize Home");modal:true;standardButtons:Dialog.Close
    width:Math.min(580,parent.width-48);height:Math.min(540,parent.height-48,Math.max(1,sections.length)*70+280)
    readonly property var sections: {app.sections;app.pins;app.homeOrder;app.hiddenHomeSections;return visible&&app.page==="home"?app.homeSections(true):[];}
    // The body is built the first time the dialog opens. MDialog sets
    // `built` on aboutToShow, which runs before the enter transition, so
    // the first frame of that transition already has the content in it.
    Loader {
        anchors.fill: parent
        active: dialog.built
        sourceComponent: Component {
            ColumnLayout {anchors.fill:parent;spacing:12
                ListView {id:list;objectName:"homeEditorList";Layout.fillWidth:true;Layout.fillHeight:true;clip:true;spacing:6;model:dialog.sections;reuseItems:true
                    ScrollBar.vertical:MScrollBar {}
                    delegate:Rectangle {
                        // Hidden while pooled: a culled delegate still takes Tab (TrackRow.qml).
                        property bool pooled: false
                        visible: !pooled
                        ListView.onPooled: pooled=true
                        ListView.onReused: pooled=false
                        required property var modelData;required property int index;width:list.width;height:64;radius:Theme.shapeLarge;color:Theme.high
                        RowLayout {anchors.fill:parent;anchors.margins:8;spacing:4
                            MSwitch {objectName:"homeVisible_"+index;text:Theme.t(modelData.title);leftPadding:8;Layout.fillWidth:true;checked:modelData.shown;onToggled:app.showHomeSection(modelData.title,checked)}
                            MButton {objectName:"homeUp_"+index;symbol:"back";rotation:90;tip:Theme.t("Move up");Accessible.name:Theme.tf("Move %1 up",[Theme.t(modelData.title)]);enabled:index>0;onClicked:app.moveHomeSection(modelData.title,-1)}
                            MButton {objectName:"homeDown_"+index;symbol:"back";rotation:-90;tip:Theme.t("Move down");Accessible.name:Theme.tf("Move %1 down",[Theme.t(modelData.title)]);enabled:index<list.count-1;onClicked:app.moveHomeSection(modelData.title,1)}
                        }
                    }
                    SungText {anchors.centerIn:parent;text:app.busy?Theme.t("Loading Home…"):Theme.t("No Home sections available");visible:list.count===0;color:Theme.muted}
                }
                MButton {objectName:"homeLayoutReset";text:Theme.t("Reset layout");leftAligned:true;contentInset:16;onClicked:app.resetHomeLayout()}
            }
        }
    }
}
