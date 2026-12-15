# nix-darwin module for Memoria (macOS).
#
# Installs the package, writes the Nix-managed system config layer (models +
# settings), installs Memoria.app to /Applications for a stable TCC identity,
# and runs it as a launchd user agent. Ad-hoc signing is used by default;
# set `signingIdentity` to a Developer ID/Apple Development identity if you
# have one, otherwise macOS may re-ask for permissions after rebuilds because
# the ad-hoc cdhash changes.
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
  sign =
    if cfg.signingIdentity != null then
      ''codesign --force --deep --sign "${cfg.signingIdentity}" /Applications/Memoria.app''
    else
      ''codesign --force --deep --sign - /Applications/Memoria.app'';
in
{
  options.programs.memoria = {
    enable = lib.mkEnableOption "Memoria local voice dictation";
    package = lib.mkOption {
      type = lib.types.package;
      default = self.packages.${system}.default;
      defaultText = lib.literalExpression "memoria.packages.${system}.default";
      description = "The Memoria package (contains Applications/Memoria.app).";
    };
    models = lib.mkOption {
      type = lib.types.listOf lib.types.str;
      default = [ "parakeet-tdt-v3-int8" ];
      description = "Model ids from nix/models.nix to expose via the Nix-managed system config.";
    };
    settings = lib.mkOption {
      type = lib.types.attrsOf lib.types.anything;
      default = { };
      description = "Memoria system config (TOML-shaped attrset).";
    };
    signingIdentity = lib.mkOption {
      type = lib.types.nullOr lib.types.str;
      default = null;
      description = "codesign identity for /Applications/Memoria.app; null uses ad-hoc signing.";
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

    # The app bundle must live at a stable path outside the Nix store so TCC
    # (Microphone/Accessibility/Input Monitoring) can attach permissions to it.
    system.activationScripts.memoria.text = ''
      mkdir -p /Applications
      rm -rf /Applications/Memoria.app
      cp -R ${cfg.package}/Applications/Memoria.app /Applications/Memoria.app
      ${sign}
    '';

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
