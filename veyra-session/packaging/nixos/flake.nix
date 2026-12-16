{
  description = "Veyra Desktop & Nadi OS NixOS flake recipe (Phase 7 M7.1 — unbuilt on Arch host)";

  inputs = {
    nixpkgs.url = "github:NixOS/nixpkgs/nixos-unstable";
  };

  outputs = { self, nixpkgs }:
    let
      supportedSystems = [ "x86_64-linux" "aarch64-linux" ];
      forAllSystems = f: nixpkgs.lib.genAttrs supportedSystems (system: f system);
    in
    {
      nixosModules.nadi-os = import ./nadi-os-module.nix { inherit self; };
      nixosModules.default = self.nixosModules.nadi-os;

      packages = forAllSystems (system:
        let
          pkgs = nixpkgs.legacyPackages.${system};
        in
        {
          veyra-assets = pkgs.stdenvNoCC.mkDerivation {
            pname = "veyra-assets";
            version = "0.1.0";
            src = ../../../veyra-assets;
            nativeBuildInputs = [ pkgs.cmake pkgs.ninja ];
          };

          veyra-ui = pkgs.stdenvNoCC.mkDerivation {
            pname = "veyra-ui";
            version = "0.1.0";
            src = ../../../veyra-ui;
            nativeBuildInputs = [ pkgs.cmake pkgs.ninja ];
            cmakeFlags = [ "-DCMAKE_INSTALL_LIBDIR=lib" ];
          };

          veyra-apps = pkgs.stdenv.mkDerivation {
            pname = "veyra-apps";
            version = "0.1.0";
            src = ../../../veyra-apps;
            nativeBuildInputs = [ pkgs.cmake pkgs.ninja pkgs.qt6.wrapQtAppsHook ];
            buildInputs = [ pkgs.qt6.qtbase pkgs.qt6.qtdeclarative pkgs.qt6.qtsvg ];
          };

          veyra-settings = pkgs.stdenv.mkDerivation {
            pname = "veyra-settings";
            version = "0.1.0";
            src = ../../../veyra-settings;
            nativeBuildInputs = [ pkgs.cmake pkgs.ninja pkgs.qt6.wrapQtAppsHook ];
            buildInputs = [ pkgs.qt6.qtbase pkgs.qt6.qtdeclarative ];
          };
        });
    };
}
