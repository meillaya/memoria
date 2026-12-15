# NixOS module for Memoria. Provides the package, the Nix-managed system config
# under /etc/memoria/config.toml, a session variable pointing at it, and the
# PipeWire pulse compatibility layer (needed for `pactl` device names).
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
    enable = lib.mkEnableOption "Memoria local voice dictation (system layer)";
    package = lib.mkOption {
      type = lib.types.package;
      default = self.packages.${system}.default;
      defaultText = lib.literalExpression "memoria.packages.${system}.default";
      description = "The Memoria package.";
    };
    models = lib.mkOption {
      type = lib.types.listOf lib.types.str;
      default = [ "parakeet-tdt-v3-int8" ];
      description = "Model ids from nix/models.nix to expose via the system config.";
    };
    settings = lib.mkOption {
      type = lib.types.attrsOf lib.types.anything;
      default = { };
      description = "Memoria system config (TOML-shaped attrset).";
    };
  };

  config = lib.mkIf cfg.enable {
    environment.systemPackages = [ cfg.package ];
    services.pipewire.pulse.enable = lib.mkDefault true;
    environment.etc."memoria/config.toml".source = systemConfig;
    environment.sessionVariables.MEMORIA_SYSTEM_CONFIG = "/etc/memoria/config.toml";
  };
}
