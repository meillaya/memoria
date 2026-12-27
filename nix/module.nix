{
  config,
  lib,
  pkgs,
  ...
}:
let
  cfg = config.programs.hex;
in
{
  options.programs.hex = {
    enable = lib.mkEnableOption "Memoria local voice dictation (Hex fork)";
    package = lib.mkOption {
      type = lib.types.package;
      description = "Memoria package to install (the Hex fork).";
    };
  };

  config = lib.mkIf cfg.enable {
    assertions = [
      {
        assertion = lib.elem pkgs.stdenv.hostPlatform.system [
          "x86_64-linux"
          "aarch64-linux"
        ];
        message = "The Memoria Nix package supports x86_64-linux and aarch64-linux only.";
      }
    ];
    environment.systemPackages = [ cfg.package ];
  };
}
