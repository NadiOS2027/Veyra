// Modified for Veyra (2026-12-02, updated 2026-12-04): Wired WlSessionLock (ext-session-lock-v1) to Veyra IPC lock_session events, automatic fail-closed re-lock on shell restart, and VEYRA_START_LOCKED cold-boot greeter lock; removed unused ScreencopyView preloader.
pragma ComponentBehavior: Bound

import QtQuick
import Quickshell
import Quickshell.Io
import Quickshell.Wayland
import qs.components.misc
import qs.services

Scope {
    id: root

    readonly property bool startLocked: Quickshell.env("VEYRA_START_LOCKED") === "1"
    property alias lock: lock

    Component.onCompleted: {
        if ((startLocked || Hypr.veyraLocked) && !lock.locked)
            lock.locked = true;
    }

    WlSessionLock {
        id: lock

        locked: root.startLocked

        signal unlock

        LockSurface {
            lock: lock
            pam: pam
        }
    }

    Pam {
        id: pam

        lock: lock
    }

    Connections {
        function onIpcConnectedChanged(): void {
            if (Hypr.ipcConnected && Hypr.veyraLocked && !lock.locked)
                lock.locked = true;
        }

        function onVeyraLockRequested(): void {
            lock.locked = true;
        }

        function onVeyraLockedChanged(): void {
            if (Hypr.veyraLocked && !lock.locked)
                lock.locked = true;
        }

        target: Hypr
    }

    Timer {
        id: relockWatchdog

        interval: 500
        repeat: true
        running: Hypr.veyraLocked && !lock.locked
        onTriggered: {
            if (Hypr.veyraLocked && !lock.locked)
                lock.locked = true;
        }
    }

    // qmllint disable unresolved-type
    CustomShortcut {
        // qmllint enable unresolved-type
        name: "lock"
        description: "Lock the current session"
        onPressed: lock.locked = true
    }

    // qmllint disable unresolved-type
    CustomShortcut {
        // qmllint enable unresolved-type
        name: "unlock"
        description: "Unlock the current session"
        onPressed: lock.unlock()
    }

    IpcHandler {
        function lock(): void {
            lock.locked = true;
        }

        function unlock(): void {
            lock.unlock();
        }

        function isLocked(): bool {
            return lock.locked;
        }

        target: "lock"
    }
}
