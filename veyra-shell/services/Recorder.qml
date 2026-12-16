// Modified for Veyra (2026-12-06): Drive screen recording via wf-recorder (+ slurp region & pactl audio monitor) over zwlr-screencopy-unstable-v1.
pragma Singleton

import QtQuick
import Quickshell
import Quickshell.Io
import Caelestia
import Caelestia.I18n
import qs.services
import qs.utils

Singleton {
    id: root

    readonly property bool canPause: false
    readonly property alias running: props.running
    readonly property alias paused: props.paused
    readonly property alias elapsed: props.elapsed
    readonly property bool selecting: recordProc.running && !props.running
    readonly property bool busy: props.running || recordProc.running
    property int refCount: 0
    property string currentFile: ""
    property string lastError: ""
    property bool stopping: false
    property bool currentRegion: false
    property bool currentSound: false

    function start(extraArgs = []): void {
        if (props.running)
            return;
        if (recordProc.running) {
            stop();
            return;
        }

        let wantRegion = "0";
        let wantSound = "0";
        for (let i = 0; i < extraArgs.length; ++i) {
            const arg = String(extraArgs[i]);
            if (arg.indexOf("r") !== -1)
                wantRegion = "1";
            if (arg.indexOf("s") !== -1)
                wantSound = "1";
        }

        lastError = "";
        stopping = false;
        currentFile = "";
        currentRegion = wantRegion === "1";
        currentSound = wantSound === "1";

        if (currentRegion) {
            Toaster.toast(
                Tr.tr("Select recording region"),
                Tr.tr("Drag to select an area, press Esc to cancel"),
                "screenshot_region",
                Toast.Info
            );
        }

        recordProc.exec([
            "sh", "-c",
            'dir="$1"; want_region="$2"; want_sound="$3"; ' +
            'mkdir -p "$dir" || exit 1; ' +
            'command -v wf-recorder >/dev/null 2>&1 || exit 127; ' +
            'out="$dir/recording_$(date +%Y%m%d_%H-%M-%S).mp4"; ' +
            'geo=""; ' +
            'if [ "$want_region" = "1" ]; then ' +
            '  command -v slurp >/dev/null 2>&1 || exit 126; ' +
            '  geo="$(slurp -b 00000066 -c ffffffff -s ffffff22 -w 2 </dev/null)" || exit 2; ' +
            '  [ -n "$geo" ] || exit 2; ' +
            '  pos="${geo%% *}"; sz="${geo#* }"; w="${sz%%x*}"; h="${sz#*x}"; ' +
            '  w=$(( (w / 2) * 2 )); h=$(( (h / 2) * 2 )); ' +
            '  [ "$w" -lt 2 ] && w=2; [ "$h" -lt 2 ] && h=2; ' +
            '  geo="${pos} ${w}x${h}"; ' +
            'fi; ' +
            'set -- --no-dmabuf -c libx264 -p preset=veryfast -x yuv420p -f "$out"; ' +
            'if [ -n "$geo" ]; then set -- "$@" -g "$geo"; fi; ' +
            'if [ "$want_sound" = "1" ]; then ' +
            '  sink=""; ' +
            '  if command -v pactl >/dev/null 2>&1; then ' +
            '    def="$(pactl get-default-sink 2>/dev/null || true)"; ' +
            '    case "$def" in ""|*@*) def="" ;; esac; ' +
            '    if [ -n "$def" ]; then ' +
            '      sink="${def}.monitor"; ' +
            '    else ' +
            '      sink="$(pactl list short sources 2>/dev/null | awk \'$2 ~ /\\.monitor$/ {print $2; exit}\')"; ' +
            '    fi; ' +
            '  fi; ' +
            '  if [ -n "$sink" ]; then set -- "$@" "--audio=$sink"; else set -- "$@" -a; fi; ' +
            'fi; ' +
            'printf "VEYRA_REC_FILE=%s\\nVEYRA_REC_STARTED\\n" "$out"; ' +
            'wpid=""; ' +
            'trap \'[ -n "$wpid" ] && kill -INT "$wpid" 2>/dev/null || true\' INT TERM; ' +
            'wf-recorder "$@" </dev/null & ' +
            'wpid=$!; ' +
            'wait "$wpid"; ' +
            'rc=$?; ' +
            'if [ "$rc" -eq 0 ] && [ ! -s "$out" ]; then ' +
            '  rm -f "$out"; ' +
            '  exit 3; ' +
            'fi; ' +
            'exit "$rc"',
            "_",
            Paths.recsdir,
            wantRegion,
            wantSound
        ]);
    }

    function stop(): void {
        if (!props.running && !recordProc.running)
            return;
        stopping = props.running;
        stopProc.exec(["sh", "-c", "pkill -INT -x wf-recorder 2>/dev/null || true; pkill -TERM -x slurp 2>/dev/null || true"]);
    }

    function togglePause(): void {
        if (!canPause)
            return;
    }

    Component.onCompleted: {
        initDirProc.exec(["mkdir", "-p", Paths.recsdir]);
    }

    PersistentProperties {
        id: props

        property bool running: false
        property bool paused: false
        property real elapsed: 0 // Might get too large for int

        reloadableId: "recorder"
    }

    Process {
        id: initDirProc
    }

    Process {
        id: recordProc

        stdout: SplitParser {
            onRead: data => {
                const line = String(data).trim();
                if (line.startsWith("VEYRA_REC_FILE="))
                    root.currentFile = line.slice("VEYRA_REC_FILE=".length).trim();
                else if (line === "VEYRA_REC_STARTED") {
                    props.running = true;
                    props.paused = false;
                    props.elapsed = 0;
                    const modeDesc = root.currentRegion
                        ? (root.currentSound ? Tr.tr("Recording selected region with audio") : Tr.tr("Recording selected region"))
                        : (root.currentSound ? Tr.tr("Recording fullscreen with audio") : Tr.tr("Recording fullscreen"));
                    Toaster.toast(
                        Tr.tr("Recording started"),
                        modeDesc,
                        "screen_record",
                        Toast.Info
                    );
                }
            }
        }

        stderr: SplitParser {
            onRead: data => {
                const line = String(data).trim();
                if (line.length > 0)
                    root.lastError = line;
            }
        }

        onExited: code => {
            const wasStopping = root.stopping;
            const savedPath = root.currentFile;
            props.running = false;
            props.paused = false;
            root.stopping = false;

            if (code === 2) {
                // Region selection cancelled by user
            } else if (code === 3) {
                Toaster.toast(
                    Tr.tr("Screen recording failed"),
                    root.lastError || Tr.tr("No video frames were captured"),
                    "videocam_off",
                    Toast.Error
                );
            } else if (wasStopping || code === 0) {
                const slash = savedPath.lastIndexOf("/");
                const base = slash >= 0 ? savedPath.slice(slash + 1) : savedPath;
                Toaster.toast(
                    Tr.tr("Recording saved"),
                    base || Paths.recsdir,
                    "screen_record",
                    Toast.Info
                );
            } else if (code === 127) {
                Toaster.toast(
                    Tr.tr("Screen recording unavailable"),
                    Tr.tr("wf-recorder is not installed"),
                    "videocam_off",
                    Toast.Warning
                );
            } else if (code === 126) {
                Toaster.toast(
                    Tr.tr("Screen recording unavailable"),
                    Tr.tr("slurp is not installed"),
                    "videocam_off",
                    Toast.Warning
                );
            } else {
                Toaster.toast(
                    Tr.tr("Screen recording failed"),
                    root.lastError || Tr.tr("Recorder exited with code %1").arg(code),
                    "videocam_off",
                    Toast.Error
                );
            }
        }
    }

    Process {
        id: stopProc

        onExited: checkProc.running = true
    }

    Process {
        id: checkProc

        running: true
        command: ["pidof", "wf-recorder"]
        onExited: code => {
            const running = code === 0;
            if (!recordProc.running && !stopProc.running && running !== props.running) {
                props.running = running;
                props.paused = false;
                if (!running)
                    props.elapsed = 0;
            }
        }
    }

    // Only poll while something is showing the state, i.e. the utilities drawer is open
    Timer {
        interval: 1000
        running: root.refCount > 0
        repeat: true
        triggeredOnStart: true

        onTriggered: checkProc.running = true
    }

    Connections {
        function onSecondsChanged(): void {
            props.elapsed++;
        }

        enabled: props.running && !props.paused
        target: Time
    }
}
