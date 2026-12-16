{ self }:
{ config, lib, pkgs, ... }:

let
  cfg = config.programs.veyra;
in
{
  options.programs.veyra = {
    enable = lib.mkEnableOption "Veyra Wayland Desktop Environment";

    nadiIdentity = lib.mkOption {
      type = lib.types.bool;
      default = true;
      description = ''
        Emit official Nadi OS /etc/os-release identity
        (ID=nadios, ID_LIKE=nixos, NAME="Nadi OS") and enable
        OS-level portal/locale integration reserved for Nadi OS.
      '';
    };
  };

  config = lib.mkIf cfg.enable {
    system.nixos.distroId = lib.mkIf cfg.nadiIdentity (lib.mkDefault "nadios");
    system.nixos.distroName = lib.mkIf cfg.nadiIdentity (lib.mkDefault "Nadi OS");
    environment.etc."os-release".text = lib.mkIf cfg.nadiIdentity (lib.mkForce ''
      NAME="Nadi OS"
      ID=nadios
      ID_LIKE=nixos
      PRETTY_NAME="Nadi OS"
    '');

    xdg.portal = {
      enable = true;
      config.veyra.default = lib.mkDefault [ "veyra" "gtk" ];
      xdgOpenUsePortal = true;
    };

    environment.sessionVariables = {
      XDG_CURRENT_DESKTOP = "Veyra";
      QT_QPA_PLATFORM = "wayland;xcb";
      GDK_BACKEND = "wayland,x11";
      XMODIFIERS = "@im=fcitx";
      QT_IM_MODULES = "wayland;fcitx;ibus";
    };

    i18n.inputMethod = {
      enable = lib.mkDefault true;
      type = lib.mkDefault "fcitx5";
    };

    environment.systemPackages = with self.packages.${pkgs.stdenv.hostPlatform.system}; [
      veyra-assets
      veyra-ui
      veyra-apps
      veyra-settings
    ];
  };
}
