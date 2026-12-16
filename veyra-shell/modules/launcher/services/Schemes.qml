// Modified for Veyra (2026-12-02): Use self-contained BuiltInSchemes + Colours persistence instead of external caelestia CLI.
pragma Singleton

import QtQuick
import Quickshell
import Caelestia.Config
import qs.services
import qs.utils
import qs.modules.launcher

Searcher {
    id: root

    readonly property string currentScheme: `${Colours.scheme} ${Colours.flavour}`
    readonly property string currentVariant: Colours.variant

    function transformSearch(search: string): string {
        return search.slice(`${GlobalConfig.launcher.actionPrefix}scheme `.length);
    }

    function selector(item: var): string {
        return `${item.name} ${item.flavour}`;
    }

    function reload(): void {}

    list: schemes.instances
    useFuzzy: GlobalConfig.launcher.useFuzzy.schemes
    keys: ["name", "flavour"]
    weights: [0.9, 0.1]

    Variants {
        id: schemes

        model: Colours.listBuiltInSchemes(Colours.light ? "light" : "dark")

        Scheme {}
    }

    component Scheme: QtObject {
        required property var modelData
        readonly property string name: modelData.name
        readonly property string flavour: modelData.flavour
        readonly property var colours: modelData.colours

        function onClicked(list: AppList): void {
            list.screenState.launcher = false;
            Colours.applyScheme(name, flavour, modelData.mode || (Colours.light ? "light" : "dark"), Colours.variant, colours);
        }
    }
}
