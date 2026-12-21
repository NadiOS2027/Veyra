{
  description = "Veyra Wayland Desktop Environment — composable Nix flake (Phase 7 / Nadi OS M0)";

  # Verified 2026-12-05: `nix flake check` and `nix build` pass on x86_64-linux across all 10 packages (including `veyra-greeter` in `veyra-apps` and Path 2 handoff flags in `veyra-compositor`/`veyra-session`/`veyra-shell`) + default + NixOS modules.

  nixConfig = {
    extra-substituters = [ "https://nadios.cachix.org" ];
    extra-trusted-public-keys = [ "nadios.cachix.org-1:eCTV3wz0gKzJ8rsEp0Hd6UvzoBgi05co8cG5Hq0xB8o=" ];
  };

  inputs = {
    nixpkgs.url = "github:NixOS/nixpkgs/nixos-unstable";
    m3shapes = {
      url = "github:soramanew/m3shapes/32ad9ce328bb77ed349b40a3be10ee9ea610b8ab";
      inputs.nixpkgs.follows = "nixpkgs";
    };
  };

  outputs = { self, nixpkgs, m3shapes }:
    let
      supportedSystems = [ "x86_64-linux" "aarch64-linux" ];
      forAllSystems = f: nixpkgs.lib.genAttrs supportedSystems (system: f system);
      unifiedVersion = nixpkgs.lib.trim (builtins.readFile ./VERSION);

      mkPackages = pkgs: m3shapesPkg:
        let
          lib = pkgs.lib;
          cleanSrc = dir:
            lib.cleanSourceWith {
              src = dir;
              filter = path: type:
                let
                  base = baseNameOf (toString path);
                in
                !(type == "directory" && builtins.elem base [ "target" "build" ".git" ".dart_tool" "ephemeral" ])
                && !(lib.hasPrefix "result" base);
            };

          veyra-assets = pkgs.stdenvNoCC.mkDerivation {
            pname = "veyra-assets";
            version = unifiedVersion;
            src = cleanSrc ./veyra-assets;
            nativeBuildInputs = [ pkgs.cmake pkgs.ninja ];
            meta = {
              description = "CC0-1.0 icons, logo, and 4K dark/light Prism wallpapers for Veyra";
              license = lib.licenses.cc0;
              platforms = lib.platforms.linux;
            };
          };

          veyra-papirus-icon-theme = pkgs.runCommand "veyra-papirus-icon-theme-${pkgs.papirus-icon-theme.version}" {
            nativeBuildInputs = [ pkgs.gtk3 ];
            meta = pkgs.papirus-icon-theme.meta // {
              description = "Papirus Icon Theme with Nadi OS / Veyra supplemental app and tray icons";
            };
          } ''
            mkdir -p $out/share
            cp -a ${pkgs.papirus-icon-theme}/share/icons $out/share/icons
            chmod -R u+w $out/share/icons
            cp -a --no-preserve=mode,ownership ${cleanSrc ./veyra-assets/papirus-extra}/. $out/share/icons/
            for theme in Papirus Papirus-Dark Papirus-Light; do
              if [ -f "$out/share/icons/$theme/index.theme" ]; then
                gtk-update-icon-cache -q -t -f "$out/share/icons/$theme"
              fi
            done
          '';

          veyra-ui = pkgs.stdenvNoCC.mkDerivation {
            pname = "veyra-ui";
            version = unifiedVersion;
            src = cleanSrc ./veyra-ui;
            nativeBuildInputs = [ pkgs.cmake pkgs.ninja ];
            cmakeFlags = [ "-DCMAKE_INSTALL_LIBDIR=lib" ];
            meta = {
              description = "Clean-room Qt 6/QML design system (Veyra.UI)";
              license = lib.licenses.mit;
              platforms = lib.platforms.linux;
            };
          };

          veyra-compositor = pkgs.rustPlatform.buildRustPackage {
            pname = "veyra-compositor";
            version = unifiedVersion;
            NADI_UNIFIED_VERSION = unifiedVersion;
            src = cleanSrc ./veyra-compositor;
            cargoLock.lockFile = ./veyra-compositor/Cargo.lock;
            nativeBuildInputs = [ pkgs.pkg-config pkgs.makeWrapper ];
            buildInputs = [
              pkgs.wayland
              pkgs.libxkbcommon
              pkgs.libinput
              pkgs.udev
              pkgs.seatd
              pkgs.libdrm
              pkgs.libgbm
              pkgs.libGL
              pkgs.libglvnd
              pkgs.pixman
            ];
            doCheck = false;
            postFixup = ''
              wrapProgram $out/bin/veyra-compositor \
                --suffix LD_LIBRARY_PATH : "${lib.makeLibraryPath [ pkgs.wayland pkgs.libxkbcommon pkgs.libgbm pkgs.libglvnd pkgs.libGL ]}"
            '';
            meta = {
              description = "Veyra Wayland compositor with Prism scaling and Flow tiling";
              license = lib.licenses.mit;
              platforms = lib.platforms.linux;
            };
          };

          veyra-services = pkgs.rustPlatform.buildRustPackage {
            pname = "veyra-services";
            version = unifiedVersion;
            NADI_UNIFIED_VERSION = unifiedVersion;
            src = cleanSrc ./veyra-services;
            cargoLock.lockFile = ./veyra-services/Cargo.lock;
            nativeBuildInputs = [ pkgs.makeWrapper ];
            doCheck = false;
            postFixup = ''
              wrapProgram $out/bin/veyra-services \
                --prefix PATH : "${pkgs.lib.makeBinPath [ pkgs.wl-clipboard pkgs.glib pkgs.xrdb pkgs.systemd pkgs.dbus ]}"
            '';
            meta = {
              description = "Unified configuration authority and system adapters (org.veyra.Services1)";
              license = lib.licenses.mit;
              platforms = lib.platforms.linux;
            };
          };

          veyra-link = pkgs.rustPlatform.buildRustPackage {
            pname = "veyra-link";
            version = unifiedVersion;
            NADI_UNIFIED_VERSION = unifiedVersion;
            src = cleanSrc ./veyra-link;
            cargoLock.lockFile = ./veyra-link/Cargo.lock;
            nativeBuildInputs = [ pkgs.makeWrapper ];
            doCheck = true;
            postInstall = ''
              ln -sf nadi-link $out/bin/nadi-linkd
            '';
            postFixup = ''
              wrapProgram $out/bin/nadi-link \
                --prefix PATH : "${pkgs.lib.makeBinPath [ pkgs.wl-clipboard pkgs.xdg-utils ]}"
            '';
            meta = {
              description = "Link to Nadi OS zero-cloud mTLS LAN bridge and org.nadios.Link1 daemon";
              license = lib.licenses.mit;
              platforms = lib.platforms.linux;
            };
          };

          veyra-session = pkgs.rustPlatform.buildRustPackage {
            pname = "veyra-session";
            version = unifiedVersion;
            NADI_UNIFIED_VERSION = unifiedVersion;
            src = cleanSrc ./veyra-session;
            cargoLock.lockFile = ./veyra-session/Cargo.lock;
            doCheck = false;
            postInstall = ''
              install -Dm644 data/veyra.desktop $out/share/wayland-sessions/veyra.desktop
              for u in systemd/*; do
                dest="$out/lib/systemd/user/$(basename "$u")"
                install -Dm644 "$u" "$dest"
                substituteInPlace "$dest" \
                  --replace-quiet "/usr/bin/veyra-compositor" "/run/current-system/sw/bin/veyra-compositor" \
                  --replace-quiet "/usr/bin/veyra-services" "/run/current-system/sw/bin/veyra-services" \
                  --replace-quiet "/usr/bin/veyra-shell" "/run/current-system/sw/bin/veyra-shell" \
                  --replace-quiet "/usr/bin/fcitx5" "/run/current-system/sw/bin/fcitx5"
              done
            '';
            passthru.providedSessions = [ "veyra" ];
            meta = {
              description = "Readiness-driven Wayland session orchestrator and fcitx5 supervisor";
              license = lib.licenses.mit;
              platforms = lib.platforms.linux;
            };
          };

          veyra-screencast-helper = pkgs.stdenv.mkDerivation {
            pname = "veyra-screencast-helper";
            version = unifiedVersion;
            src = cleanSrc ./veyra-portal/helpers/screencast;
            nativeBuildInputs = [
              pkgs.cmake
              pkgs.ninja
              pkgs.pkg-config
              pkgs.wayland-scanner
            ];
            buildInputs = [
              pkgs.pipewire
              pkgs.wayland
            ];
            cmakeFlags = [ "-DCMAKE_INSTALL_LIBDIR=lib" ];
            meta = {
              description = "PipeWire + wlr-screencopy continuous streaming helper for veyra-portal";
              license = lib.licenses.mit;
              platforms = lib.platforms.linux;
            };
          };

          veyra-portal = pkgs.rustPlatform.buildRustPackage {
            pname = "veyra-portal";
            version = unifiedVersion;
            NADI_UNIFIED_VERSION = unifiedVersion;
            src = cleanSrc ./veyra-portal;
            cargoLock.lockFile = ./veyra-portal/Cargo.lock;
            nativeBuildInputs = [ pkgs.makeWrapper ];
            doCheck = false;
            postInstall = ''
              install -Dm755 helpers/veyra-consent-dialog $out/lib/veyra-portal/veyra-consent-dialog
              substituteInPlace $out/lib/veyra-portal/veyra-consent-dialog \
                --replace-fail "#!/usr/bin/env bash" "#!${pkgs.bash}/bin/bash" \
                --replace-fail "exec qml6 " "exec ${pkgs.qt6.qtdeclarative}/bin/qml "
              install -Dm644 helpers/consent_dialog.qml $out/lib/veyra-portal/consent_dialog.qml
              install -Dm755 helpers/veyra-file-chooser $out/lib/veyra-portal/veyra-file-chooser
              substituteInPlace $out/lib/veyra-portal/veyra-file-chooser \
                --replace-fail "#!/usr/bin/env bash" "#!${pkgs.bash}/bin/bash" \
                --replace-fail "exec qml6 " "exec ${pkgs.qt6.qtdeclarative}/bin/qml "
              install -Dm644 helpers/file_chooser.qml $out/lib/veyra-portal/file_chooser.qml
              install -Dm755 helpers/veyra-app-chooser $out/lib/veyra-portal/veyra-app-chooser
              substituteInPlace $out/lib/veyra-portal/veyra-app-chooser \
                --replace-fail "#!/usr/bin/env bash" "#!${pkgs.bash}/bin/bash"
              install -Dm755 ${veyra-screencast-helper}/lib/veyra-portal/veyra-screencast-helper \
                $out/lib/veyra-portal/veyra-screencast-helper
              install -Dm644 data/veyra.portal $out/share/xdg-desktop-portal/portals/veyra.portal
              install -Dm644 data/veyra-portals.conf $out/share/xdg-desktop-portal/veyra-portals.conf
              install -Dm644 data/org.freedesktop.impl.portal.desktop.veyra.service \
                $out/share/dbus-1/services/org.freedesktop.impl.portal.desktop.veyra.service
              substituteInPlace $out/share/dbus-1/services/org.freedesktop.impl.portal.desktop.veyra.service \
                --replace-fail "/usr/lib/xdg-desktop-portal-veyra" "$out/bin/xdg-desktop-portal-veyra"
              install -Dm644 systemd/xdg-desktop-portal-veyra.service \
                $out/lib/systemd/user/xdg-desktop-portal-veyra.service
              substituteInPlace $out/lib/systemd/user/xdg-desktop-portal-veyra.service \
                --replace-fail "/usr/lib/xdg-desktop-portal-veyra" "$out/bin/xdg-desktop-portal-veyra"
              wrapProgram $out/bin/xdg-desktop-portal-veyra \
                --set VEYRA_PORTAL_HELPER_DIR "$out/lib/veyra-portal" \
                --prefix PATH : "${pkgs.lib.makeBinPath [ veyra-apps pkgs.grim ]}"
            '';
            meta = {
              description = "Veyra XDG Desktop Portal backend (xdg-desktop-portal-veyra)";
              license = lib.licenses.mit;
              platforms = lib.platforms.linux;
            };
          };

          veyra-settings = pkgs.stdenv.mkDerivation {
            pname = "veyra-settings";
            version = unifiedVersion;
            src = cleanSrc ./veyra-settings;
            cmakeFlags = [ "-DVEYRA_UNIFIED_VERSION=${unifiedVersion}" ];
            nativeBuildInputs = [
              pkgs.cmake
              pkgs.ninja
              pkgs.qt6.wrapQtAppsHook
            ];
            buildInputs = [
              pkgs.qt6.qtbase
              pkgs.qt6.qtdeclarative
              pkgs.qt6.qtwayland
            ];
            qtWrapperArgs = [
              "--prefix QML_IMPORT_PATH : ${veyra-ui}/lib/qt6/qml"
            ];
            meta = {
              description = "Clean-room standalone GUI settings client for Veyra Desktop";
              license = lib.licenses.mit;
              platforms = lib.platforms.linux;
            };
          };

          veyra-apps = pkgs.stdenv.mkDerivation {
            pname = "veyra-apps";
            version = unifiedVersion;
            cmakeFlags = [ "-DVEYRA_UNIFIED_VERSION=${unifiedVersion}" ];
            src = lib.cleanSourceWith {
              src = cleanSrc ./veyra-apps;
              filter = path: type:
                !(type == "directory"
                  && baseNameOf (toString path) == "video"
                  && baseNameOf (dirOf (toString path)) == "apps");
            };
            nativeBuildInputs = [
              pkgs.cmake
              pkgs.ninja
              pkgs.pkg-config
              pkgs.wayland-scanner
              pkgs.qt6.wrapQtAppsHook
              pkgs.ffmpeg
            ];
            buildInputs = [
              pkgs.qt6.qtbase
              pkgs.qt6.qtdeclarative
              pkgs.qt6.qtmultimedia
              pkgs.qt6.qtimageformats
              pkgs.qt6.qtsvg
              pkgs.qt6.qtwayland
              pkgs.kdePackages.layer-shell-qt
              pkgs.kdePackages.polkit-qt-1
              pkgs.polkit
              pkgs.wayland
            ];
            qtWrapperArgs = [
              "--prefix QML_IMPORT_PATH : ${veyra-ui}/lib/qt6/qml:${pkgs.qt6.qtmultimedia}/${pkgs.qt6.qtbase.qtQmlPrefix}"
              "--prefix QT_PLUGIN_PATH : ${pkgs.kdePackages.layer-shell-qt}/${pkgs.qt6.qtbase.qtPluginPrefix}:${pkgs.qt6.qtimageformats}/${pkgs.qt6.qtbase.qtPluginPrefix}:${pkgs.qt6.qtmultimedia}/${pkgs.qt6.qtbase.qtPluginPrefix}"
              "--prefix PATH : ${pkgs.lib.makeBinPath [ pkgs.wl-clipboard pkgs.grim pkgs.libnotify pkgs.ffmpeg pkgs._7zz pkgs.libarchive pkgs.unar pkgs.zstd pkgs.xz pkgs.bzip2 pkgs.gzip ]}"
            ];
            meta = {
              description = "Clean-room first-party Veyra & Nadi desktop utilities (Files, Archive, Viewer, Capture, Music, Greeter, Nadi Play, Portal Dialogs)";
              license = [ lib.licenses.mit lib.licenses.asl20 ];
              platforms = lib.platforms.linux;
            };
          };

          veyra-video = pkgs.flutter.buildFlutterApplication {
            pname = "veyra-video";
            version = unifiedVersion;
            src = cleanSrc ./veyra-apps/apps/video;
            packageRoot = ".";
            pubspecLock = lib.importJSON ./veyra-apps/apps/video/pubspec.lock.json;
            customSourceBuilders = {
              media_kit_libs_linux = { src, ... }: src;
            };
            buildInputs = [
              pkgs.gtk3
              pkgs.mpv-unwrapped
              pkgs.libepoxy
              pkgs.mimalloc
            ];
            extraWrapProgramArgs = [
              "--prefix"
              "LD_LIBRARY_PATH"
              ":"
              (lib.makeLibraryPath [
                pkgs.mpv-unwrapped
                pkgs.mimalloc
                pkgs.libepoxy
                pkgs.libGL
                pkgs.wayland
                pkgs.libxkbcommon
              ])
              "--set-default"
              "GTK_USE_PORTAL"
              "1"
              "--prefix"
              "PATH"
              ":"
              (pkgs.lib.makeBinPath [ pkgs.xdg-utils ])
            ];
            postInstall = ''
              install -Dm644 data/org.veyra.Video.desktop $out/share/applications/org.veyra.Video.desktop
              install -Dm644 LICENSE $out/share/licenses/veyra-video/LICENSE
              install -Dm644 NOTICE $out/share/licenses/veyra-video/NOTICE
              install -Dm644 licenses/media_kit-LICENSE $out/share/licenses/veyra-video/media_kit-LICENSE
            '';
            meta = {
              description = "Local video player for Veyra Desktop (adapted from Playboy)";
              license = [ lib.licenses.asl20 lib.licenses.mit ];
              mainProgram = "veyra-video";
              platforms = lib.platforms.linux;
            };
          };

          # Isolated GPL-3.0-only desktop shell derivative of caelestia-shell (ADR-012)
          veyra-shell = pkgs.stdenv.mkDerivation {
            pname = "veyra-shell";
            version = unifiedVersion;
            src = cleanSrc ./veyra-shell;
            nativeBuildInputs = [
              pkgs.cmake
              pkgs.ninja
              pkgs.pkg-config
              pkgs.gettext
              pkgs.makeWrapper
              pkgs.qt6.wrapQtAppsHook
            ];
            buildInputs = [
              pkgs.qt6.qtbase
              pkgs.qt6.qtdeclarative
              pkgs.qt6.qtshadertools
              pkgs.qt6.qtmultimedia
              pkgs.qt6.qtimageformats
              pkgs.qt6.qtwayland
              pkgs.xkeyboard-config
              m3shapesPkg
              pkgs.libqalculate
              pkgs.pipewire
              pkgs.aubio
              pkgs.libcava
              pkgs.lm_sensors
            ];
            cmakeFlags = [
              "-DVERSION=${unifiedVersion}"
              "-DGIT_REVISION=d88fc0a1-veyra"
              "-DDISTRIBUTOR=Nadi OS"
              "-DENABLE_MODULES=extras;plugin;shell"
              "-DINSTALL_LIBDIR=lib/caelestia"
              "-DINSTALL_QMLDIR=lib/qt6/qml"
              "-DINSTALL_QSCONFDIR=etc/xdg/quickshell/caelestia"
            ];
            dontWrapQtApps = true;
            postInstall = ''
              mkdir -p $out/bin
              makeWrapper ${pkgs.quickshell}/bin/qs $out/bin/veyra-shell \
                --add-flags "-p $out/etc/xdg/quickshell/caelestia" \
                --set CAELESTIA_LIB_DIR "$out/lib/caelestia" \
                --set VEYRA_LIB_DIR "$out/lib/caelestia" \
                --set CAELESTIA_XKB_RULES_PATH "${pkgs.xkeyboard-config}/share/xkeyboard-config-2/rules/base.lst" \
                --set VEYRA_SETTINGS_BIN "${veyra-settings}/bin/veyra-settings" \
                --set VEYRA_QUICKSHELL_VERSION "${pkgs.quickshell.version}" \
                --set VEYRA_PAPIRUS_ICON_DIR "${veyra-papirus-icon-theme}/share/icons" \
                --prefix XDG_DATA_DIRS : "${veyra-papirus-icon-theme}/share" \
                --prefix QT_PLUGIN_PATH : "${pkgs.qt6.qtimageformats}/${pkgs.qt6.qtbase.qtPluginPrefix}:${pkgs.qt6.qtmultimedia}/${pkgs.qt6.qtbase.qtPluginPrefix}" \
                --prefix QML2_IMPORT_PATH : "$out/lib/qt6/qml:${veyra-ui}/lib/qt6/qml:${m3shapesPkg}/${pkgs.qt6.qtbase.qtQmlPrefix}:${pkgs.qt6.qtmultimedia}/${pkgs.qt6.qtbase.qtQmlPrefix}" \
                --prefix QML_IMPORT_PATH : "$out/lib/qt6/qml:${veyra-ui}/lib/qt6/qml:${m3shapesPkg}/${pkgs.qt6.qtbase.qtQmlPrefix}:${pkgs.qt6.qtmultimedia}/${pkgs.qt6.qtbase.qtQmlPrefix}" \
                --prefix PATH : "${pkgs.lib.makeBinPath [ veyra-apps veyra-video veyra-settings veyra-link pkgs.quickshell pkgs.ddcutil pkgs.brightnessctl pkgs.wl-clipboard ]}"
              cat > $out/bin/veyra-open-settings <<EOF
#!/bin/sh
if ${pkgs.quickshell}/bin/qs ipc --path "$out/etc/xdg/quickshell/caelestia" call nexus open >/dev/null 2>&1; then
  exit 0
fi
exec ${veyra-settings}/bin/veyra-settings "\$@"
EOF
              chmod +x $out/bin/veyra-open-settings
            '';
            meta = {
              description = "Out-of-process GPL-3.0 Veyra Desktop shell (caelestia-shell derivative)";
              license = lib.licenses.gpl3Only;
              platforms = lib.platforms.linux;
            };
          };
        in
        {
          inherit
            veyra-assets
            veyra-papirus-icon-theme
            veyra-ui
            veyra-compositor
            veyra-services
            veyra-link
            veyra-session
            veyra-screencast-helper
            veyra-portal
            veyra-settings
            veyra-apps
            veyra-video
            veyra-shell;
        };
    in
    {
      packages = forAllSystems (system:
        let
          pkgs = nixpkgs.legacyPackages.${system};
          p = mkPackages pkgs m3shapes.packages.${system}.default;
        in
        p // {
          default = pkgs.symlinkJoin {
            name = "veyra-desktop-${unifiedVersion}";
            paths = builtins.attrValues p;
          };
        });

      nixosModules.veyra = { config, lib, pkgs, ... }:
        let
          cfg = config.programs.veyra;
          vPkgs = self.packages.${pkgs.stdenv.hostPlatform.system};
        in
        {
          options.programs.veyra = {
            enable = lib.mkEnableOption "Veyra Wayland Desktop Environment";
            defaultsToml = lib.mkOption {
              type = lib.types.lines;
              default = "";
              description = "Optional read-only factory baseline written to /etc/veyra/defaults.toml";
            };
          };

          config = lib.mkIf cfg.enable {
            environment.systemPackages = [
              vPkgs.veyra-compositor
              vPkgs.veyra-services
              vPkgs.veyra-link
              vPkgs.veyra-session
              vPkgs.veyra-shell
              vPkgs.veyra-settings
              vPkgs.veyra-apps
              vPkgs.veyra-video
              vPkgs.veyra-assets
              vPkgs.veyra-ui
              vPkgs.veyra-portal
              vPkgs.veyra-papirus-icon-theme
              pkgs.ddcutil
              pkgs.brightnessctl
              pkgs.wl-clipboard
            ];

            environment.pathsToLink = [ "/share/backgrounds" "/share/veyra" "/share/fcitx5" ];

            services.displayManager.sessionPackages = [ vPkgs.veyra-session ];
            xdg.portal.extraPortals = [ vPkgs.veyra-portal ];

            environment.etc."veyra/defaults.toml" = lib.mkIf (cfg.defaultsToml != "") {
              text = cfg.defaultsToml;
            };

            environment.sessionVariables = {
              XDG_CURRENT_DESKTOP = lib.mkDefault "Veyra";
              QT_QPA_PLATFORM = lib.mkDefault "wayland;xcb";
              GDK_BACKEND = lib.mkDefault "wayland,x11";
            };
          };
        };

      nixosModules.default = self.nixosModules.veyra;
    };
}
