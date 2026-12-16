.pragma library

// Self-contained Material 3 dark & light colour schemes for Veyra Shell (replaces external `caelestia scheme` CLI).
// Colours are 6-digit hex strings without leading '#' to match `Colours.load()` and `SchemeItem.qml`.

var SCHEMES = [
    {
        name: "veyra",
        flavour: "default",
        mode: "dark",
        colours: {
            primary_paletteKeyColor: "a8627b",
            secondary_paletteKeyColor: "8e6f78",
            tertiary_paletteKeyColor: "986e4c",
            neutral_paletteKeyColor: "807477",
            neutral_variant_paletteKeyColor: "837377",
            background: "191114",
            onBackground: "efdfe2",
            surface: "191114",
            surfaceDim: "191114",
            surfaceBright: "403739",
            surfaceContainerLowest: "130c0e",
            surfaceContainerLow: "22191c",
            surfaceContainer: "261d20",
            surfaceContainerHigh: "31282a",
            surfaceContainerHighest: "3c3235",
            onSurface: "efdfe2",
            surfaceVariant: "514347",
            onSurfaceVariant: "d5c2c6",
            inverseSurface: "efdfe2",
            inverseOnSurface: "372e30",
            outline: "9e8c91",
            outlineVariant: "514347",
            shadow: "000000",
            scrim: "000000",
            surfaceTint: "ffb0ca",
            primary: "ffb0ca",
            onPrimary: "541d34",
            primaryContainer: "6f334a",
            onPrimaryContainer: "ffd9e3",
            inversePrimary: "8b4a62",
            secondary: "e2bdc7",
            onSecondary: "422932",
            secondaryContainer: "5a3f48",
            onSecondaryContainer: "ffd9e3",
            tertiary: "f0bc95",
            onTertiary: "48290c",
            tertiaryContainer: "b58763",
            onTertiaryContainer: "000000",
            error: "ffb4ab",
            onError: "690005",
            errorContainer: "93000a",
            onErrorContainer: "ffdad6",
            success: "b5ccba",
            onSuccess: "213528",
            successContainer: "374b3e",
            onSuccessContainer: "d1e9d6",
            primaryFixed: "ffd9e3",
            primaryFixedDim: "ffb0ca",
            onPrimaryFixed: "39071f",
            onPrimaryFixedVariant: "6f334a",
            secondaryFixed: "ffd9e3",
            secondaryFixedDim: "e2bdc7",
            onSecondaryFixed: "2b151d",
            onSecondaryFixedVariant: "5a3f48",
            tertiaryFixed: "ffdcc3",
            tertiaryFixedDim: "f0bc95",
            onTertiaryFixed: "2f1500",
            onTertiaryFixedVariant: "623f21",
            term0: "353434",
            term1: "ff4c8a",
            term2: "ffbbb7",
            term3: "ffdedf",
            term4: "b3a2d5",
            term5: "e98fb0",
            term6: "ffba93",
            term7: "eed1d2",
            term8: "b39e9e",
            term9: "ff80a3",
            term10: "ffd3d0",
            term11: "fff1f0",
            term12: "dcbc93",
            term13: "f9a8c2",
            term14: "ffd1c0",
            term15: "ffffff"
        }
    },
    {
        name: "veyra",
        flavour: "default",
        mode: "light",
        colours: {
            primary_paletteKeyColor: "4d7c9e",
            secondary_paletteKeyColor: "687988",
            tertiary_paletteKeyColor: "71749f",
            neutral_paletteKeyColor: "75777b",
            neutral_variant_paletteKeyColor: "71787f",
            background: "f8f9fd",
            onBackground: "2d3339",
            surface: "f8f9fd",
            surfaceDim: "d4dbe2",
            surfaceBright: "f8f9fd",
            surfaceContainerLowest: "ffffff",
            surfaceContainerLow: "f1f4f9",
            surfaceContainer: "eaeef4",
            surfaceContainerHigh: "e4e9ef",
            surfaceContainerHighest: "dde3eb",
            onSurface: "2d3339",
            surfaceVariant: "dde3eb",
            onSurfaceVariant: "596066",
            inverseSurface: "0b0f11",
            inverseOnSurface: "9b9da1",
            outline: "757b82",
            outlineVariant: "acb3ba",
            shadow: "000000",
            scrim: "000000",
            surfaceTint: "346484",
            primary: "346484",
            onPrimary: "f5f9ff",
            primaryContainer: "a8d7fd",
            onPrimaryContainer: "164c6b",
            inversePrimary: "a8d7fd",
            secondary: "50616f",
            onSecondary: "f5f9ff",
            secondaryContainer: "d3e5f5",
            onSecondaryContainer: "435461",
            tertiary: "595c85",
            onTertiary: "fbf8ff",
            tertiaryContainer: "cccefe",
            onTertiaryContainer: "41446c",
            error: "a83836",
            onError: "fff7f6",
            errorContainer: "fa746f",
            onErrorContainer: "6e0a12",
            success: "4f6354",
            onSuccess: "ffffff",
            successContainer: "d1e8d5",
            onSuccessContainer: "0c1f13",
            primaryFixed: "a8d7fd",
            primaryFixedDim: "9bc9ee",
            onPrimaryFixed: "003854",
            onPrimaryFixedVariant: "235575",
            secondaryFixed: "d3e5f5",
            secondaryFixedDim: "c5d7e7",
            onSecondaryFixed: "31414e",
            onSecondaryFixedVariant: "4d5d6b",
            tertiaryFixed: "cccefe",
            tertiaryFixedDim: "bec0ef",
            onTertiaryFixed: "2d3157",
            onTertiaryFixedVariant: "4a4d76",
            term0: "9a9b9b",
            term1: "005bcc",
            term2: "008ca8",
            term3: "7e61b0",
            term4: "009993",
            term5: "0069ca",
            term6: "3688b0",
            term7: "202225",
            term8: "0f0f0f",
            term9: "0071fa",
            term10: "00afd1",
            term11: "9a7cce",
            term12: "3fbdb6",
            term13: "2c83ed",
            term14: "5ca9d2",
            term15: "27282c"
        }
    },
    {
        name: "catppuccin",
        flavour: "mocha",
        mode: "dark",
        colours: {
            primary_paletteKeyColor: "7171ac",
            secondary_paletteKeyColor: "76758e",
            tertiary_paletteKeyColor: "9e648e",
            neutral_paletteKeyColor: "78767b",
            neutral_variant_paletteKeyColor: "777680",
            background: "131317",
            onBackground: "e5e1e7",
            surface: "131317",
            surfaceDim: "131317",
            surfaceBright: "39393d",
            surfaceContainerLowest: "0e0e12",
            surfaceContainerLow: "1c1b1f",
            surfaceContainer: "201f23",
            surfaceContainerHigh: "2a292e",
            surfaceContainerHighest: "353438",
            onSurface: "e5e1e7",
            surfaceVariant: "47464f",
            onSurfaceVariant: "c8c5d1",
            inverseSurface: "e5e1e7",
            inverseOnSurface: "313034",
            outline: "918f9a",
            outlineVariant: "47464f",
            shadow: "000000",
            scrim: "000000",
            surfaceTint: "c2c1ff",
            primary: "c2c1ff",
            onPrimary: "2a2a60",
            primaryContainer: "7171ac",
            onPrimaryContainer: "ffffff",
            inversePrimary: "595992",
            secondary: "c6c4e0",
            onSecondary: "2e2e44",
            secondaryContainer: "45455c",
            onSecondaryContainer: "b4b2ce",
            tertiary: "f5b2e0",
            onTertiary: "4e1e44",
            tertiaryContainer: "bb7da9",
            onTertiaryContainer: "000000",
            error: "ffb4ab",
            onError: "690005",
            errorContainer: "93000a",
            onErrorContainer: "ffdad6",
            success: "a6e3a1",
            onSuccess: "1c351a",
            successContainer: "324d2f",
            onSuccessContainer: "c2f8bc",
            primaryFixed: "e2dfff",
            primaryFixedDim: "c2c1ff",
            onPrimaryFixed: "15144a",
            onPrimaryFixedVariant: "414178",
            secondaryFixed: "e2e0fc",
            secondaryFixedDim: "c6c4e0",
            onSecondaryFixed: "191a2e",
            onSecondaryFixedVariant: "45455c",
            tertiaryFixed: "ffd8f0",
            tertiaryFixedDim: "f5b2e0",
            onTertiaryFixed: "35092d",
            onTertiaryFixedVariant: "68355c",
            term0: "45475a",
            term1: "f38ba8",
            term2: "a6e3a1",
            term3: "f9e2af",
            term4: "89b4fa",
            term5: "f5c2e7",
            term6: "94e2d5",
            term7: "bac2de",
            term8: "585b70",
            term9: "f38ba8",
            term10: "a6e3a1",
            term11: "f9e2af",
            term12: "89b4fa",
            term13: "f5c2e7",
            term14: "94e2d5",
            term15: "a6adc8"
        }
    },
    {
        name: "catppuccin",
        flavour: "latte",
        mode: "light",
        colours: {
            primary_paletteKeyColor: "475cd9",
            secondary_paletteKeyColor: "5e6282",
            tertiary_paletteKeyColor: "8c4b85",
            neutral_paletteKeyColor: "72747d",
            neutral_variant_paletteKeyColor: "717280",
            background: "eff1f5",
            onBackground: "4c4f69",
            surface: "eff1f5",
            surfaceDim: "dce0e8",
            surfaceBright: "eff1f5",
            surfaceContainerLowest: "ffffff",
            surfaceContainerLow: "e6e9ef",
            surfaceContainer: "dce0e8",
            surfaceContainerHigh: "ccd0da",
            surfaceContainerHighest: "bcc0cc",
            onSurface: "4c4f69",
            surfaceVariant: "ccd0da",
            onSurfaceVariant: "5c5f77",
            inverseSurface: "2c2f42",
            inverseOnSurface: "eff1f5",
            outline: "7c7f93",
            outlineVariant: "acb0be",
            shadow: "000000",
            scrim: "000000",
            surfaceTint: "1e66f5",
            primary: "1e66f5",
            onPrimary: "ffffff",
            primaryContainer: "dce6ff",
            onPrimaryContainer: "0a2f82",
            inversePrimary: "aec6ff",
            secondary: "575d7b",
            onSecondary: "ffffff",
            secondaryContainer: "dce0f7",
            onSecondaryContainer: "2c3148",
            tertiary: "8839ef",
            onTertiary: "ffffff",
            tertiaryContainer: "eedcff",
            onTertiaryContainer: "3a0d6e",
            error: "d20f39",
            onError: "ffffff",
            errorContainer: "ffdadb",
            onErrorContainer: "6e0019",
            success: "40a02b",
            onSuccess: "ffffff",
            successContainer: "d4f5cb",
            onSuccessContainer: "14410b",
            primaryFixed: "dce6ff",
            primaryFixedDim: "aec6ff",
            onPrimaryFixed: "052263",
            onPrimaryFixedVariant: "1849ad",
            secondaryFixed: "dce0f7",
            secondaryFixedDim: "c0c4dc",
            onSecondaryFixed: "21253a",
            onSecondaryFixedVariant: "444963",
            tertiaryFixed: "eedcff",
            tertiaryFixedDim: "d8b5ff",
            onTertiaryFixed: "2a0655",
            onTertiaryFixedVariant: "6426ad",
            term0: "5c5f77",
            term1: "d20f39",
            term2: "40a02b",
            term3: "df8e1d",
            term4: "1e66f5",
            term5: "ea76cb",
            term6: "179299",
            term7: "acb0be",
            term8: "6c6f85",
            term9: "d20f39",
            term10: "40a02b",
            term11: "df8e1d",
            term12: "1e66f5",
            term13: "ea76cb",
            term14: "179299",
            term15: "bcc0cc"
        }
    },
    {
        name: "nord",
        flavour: "default",
        mode: "dark",
        colours: {
            primary_paletteKeyColor: "5e81ac",
            secondary_paletteKeyColor: "647c93",
            tertiary_paletteKeyColor: "7c6d8e",
            neutral_paletteKeyColor: "4c566a",
            neutral_variant_paletteKeyColor: "525d70",
            background: "2e3440",
            onBackground: "eceff4",
            surface: "2e3440",
            surfaceDim: "242933",
            surfaceBright: "434c5e",
            surfaceContainerLowest: "232831",
            surfaceContainerLow: "2e3440",
            surfaceContainer: "3b4252",
            surfaceContainerHigh: "434c5e",
            surfaceContainerHighest: "4c566a",
            onSurface: "eceff4",
            surfaceVariant: "434c5e",
            onSurfaceVariant: "d8dee9",
            inverseSurface: "eceff4",
            inverseOnSurface: "2e3440",
            outline: "818ba0",
            outlineVariant: "4c566a",
            shadow: "000000",
            scrim: "000000",
            surfaceTint: "88c0d0",
            primary: "88c0d0",
            onPrimary: "1a343d",
            primaryContainer: "44697a",
            onPrimaryContainer: "d4f0f8",
            inversePrimary: "3e6d7d",
            secondary: "81a1c1",
            onSecondary: "1b2b3d",
            secondaryContainer: "3d5268",
            onSecondaryContainer: "d8e6f5",
            tertiary: "b48ead",
            onTertiary: "381e34",
            tertiaryContainer: "694c64",
            onTertiaryContainer: "f5def0",
            error: "bf616a",
            onError: "3d1015",
            errorContainer: "753037",
            onErrorContainer: "ffd9dc",
            success: "a3be8c",
            onSuccess: "223318",
            successContainer: "3e5232",
            onSuccessContainer: "dff2d0",
            primaryFixed: "d4f0f8",
            primaryFixedDim: "88c0d0",
            onPrimaryFixed: "10262e",
            onPrimaryFixedVariant: "315663",
            secondaryFixed: "d8e6f5",
            secondaryFixedDim: "81a1c1",
            onSecondaryFixed: "132131",
            onSecondaryFixedVariant: "364a60",
            tertiaryFixed: "f5def0",
            tertiaryFixedDim: "b48ead",
            onTertiaryFixed: "281224",
            onTertiaryFixedVariant: "5b3e56",
            term0: "3b4252",
            term1: "bf616a",
            term2: "a3be8c",
            term3: "ebcb8b",
            term4: "81a1c1",
            term5: "b48ead",
            term6: "88c0d0",
            term7: "e5e9f0",
            term8: "4c566a",
            term9: "bf616a",
            term10: "a3be8c",
            term11: "ebcb8b",
            term12: "81a1c1",
            term13: "b48ead",
            term14: "8fbcbb",
            term15: "eceff4"
        }
    },
    {
        name: "tokyonight",
        flavour: "default",
        mode: "dark",
        colours: {
            primary_paletteKeyColor: "5a7bd8",
            secondary_paletteKeyColor: "6973a1",
            tertiary_paletteKeyColor: "9270c4",
            neutral_paletteKeyColor: "565f89",
            neutral_variant_paletteKeyColor: "5a6285",
            background: "1a1b26",
            onBackground: "c0caf5",
            surface: "1a1b26",
            surfaceDim: "16161e",
            surfaceBright: "2f334d",
            surfaceContainerLowest: "13141c",
            surfaceContainerLow: "1a1b26",
            surfaceContainer: "24283b",
            surfaceContainerHigh: "292e42",
            surfaceContainerHighest: "343b58",
            onSurface: "c0caf5",
            surfaceVariant: "2f3549",
            onSurfaceVariant: "a9b1d6",
            inverseSurface: "c0caf5",
            inverseOnSurface: "1a1b26",
            outline: "737aa2",
            outlineVariant: "414868",
            shadow: "000000",
            scrim: "000000",
            surfaceTint: "7aa2f7",
            primary: "7aa2f7",
            onPrimary: "14234a",
            primaryContainer: "364a82",
            onPrimaryContainer: "dbe6ff",
            inversePrimary: "3d59a1",
            secondary: "7dcfff",
            onSecondary: "0d3145",
            secondaryContainer: "27506b",
            onSecondaryContainer: "d4f0ff",
            tertiary: "bb9af7",
            onTertiary: "2d1a52",
            tertiaryContainer: "533c82",
            onTertiaryContainer: "ebdfff",
            error: "f7768e",
            onError: "470c1a",
            errorContainer: "7a2538",
            onErrorContainer: "ffd9e0",
            success: "9ece6a",
            onSuccess: "21360c",
            successContainer: "3a541d",
            onSuccessContainer: "dff5c2",
            primaryFixed: "dbe6ff",
            primaryFixedDim: "7aa2f7",
            onPrimaryFixed: "0c1836",
            onPrimaryFixedVariant: "2b3f73",
            secondaryFixed: "d4f0ff",
            secondaryFixedDim: "7dcfff",
            onSecondaryFixed: "082433",
            onSecondaryFixedVariant: "1f445c",
            tertiaryFixed: "ebdfff",
            tertiaryFixedDim: "bb9af7",
            onTertiaryFixed: "21113d",
            onTertiaryFixedVariant: "473270",
            term0: "15161e",
            term1: "f7768e",
            term2: "9ece6a",
            term3: "e0af68",
            term4: "7aa2f7",
            term5: "bb9af7",
            term6: "7dcfff",
            term7: "a9b1d6",
            term8: "414868",
            term9: "f7768e",
            term10: "9ece6a",
            term11: "e0af68",
            term12: "7aa2f7",
            term13: "bb9af7",
            term14: "7dcfff",
            term15: "c0caf5"
        }
    },
    {
        name: "gruvbox",
        flavour: "default",
        mode: "dark",
        colours: {
            primary_paletteKeyColor: "b88a32",
            secondary_paletteKeyColor: "927b56",
            tertiary_paletteKeyColor: "7f8b52",
            neutral_paletteKeyColor: "7c6f64",
            neutral_variant_paletteKeyColor: "7c6f64",
            background: "282828",
            onBackground: "ebdbb2",
            surface: "282828",
            surfaceDim: "1d2021",
            surfaceBright: "3c3836",
            surfaceContainerLowest: "1d2021",
            surfaceContainerLow: "282828",
            surfaceContainer: "32302f",
            surfaceContainerHigh: "3c3836",
            surfaceContainerHighest: "504945",
            onSurface: "ebdbb2",
            surfaceVariant: "3c3836",
            onSurfaceVariant: "d5c4a1",
            inverseSurface: "ebdbb2",
            inverseOnSurface: "282828",
            outline: "928374",
            outlineVariant: "504945",
            shadow: "000000",
            scrim: "000000",
            surfaceTint: "fabd2f",
            primary: "fabd2f",
            onPrimary: "382700",
            primaryContainer: "6e500a",
            onPrimaryContainer: "ffebb8",
            inversePrimary: "997009",
            secondary: "fe8019",
            onSecondary: "3d1a00",
            secondaryContainer: "753a08",
            onSecondaryContainer: "ffe0c7",
            tertiary: "b8bb26",
            onTertiary: "2c2e04",
            tertiaryContainer: "535710",
            onTertiaryContainer: "eef0a8",
            error: "fb4934",
            onError: "470804",
            errorContainer: "7d1a10",
            onErrorContainer: "ffd6d1",
            success: "8ec07c",
            onSuccess: "1c3315",
            successContainer: "36522d",
            onSuccessContainer: "d4f0c9",
            primaryFixed: "ffebb8",
            primaryFixedDim: "fabd2f",
            onPrimaryFixed: "261a00",
            onPrimaryFixedVariant: "594006",
            secondaryFixed: "ffe0c7",
            secondaryFixedDim: "fe8019",
            onSecondaryFixed: "2b1200",
            onSecondaryFixedVariant: "612f06",
            tertiaryFixed: "eef0a8",
            tertiaryFixedDim: "b8bb26",
            onTertiaryFixed: "1f2102",
            onTertiaryFixedVariant: "44470c",
            term0: "282828",
            term1: "cc241d",
            term2: "98971a",
            term3: "d79921",
            term4: "458588",
            term5: "b16286",
            term6: "689d6a",
            term7: "a89984",
            term8: "928374",
            term9: "fb4934",
            term10: "b8bb26",
            term11: "fabd2f",
            term12: "83a598",
            term13: "d3869b",
            term14: "8ec07c",
            term15: "ebdbb2"
        }
    },
    {
        name: "gruvbox",
        flavour: "default",
        mode: "light",
        colours: {
            primary_paletteKeyColor: "b57614",
            secondary_paletteKeyColor: "af3a03",
            tertiary_paletteKeyColor: "79740e",
            neutral_paletteKeyColor: "7c6f64",
            neutral_variant_paletteKeyColor: "7c6f64",
            background: "fbf1c7",
            onBackground: "3c3836",
            surface: "fbf1c7",
            surfaceDim: "ebdbb2",
            surfaceBright: "fbf1c7",
            surfaceContainerLowest: "ffffff",
            surfaceContainerLow: "f2e5bc",
            surfaceContainer: "ebdbb2",
            surfaceContainerHigh: "e2d0a2",
            surfaceContainerHighest: "d5c4a1",
            onSurface: "3c3836",
            surfaceVariant: "ebdbb2",
            onSurfaceVariant: "504945",
            inverseSurface: "3c3836",
            inverseOnSurface: "fbf1c7",
            outline: "7c6f64",
            outlineVariant: "bdae93",
            shadow: "000000",
            scrim: "000000",
            surfaceTint: "b57614",
            primary: "b57614",
            onPrimary: "ffffff",
            primaryContainer: "f5dfa8",
            onPrimaryContainer: "422902",
            inversePrimary: "fabd2f",
            secondary: "af3a03",
            onSecondary: "ffffff",
            secondaryContainer: "f7ccb8",
            onSecondaryContainer: "471400",
            tertiary: "79740e",
            onTertiary: "ffffff",
            tertiaryContainer: "e7e5a8",
            onTertiaryContainer: "2b2902",
            error: "9d0006",
            onError: "ffffff",
            errorContainer: "ffd6d1",
            onErrorContainer: "4a0002",
            success: "427b58",
            onSuccess: "ffffff",
            successContainer: "cce8d6",
            onSuccessContainer: "0e2e1b",
            primaryFixed: "f5dfa8",
            primaryFixedDim: "e2bf73",
            onPrimaryFixed: "301d01",
            onPrimaryFixedVariant: "70490a",
            secondaryFixed: "f7ccb8",
            secondaryFixedDim: "e3a688",
            onSecondaryFixed: "360f00",
            onSecondaryFixedVariant: "7d2902",
            tertiaryFixed: "e7e5a8",
            tertiaryFixedDim: "cccc7a",
            onTertiaryFixed: "1e1c01",
            onTertiaryFixedVariant: "545008",
            term0: "fbf1c7",
            term1: "cc241d",
            term2: "98971a",
            term3: "d79921",
            term4: "458588",
            term5: "b16286",
            term6: "689d6a",
            term7: "7c6f64",
            term8: "928374",
            term9: "9d0006",
            term10: "79740e",
            term11: "b57614",
            term12: "076678",
            term13: "8f3f71",
            term14: "427b58",
            term15: "3c3836"
        }
    },
    {
        name: "rosepine",
        flavour: "default",
        mode: "dark",
        colours: {
            primary_paletteKeyColor: "c4a7e7",
            secondary_paletteKeyColor: "ebbcba",
            tertiary_paletteKeyColor: "9ccfd8",
            neutral_paletteKeyColor: "6e6a86",
            neutral_variant_paletteKeyColor: "6e6a86",
            background: "191724",
            onBackground: "e0def4",
            surface: "191724",
            surfaceDim: "14121d",
            surfaceBright: "2a273f",
            surfaceContainerLowest: "110f1a",
            surfaceContainerLow: "191724",
            surfaceContainer: "1f1d2e",
            surfaceContainerHigh: "26233a",
            surfaceContainerHighest: "312d49",
            onSurface: "e0def4",
            surfaceVariant: "26233a",
            onSurfaceVariant: "908caa",
            inverseSurface: "e0def4",
            inverseOnSurface: "191724",
            outline: "6e6a86",
            outlineVariant: "403d52",
            shadow: "000000",
            scrim: "000000",
            surfaceTint: "c4a7e7",
            primary: "c4a7e7",
            onPrimary: "2d1e42",
            primaryContainer: "52406e",
            onPrimaryContainer: "eedfff",
            inversePrimary: "7b5ea6",
            secondary: "ebbcba",
            onSecondary: "402423",
            secondaryContainer: "694442",
            onSecondaryContainer: "ffdad8",
            tertiary: "9ccfd8",
            onTertiary: "153338",
            tertiaryContainer: "2f5861",
            onTertiaryContainer: "d4f3f8",
            error: "eb6f92",
            onError: "421121",
            errorContainer: "6e243a",
            onErrorContainer: "ffd9e2",
            success: "31748f",
            onSuccess: "ffffff",
            successContainer: "234e61",
            onSuccessContainer: "ccebf7",
            primaryFixed: "eedfff",
            primaryFixedDim: "c4a7e7",
            onPrimaryFixed: "211433",
            onPrimaryFixedVariant: "463661",
            secondaryFixed: "ffdad8",
            secondaryFixedDim: "ebbcba",
            onSecondaryFixed: "301918",
            onSecondaryFixedVariant: "593937",
            tertiaryFixed: "d4f3f8",
            tertiaryFixedDim: "9ccfd8",
            onTertiaryFixed: "0d2429",
            onTertiaryFixedVariant: "264952",
            term0: "26233a",
            term1: "eb6f92",
            term2: "31748f",
            term3: "f6c177",
            term4: "9ccfd8",
            term5: "c4a7e7",
            term6: "ebbcba",
            term7: "e0def4",
            term8: "6e6a86",
            term9: "eb6f92",
            term10: "31748f",
            term11: "f6c177",
            term12: "9ccfd8",
            term13: "c4a7e7",
            term14: "ebbcba",
            term15: "e0def4"
        }
    },
    {
        name: "rosepine",
        flavour: "default",
        mode: "light",
        colours: {
            primary_paletteKeyColor: "907aa9",
            secondary_paletteKeyColor: "d7827e",
            tertiary_paletteKeyColor: "56949f",
            neutral_paletteKeyColor: "797593",
            neutral_variant_paletteKeyColor: "797593",
            background: "faf4ed",
            onBackground: "575279",
            surface: "faf4ed",
            surfaceDim: "f2e9e1",
            surfaceBright: "faf4ed",
            surfaceContainerLowest: "ffffff",
            surfaceContainerLow: "f2e9e1",
            surfaceContainer: "ebe2d9",
            surfaceContainerHigh: "e3d9cf",
            surfaceContainerHighest: "dad0c5",
            onSurface: "575279",
            surfaceVariant: "f2e9e1",
            onSurfaceVariant: "797593",
            inverseSurface: "575279",
            inverseOnSurface: "faf4ed",
            outline: "9893a5",
            outlineVariant: "dfdad9",
            shadow: "000000",
            scrim: "000000",
            surfaceTint: "907aa9",
            primary: "907aa9",
            onPrimary: "ffffff",
            primaryContainer: "ebdff7",
            onPrimaryContainer: "3a294d",
            inversePrimary: "c4a7e7",
            secondary: "d7827e",
            onSecondary: "ffffff",
            secondaryContainer: "fae0de",
            onSecondaryContainer: "522220",
            tertiary: "56949f",
            onTertiary: "ffffff",
            tertiaryContainer: "d4edf2",
            onTertiaryContainer: "183d44",
            error: "b4637a",
            onError: "ffffff",
            errorContainer: "fae0e7",
            onErrorContainer: "4f1727",
            success: "286983",
            onSuccess: "ffffff",
            successContainer: "d1e9f2",
            onSuccessContainer: "0c2c38",
            primaryFixed: "ebdff7",
            primaryFixedDim: "cfbce6",
            onPrimaryFixed: "2c1d3d",
            onPrimaryFixedVariant: "644f7d",
            secondaryFixed: "fae0de",
            secondaryFixedDim: "e8c1be",
            onSecondaryFixed: "401715",
            onSecondaryFixedVariant: "8a4946",
            tertiaryFixed: "d4edf2",
            tertiaryFixedDim: "a9d2da",
            onTertiaryFixed: "102c32",
            onTertiaryFixedVariant: "376770",
            term0: "f2e9e1",
            term1: "b4637a",
            term2: "286983",
            term3: "ea9d34",
            term4: "56949f",
            term5: "907aa9",
            term6: "d7827e",
            term7: "575279",
            term8: "9893a5",
            term9: "b4637a",
            term10: "286983",
            term11: "ea9d34",
            term12: "56949f",
            term13: "907aa9",
            term14: "d7827e",
            term15: "575279"
        }
    }
];

function listSchemes(mode) {
    var target = mode === "light" ? "light" : "dark";
    var out = [];
    for (var i = 0; i < SCHEMES.length; ++i) {
        if (SCHEMES[i].mode === target)
            out.push(SCHEMES[i]);
    }
    if (out.length === 0)
        out.push(SCHEMES[0]);
    return out;
}

function findScheme(name, flavour, mode) {
    var target = mode === "light" ? "light" : "dark";
    var i;
    for (i = 0; i < SCHEMES.length; ++i) {
        if (SCHEMES[i].name === name && SCHEMES[i].flavour === flavour && SCHEMES[i].mode === target)
            return SCHEMES[i];
    }
    for (i = 0; i < SCHEMES.length; ++i) {
        if (SCHEMES[i].name === name && SCHEMES[i].mode === target)
            return SCHEMES[i];
    }
    for (i = 0; i < SCHEMES.length; ++i) {
        if (SCHEMES[i].name === "veyra" && SCHEMES[i].mode === target)
            return SCHEMES[i];
    }
    return SCHEMES[0];
}

function _clamp01(v) {
    return Math.max(0, Math.min(1, v));
}

function _hexToRgb(hex) {
    var clean = String(hex || "").replace(/^#/, "");
    if (clean.length === 8)
        clean = clean.slice(2);
    if (clean.length !== 6 || !/^[0-9a-fA-F]{6}$/.test(clean))
        return { r: 244, g: 143, b: 177 };
    var num = parseInt(clean, 16);
    return {
        r: (num >> 16) & 255,
        g: (num >> 8) & 255,
        b: num & 255
    };
}

function _rgbToHsl(r, g, b) {
    var rn = r / 255;
    var gn = g / 255;
    var bn = b / 255;
    var max = Math.max(rn, gn, bn);
    var min = Math.min(rn, gn, bn);
    var h = 0;
    var s = 0;
    var l = (max + min) / 2;

    if (max !== min) {
        var d = max - min;
        s = l > 0.5 ? d / (2 - max - min) : d / (max + min);
        if (max === rn)
            h = (gn - bn) / d + (gn < bn ? 6 : 0);
        else if (max === gn)
            h = (bn - rn) / d + 2;
        else
            h = (rn - gn) / d + 4;
        h *= 60;
    }
    return { h: h, s: s, l: l };
}

function _hslToHex(h, s, lPercent) {
    var hue = ((h % 360) + 360) % 360;
    var sat = _clamp01(s);
    var light = _clamp01(lPercent / 100);
    var c = (1 - Math.abs(2 * light - 1)) * sat;
    var x = c * (1 - Math.abs(((hue / 60) % 2) - 1));
    var m = light - c / 2;
    var r1 = 0, g1 = 0, b1 = 0;

    if (hue < 60) { r1 = c; g1 = x; }
    else if (hue < 120) { r1 = x; g1 = c; }
    else if (hue < 180) { g1 = c; b1 = x; }
    else if (hue < 240) { g1 = x; b1 = c; }
    else if (hue < 300) { r1 = x; b1 = c; }
    else { r1 = c; b1 = x; }

    var toHex = function(v) {
        var byteVal = Math.max(0, Math.min(255, Math.round((v + m) * 255)));
        var hStr = byteVal.toString(16);
        return hStr.length === 1 ? "0" + hStr : hStr;
    };
    return toHex(r1) + toHex(g1) + toHex(b1);
}

// Generate a complete Material 3 + ANSI terminal palette from a wallpaper seed color (Monet style).
function generateMonetScheme(seedHex, mode, variant) {
    var targetMode = mode === "light" ? "light" : "dark";
    var v = String(variant || "tonalspot").toLowerCase();
    var rgb = _hexToRgb(seedHex);
    var hsl = _rgbToHsl(rgb.r, rgb.g, rgb.b);

    // If wallpaper is near-achromatic, fall back to cool slate-lavender hue unless monochrome
    var baseHue = hsl.s < 0.06 && v !== "monochrome" ? 215 : hsl.h;
    var baseSat = hsl.s < 0.06 ? 0.28 : hsl.s;

    var pHue = baseHue;
    var sHue = (baseHue + 16) % 360;
    var tHue = (baseHue + 60) % 360;
    var nHue = baseHue;
    var nvHue = (baseHue + 6) % 360;

    var pSat = Math.max(0.42, Math.min(0.86, baseSat));
    var sSat = Math.max(0.18, Math.min(0.45, baseSat * 0.48));
    var tSat = Math.max(0.28, Math.min(0.62, baseSat * 0.65));
    var nSat = 0.07;
    var nvSat = 0.11;

    if (v === "vibrant") {
        sHue = (baseHue + 18) % 360;
        tHue = (baseHue + 34) % 360;
        pSat = Math.max(0.72, Math.min(0.95, baseSat * 1.25));
        sSat = 0.36;
        tSat = 0.56;
        nSat = 0.09;
        nvSat = 0.14;
    } else if (v === "expressive") {
        pHue = (baseHue + 120) % 360;
        sHue = (baseHue + 60) % 360;
        tHue = (baseHue + 200) % 360;
        pSat = Math.max(0.58, Math.min(0.90, baseSat));
        sSat = 0.34;
        tSat = 0.52;
        nSat = 0.10;
        nvSat = 0.15;
    } else if (v === "neutral") {
        pSat = 0.18;
        sSat = 0.10;
        tSat = 0.14;
        nSat = 0.03;
        nvSat = 0.05;
    } else if (v === "monochrome") {
        pSat = 0.0;
        sSat = 0.0;
        tSat = 0.0;
        nSat = 0.0;
        nvSat = 0.0;
    } else if (v === "fidelity" || v === "content") {
        sHue = baseHue;
        tHue = (baseHue + 35) % 360;
        pSat = Math.max(0.32, baseSat);
        sSat = Math.max(0.18, baseSat * 0.52);
        tSat = Math.max(0.24, baseSat * 0.72);
        nSat = 0.08;
        nvSat = 0.12;
    } else if (v === "fruitsalad") {
        pHue = (baseHue + 310) % 360;
        sHue = (baseHue + 340) % 360;
        tHue = baseHue;
        pSat = 0.65;
        sSat = 0.40;
        tSat = 0.55;
    } else if (v === "rainbow") {
        sHue = (baseHue + 45) % 360;
        tHue = (baseHue + 140) % 360;
        pSat = 0.70;
        sSat = 0.38;
        tSat = 0.58;
        nSat = 0.03;
        nvSat = 0.04;
    }

    var isDark = targetMode === "dark";
    var colours = isDark ? {
        primary_paletteKeyColor: _hslToHex(pHue, pSat, 50),
        secondary_paletteKeyColor: _hslToHex(sHue, sSat, 50),
        tertiary_paletteKeyColor: _hslToHex(tHue, tSat, 50),
        neutral_paletteKeyColor: _hslToHex(nHue, nSat, 50),
        neutral_variant_paletteKeyColor: _hslToHex(nvHue, nvSat, 50),
        background: _hslToHex(nHue, nSat, 7),
        onBackground: _hslToHex(nHue, nSat, 90),
        surface: _hslToHex(nHue, nSat, 7),
        surfaceDim: _hslToHex(nHue, nSat, 6),
        surfaceBright: _hslToHex(nHue, nSat, 24),
        surfaceContainerLowest: _hslToHex(nHue, nSat, 4),
        surfaceContainerLow: _hslToHex(nHue, nSat, 10),
        surfaceContainer: _hslToHex(nHue, nSat, 13),
        surfaceContainerHigh: _hslToHex(nHue, nSat, 17),
        surfaceContainerHighest: _hslToHex(nHue, nSat, 22),
        onSurface: _hslToHex(nHue, nSat, 90),
        surfaceVariant: _hslToHex(nvHue, nvSat, 30),
        onSurfaceVariant: _hslToHex(nvHue, nvSat, 78),
        inverseSurface: _hslToHex(nHue, nSat, 90),
        inverseOnSurface: _hslToHex(nHue, nSat, 20),
        outline: _hslToHex(nvHue, nvSat, 58),
        outlineVariant: _hslToHex(nvHue, nvSat, 30),
        shadow: "000000",
        scrim: "000000",
        surfaceTint: _hslToHex(pHue, pSat, 78),
        primary: _hslToHex(pHue, pSat, 78),
        onPrimary: _hslToHex(pHue, pSat, 20),
        primaryContainer: _hslToHex(pHue, pSat, 30),
        onPrimaryContainer: _hslToHex(pHue, pSat, 90),
        inversePrimary: _hslToHex(pHue, pSat, 40),
        secondary: _hslToHex(sHue, sSat, 76),
        onSecondary: _hslToHex(sHue, sSat, 20),
        secondaryContainer: _hslToHex(sHue, sSat, 29),
        onSecondaryContainer: _hslToHex(sHue, sSat, 90),
        tertiary: _hslToHex(tHue, tSat, 77),
        onTertiary: _hslToHex(tHue, tSat, 20),
        tertiaryContainer: _hslToHex(tHue, tSat, 31),
        onTertiaryContainer: _hslToHex(tHue, tSat, 90),
        error: "ffb4ab",
        onError: "690005",
        errorContainer: "93000a",
        onErrorContainer: "ffdad6",
        success: "a6d3b0",
        onSuccess: "10381e",
        successContainer: "284f33",
        onSuccessContainer: "c2efcb",
        primaryFixed: _hslToHex(pHue, pSat, 90),
        primaryFixedDim: _hslToHex(pHue, pSat, 78),
        onPrimaryFixed: _hslToHex(pHue, pSat, 12),
        onPrimaryFixedVariant: _hslToHex(pHue, pSat, 30),
        secondaryFixed: _hslToHex(sHue, sSat, 90),
        secondaryFixedDim: _hslToHex(sHue, sSat, 76),
        onSecondaryFixed: _hslToHex(sHue, sSat, 14),
        onSecondaryFixedVariant: _hslToHex(sHue, sSat, 30),
        tertiaryFixed: _hslToHex(tHue, tSat, 90),
        tertiaryFixedDim: _hslToHex(tHue, tSat, 77),
        onTertiaryFixed: _hslToHex(tHue, tSat, 14),
        onTertiaryFixedVariant: _hslToHex(tHue, tSat, 31),
        term0: _hslToHex(nHue, nSat, 18),
        term1: "ff6b8b",
        term2: "78db9b",
        term3: "f5c97b",
        term4: _hslToHex(pHue, pSat, 74),
        term5: _hslToHex((pHue + 45) % 360, pSat, 76),
        term6: _hslToHex((tHue + 180) % 360, tSat, 74),
        term7: _hslToHex(nHue, nSat, 84),
        term8: _hslToHex(nHue, nSat, 48),
        term9: "ff8da6",
        term10: "96ebb5",
        term11: "ffdb99",
        term12: _hslToHex(pHue, pSat, 84),
        term13: _hslToHex((pHue + 45) % 360, pSat, 84),
        term14: _hslToHex((tHue + 180) % 360, tSat, 82),
        term15: "ffffff"
    } : {
        primary_paletteKeyColor: _hslToHex(pHue, pSat, 50),
        secondary_paletteKeyColor: _hslToHex(sHue, sSat, 50),
        tertiary_paletteKeyColor: _hslToHex(tHue, tSat, 50),
        neutral_paletteKeyColor: _hslToHex(nHue, nSat, 50),
        neutral_variant_paletteKeyColor: _hslToHex(nvHue, nvSat, 50),
        background: _hslToHex(nHue, nSat, 98),
        onBackground: _hslToHex(nHue, nSat, 12),
        surface: _hslToHex(nHue, nSat, 98),
        surfaceDim: _hslToHex(nHue, nSat, 87),
        surfaceBright: _hslToHex(nHue, nSat, 98),
        surfaceContainerLowest: "ffffff",
        surfaceContainerLow: _hslToHex(nHue, nSat, 96),
        surfaceContainer: _hslToHex(nHue, nSat, 94),
        surfaceContainerHigh: _hslToHex(nHue, nSat, 91),
        surfaceContainerHighest: _hslToHex(nHue, nSat, 88),
        onSurface: _hslToHex(nHue, nSat, 12),
        surfaceVariant: _hslToHex(nvHue, nvSat, 88),
        onSurfaceVariant: _hslToHex(nvHue, nvSat, 30),
        inverseSurface: _hslToHex(nHue, nSat, 18),
        inverseOnSurface: _hslToHex(nHue, nSat, 94),
        outline: _hslToHex(nvHue, nvSat, 48),
        outlineVariant: _hslToHex(nvHue, nvSat, 76),
        shadow: "000000",
        scrim: "000000",
        surfaceTint: _hslToHex(pHue, pSat, 40),
        primary: _hslToHex(pHue, pSat, 40),
        onPrimary: "ffffff",
        primaryContainer: _hslToHex(pHue, pSat, 90),
        onPrimaryContainer: _hslToHex(pHue, pSat, 14),
        inversePrimary: _hslToHex(pHue, pSat, 80),
        secondary: _hslToHex(sHue, sSat, 42),
        onSecondary: "ffffff",
        secondaryContainer: _hslToHex(sHue, sSat, 90),
        onSecondaryContainer: _hslToHex(sHue, sSat, 16),
        tertiary: _hslToHex(tHue, tSat, 42),
        onTertiary: "ffffff",
        tertiaryContainer: _hslToHex(tHue, tSat, 90),
        onTertiaryContainer: _hslToHex(tHue, tSat, 16),
        error: "ba1a1a",
        onError: "ffffff",
        errorContainer: "ffdad6",
        onErrorContainer: "410002",
        success: "2e6b3e",
        onSuccess: "ffffff",
        successContainer: "b7f0c2",
        onSuccessContainer: "07210e",
        primaryFixed: _hslToHex(pHue, pSat, 90),
        primaryFixedDim: _hslToHex(pHue, pSat, 80),
        onPrimaryFixed: _hslToHex(pHue, pSat, 14),
        onPrimaryFixedVariant: _hslToHex(pHue, pSat, 30),
        secondaryFixed: _hslToHex(sHue, sSat, 90),
        secondaryFixedDim: _hslToHex(sHue, sSat, 78),
        onSecondaryFixed: _hslToHex(sHue, sSat, 16),
        onSecondaryFixedVariant: _hslToHex(sHue, sSat, 32),
        tertiaryFixed: _hslToHex(tHue, tSat, 90),
        tertiaryFixedDim: _hslToHex(tHue, tSat, 78),
        onTertiaryFixed: _hslToHex(tHue, tSat, 16),
        onTertiaryFixedVariant: _hslToHex(tHue, tSat, 32),
        term0: _hslToHex(nHue, nSat, 20),
        term1: "b3261e",
        term2: "1e7e34",
        term3: "b06000",
        term4: _hslToHex(pHue, pSat, 42),
        term5: _hslToHex((pHue + 45) % 360, pSat, 45),
        term6: _hslToHex((tHue + 180) % 360, tSat, 40),
        term7: _hslToHex(nHue, nSat, 34),
        term8: _hslToHex(nHue, nSat, 45),
        term9: "d93025",
        term10: "188038",
        term11: "e37400",
        term12: _hslToHex(pHue, pSat, 34),
        term13: _hslToHex((pHue + 45) % 360, pSat, 36),
        term14: _hslToHex((tHue + 180) % 360, tSat, 32),
        term15: _hslToHex(nHue, nSat, 12)
    };

    return {
        name: "dynamic",
        flavour: v,
        mode: targetMode,
        colours: colours
    };
}
