#!/usr/bin/env bash
# Evaluate the Memoria Home Manager, NixOS and nix-darwin modules against pinned
# nixpkgs/home-manager/nix-darwin revisions. Evaluation only for the packages;
# the generated TOML config files are small and are built to inspect contents.
set -euo pipefail

REPO="$(cd "$(dirname "$0")/.." && pwd)"
TMP="$(mktemp -d "${TMPDIR:-/tmp}/memoria-modcheck.XXXXXX")"
trap 'rm -rf "$TMP"' EXIT

cat > "$TMP/flake.nix" <<FLAKE
{
  description = "Memoria module evaluation checks";
  inputs = {
    nixpkgs.url = "github:NixOS/nixpkgs/c555305170f8bdcc9d420912c04cdf3d6d61d08c";
    memoria.url = "git+file://$REPO";
    home-manager.url = "github:nix-community/home-manager/14c7e02fed7854dc7b5deb2c146e0baa529cbc77";
    nix-darwin.url = "github:nix-darwin/nix-darwin/ae70586711ad0be3f5a17b542809c9bc190f207a";
  };
  outputs = { self, nixpkgs, memoria, home-manager, nix-darwin }:
    let
      hm = home-manager.lib.homeManagerConfiguration {
        pkgs = import nixpkgs { system = "x86_64-linux"; };
        modules = [
          memoria.homeManagerModules.default
          {
            home = { username = "tester"; homeDirectory = "/home/tester"; stateVersion = "25.11"; };
            programs.memoria = {
              enable = true;
              models = [ "whisper-tiny-en" ];
              settings.general.language = "en";
            };
          }
        ];
      };
      nixos = nixpkgs.lib.nixosSystem {
        system = "x86_64-linux";
        modules = [
          memoria.nixosModules.default
          {
            system.stateVersion = "25.11";
            networking.hostName = "memoria-test";
            programs.memoria = {
              enable = true;
              models = [ "whisper-tiny-en" ];
              settings.general.language = "en";
            };
          }
        ];
      };
      darwin = nix-darwin.lib.darwinSystem {
        system = "aarch64-darwin";
        modules = [
          memoria.darwinModules.default
          {
            system.stateVersion = 6;
            programs.memoria = {
              enable = true;
              models = [ "whisper-tiny-en" ];
              settings.general.language = "en";
            };
          }
        ];
      };
    in { hm = hm.config; nixos = nixos.config; darwin = darwin.config; };
}
FLAKE

nix_eval() { nix eval "$@" 2>/dev/null; }
flake="path:$TMP"

hm_exec="$(nix_eval --json "$flake#hm.systemd.user.services.memoria.Service.ExecStart")"
grep -q 'bin/memoria --background' <<<"$hm_exec" || { echo "HM ExecStart unexpected: $hm_exec" >&2; exit 1; }
hm_cfg="$(nix build --no-link --print-out-paths "$flake#hm.home.sessionVariables.MEMORIA_SYSTEM_CONFIG")"
grep -q 'language = "en"' "$hm_cfg" || { echo "HM config missing language" >&2; exit 1; }
grep -q 'whisper-tiny-en' "$hm_cfg" || { echo "HM config missing model path" >&2; exit 1; }

nixos_env="$(nix_eval --raw "$flake#nixos.environment.sessionVariables.MEMORIA_SYSTEM_CONFIG")"
[ "$nixos_env" = "/etc/memoria/config.toml" ] || { echo "NixOS env var unexpected: $nixos_env" >&2; exit 1; }
nixos_cfg="$(nix build --no-link --print-out-paths "$flake#nixos.environment.etc.\"memoria/config.toml\".source")"
grep -q 'whisper-tiny-en' "$nixos_cfg" || { echo "NixOS config missing model path" >&2; exit 1; }
pulse="$(nix_eval --json "$flake#nixos.services.pipewire.pulse.enable")"
[ "$pulse" = "true" ] || { echo "NixOS pipewire pulse not enabled" >&2; exit 1; }

darwin_env="$(nix_eval --json "$flake#darwin.environment.variables")"
grep -q 'MEMORIA_SYSTEM_CONFIG' <<<"$darwin_env" || { echo "darwin env var missing" >&2; exit 1; }
darwin_args="$(nix_eval --json "$flake#darwin.launchd.user.agents.memoria.serviceConfig.ProgramArguments")"
grep -q '/Applications/Memoria.app/Contents/MacOS/memoria' <<<"$darwin_args" || { echo "darwin launchd args unexpected: $darwin_args" >&2; exit 1; }

echo "module checks passed: HM service/config, NixOS package+config+pipewire, darwin env+launchd"
