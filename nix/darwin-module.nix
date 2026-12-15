# nix-darwin module for Memoria (macOS). The macOS backend is still being
# ported; the package option is required until an aarch64-darwin package is
# published by this flake.
{ self }:
{ config, lib, pkgs, ... }:
let
  cfg = config.programs.memoria;
  systemConfig = (pkgs.formats.toml { }).generate "memoria-system.toml" cfg.settings;
in
{
  options.programs.memoria = {
    enable = lib.mkEnableOption "Memoria local voice dictation";
    package = lib.mkOption {
      type = lib.types.package;
      description = "A Memoria package containing Applications/Memoria.app (aarch64-darwin build).";
    };
    settings = lib.mkOption {
      type = lib.types.attrsOf lib.types.anything;
      default = { };
      description = "Memoria system config (TOML-shaped attrset).";
    };
    launchd.enable = lib.mkOption {
      type = lib.types.bool;
      default = true;
      description = "Run Memoria in the background at login.";
    };
  };

  config = lib.mkIf cfg.enable {
    environment.systemPackages = [ cfg.package ];
    environment.variables.MEMORIA_SYSTEM_CONFIG = "${systemConfig}";
    launchd.user.agents.memoria = lib.mkIf cfg.launchd.enable {
      path = [ cfg.package ];
      serviceConfig = {
        ProgramArguments = [ "/Applications/Memoria.app/Contents/MacOS/memoria" "--background" ];
        RunAtLoad = true;
        KeepAlive = true;
        StandardOutPath = "/tmp/memoria.out.log";
        StandardErrorPath = "/tmp/memoria.err.log";
        EnvironmentVariables = {
          MEMORIA_SYSTEM_CONFIG = "${systemConfig}";
        };
      };
    };
  };
}
