# Home Manager module for Memoria (Linux). Installs the CLI/app, writes the
# Nix-managed system config layer pointing at the selected model packages, and
# runs the background app as a systemd user service.
{ self }:
{ config, lib, pkgs, ... }:
let
  cfg = config.programs.memoria;
  system = pkgs.stdenv.hostPlatform.system;
  modelPaths = map (id: self.packages.${system}.models.${id}) cfg.models;
  settings = lib.recursiveUpdate cfg.settings {
    models = ((cfg.settings.models or { }) // { dirs = modelPaths; });
  };
  systemConfig = (pkgs.formats.toml { }).generate "memoria-system.toml" settings;
in
{
  options.programs.memoria = {
    enable = lib.mkEnableOption "Memoria local voice dictation";
    package = lib.mkOption {
      type = lib.types.package;
      default = self.packages.${system}.default;
      defaultText = lib.literalExpression "memoria.packages.${system}.default";
      description = "The Memoria package.";
    };
    models = lib.mkOption {
      type = lib.types.listOf lib.types.str;
      default = [ "parakeet-tdt-v3-int8" ];
      description = "Model ids from nix/models.nix to expose via the Nix-managed system config.";
    };
    settings = lib.mkOption {
      type = lib.types.attrsOf lib.types.anything;
      default = { };
      description = "Memoria system config (TOML-shaped attrset), merged into the read-only system layer.";
    };
    service.enable = lib.mkOption {
      type = lib.types.bool;
      default = true;
      description = "Run `memoria --background` as a systemd user service.";
    };
  };

  config = lib.mkIf cfg.enable {
    home.packages = [ cfg.package ];

    # The Nix layer is read by the app, the CLI and the systemd service. Values
    # in the user's ~/.config/memoria/config.toml still override this layer.
    home.sessionVariables.MEMORIA_SYSTEM_CONFIG = "${systemConfig}";

    systemd.user.services.memoria = lib.mkIf cfg.service.enable {
      Unit = {
        Description = "Memoria dictation";
        After = [ "graphical-session.target" ];
        PartOf = [ "graphical-session.target" ];
      };
      Service = {
        ExecStart = "${cfg.package}/bin/memoria --background";
        Restart = "on-failure";
        RestartSec = 2;
        Environment = [ "MEMORIA_SYSTEM_CONFIG=${systemConfig}" ];
      };
      Install.WantedBy = [ "graphical-session.target" ];
    };
  };
}
