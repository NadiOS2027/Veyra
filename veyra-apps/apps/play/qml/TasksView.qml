pragma ComponentBehavior: Bound

import QtQuick
import QtQuick.Controls
import QtQuick.Layouts
import Veyra.UI

ColumnLayout {
    id: root

    property var expandedTaskIds: ({})

    function t(en: string, zh: string): string {
        return AppBridge.trBi(en, zh);
    }

    function toggleExpanded(taskId: string): void {
        const copy = Object.assign({}, expandedTaskIds);
        copy[taskId] = !copy[taskId];
        expandedTaskIds = copy;
    }

    spacing: Tokens.spaceMedium

    RowLayout {
        Layout.fillWidth: true
        VeyraText {
            Layout.fillWidth: true
            text: root.t("Download & Task Queue", "下载与安装任务队列")
            color: Theme.ink
            font.pointSize: Tokens.pointTitleMedium
            font.weight: Font.Bold
        }
        VeyraButton {
            text: root.t("Clear Finished", "清空已完成")
            icon: "clear_all"
            variant: "outlined"
            visible: Store.tasks.length > 0
            onClicked: Store.clearFinishedTasks()
        }
    }

    Item {
        Layout.fillWidth: true
        Layout.fillHeight: true

        ListView {
            anchors.fill: parent
            clip: true
            spacing: Tokens.spaceSmall
            model: Store.tasks
            visible: Store.tasks.length > 0

            ScrollBar.vertical: ScrollBar { policy: ScrollBar.AsNeeded }

            delegate: StyledRect {
                id: taskCard
                required property var modelData
                readonly property string tid: String(modelData.taskId || "")
                readonly property bool isExpanded: Boolean(root.expandedTaskIds[tid])

                width: ListView.view.width
                implicitHeight: tCol.implicitHeight + Tokens.spaceMedium * 2
                clip: true
                radius: Tokens.radiusLarge
                color: Theme.surfaceContainer
                border.width: 1
                border.color: Theme.outlineVariant

                ColumnLayout {
                    id: tCol
                    anchors.fill: parent
                    anchors.margins: Tokens.spaceMedium
                    spacing: Tokens.spaceSmall

                    RowLayout {
                        Layout.fillWidth: true
                        spacing: Tokens.spaceMedium

                        ColumnLayout {
                            Layout.fillWidth: true
                            Layout.minimumWidth: 0
                            spacing: 2
                            RowLayout {
                                Layout.fillWidth: true
                                spacing: Tokens.spaceSmall
                                VeyraText {
                                    Layout.fillWidth: true
                                    Layout.minimumWidth: 0
                                    text: String(taskCard.modelData.appName || "")
                                    color: Theme.ink
                                    font.pointSize: Tokens.pointTitleSmall
                                    font.weight: Font.DemiBold
                                    elide: Text.ElideRight
                                    maximumLineCount: 1
                                }
                                VeyraBadge {
                                    Layout.fillWidth: false
                                    text: taskCard.modelData.backend === "linyaps"
                                        ? root.t("Linyaps", "如意玲珑")
                                        : (taskCard.modelData.backend === "flatpak" ? "Flatpak" : String(taskCard.modelData.backend || ""))
                                    tone: taskCard.modelData.backend === "linyaps" ? "neutral" : "info"
                                }
                                VeyraBadge {
                                    Layout.fillWidth: false
                                    text: {
                                        const st = String(taskCard.modelData.state || "");
                                        if (st === "succeeded") return root.t("Completed", "已完成");
                                        if (st === "failed") return root.t("Failed", "失败");
                                        if (st === "running") return root.t("Running", "进行中");
                                        if (st === "queued") return root.t("Queued", "排队中");
                                        if (st === "canceled" || st === "cancelled") return root.t("Canceled", "已取消");
                                        return st;
                                    }
                                    tone: taskCard.modelData.state === "succeeded" ? "success"
                                        : (taskCard.modelData.state === "failed" ? "error"
                                        : (taskCard.modelData.state === "running" ? "warning" : "neutral"))
                                }
                            }
                            VeyraText {
                                Layout.fillWidth: true
                                text: String(taskCard.modelData.statusText || "")
                                color: Theme.inkMuted
                                font.pointSize: Tokens.pointBodySmall
                                elide: Text.ElideRight
                            }
                        }

                        VeyraText {
                            visible: taskCard.modelData.progress >= 0
                            text: taskCard.modelData.progress + "%"
                            color: Theme.primary
                            font.pointSize: Tokens.pointTitleSmall
                            font.weight: Font.Bold
                        }

                        VeyraButton {
                            visible: taskCard.modelData.state === "running" || taskCard.modelData.state === "queued"
                            text: root.t("Cancel", "取消")
                            variant: "outlined"
                            onClicked: Store.cancelTask(taskCard.tid)
                        }

                        VeyraButton {
                            visible: String(taskCard.modelData.logOutput || "").length > 0
                            text: taskCard.isExpanded ? root.t("Hide Log", "收起日志") : root.t("Log", "日志")
                            variant: "text"
                            onClicked: root.toggleExpanded(taskCard.tid)
                        }
                    }

                    Rectangle {
                        visible: taskCard.modelData.state === "running"
                        Layout.fillWidth: true
                        height: 6
                        radius: 3
                        color: Theme.surfaceHighest
                        Rectangle {
                            width: parent.width * (taskCard.modelData.progress >= 0
                                ? Math.max(0.05, Math.min(1.0, taskCard.modelData.progress / 100.0))
                                : 0.35)
                            height: parent.height
                            radius: 3
                            color: Theme.primary
                        }
                    }

                    StyledRect {
                        visible: taskCard.isExpanded
                        Layout.fillWidth: true
                        implicitHeight: Math.min(220, logLabel.implicitHeight + Tokens.spaceMedium * 2)
                        radius: Tokens.radiusMedium
                        color: Theme.surfaceLowest
                        border.width: 1
                        border.color: Theme.outlineVariant
                        clip: true

                        ScrollView {
                            anchors.fill: parent
                            anchors.margins: Tokens.spaceSmall
                            VeyraText {
                                id: logLabel
                                width: parent.width
                                text: String(taskCard.modelData.logOutput || "")
                                color: Theme.inkMuted
                                font.family: Tokens.fontMono
                                font.pointSize: Tokens.pointLabelSmall
                                wrapMode: Text.WrapAnywhere
                            }
                        }
                    }
                }
            }
        }

        ColumnLayout {
            anchors.centerIn: parent
            spacing: Tokens.spaceMedium
            visible: Store.tasks.length === 0

            VeyraIcon {
                Layout.alignment: Qt.AlignHCenter
                text: "download_done"
                font.pointSize: Tokens.pointIconExtraLarge
                color: Theme.inkMuted
            }
            VeyraText {
                Layout.alignment: Qt.AlignHCenter
                text: root.t("No active or recent tasks", "当前没有正在进行的下载或安装任务")
                color: Theme.inkMuted
                font.pointSize: Tokens.pointBodyLarge
            }
        }
    }
}
