{
  description = "Memoria local-first voice dictation (Hex fork)";

  inputs = {
    nixpkgs.url = "github:NixOS/nixpkgs/nixos-unstable";
    home-manager = {
      url = "github:nix-community/home-manager";
      inputs.nixpkgs.follows = "nixpkgs";
    };
  };

  outputs =
    { self, nixpkgs, ... }:
    let
      systems = [
        "x86_64-linux"
        "aarch64-linux"
      ];
      forSystems = f: nixpkgs.lib.genAttrs systems (system: f nixpkgs.legacyPackages.${system});
      package = pkgs: self.packages.${pkgs.stdenv.hostPlatform.system}.hex;
    in
    {
      packages = forSystems (
        pkgs:
        let
          hex = pkgs.callPackage ./nix/package.nix { };
        in
        {
          inherit hex;
          memoria = hex;
          default = hex;
        }
      );

      overlays.default = final: _prev: let
        hex = final.callPackage ./nix/package.nix { };
      in {
        inherit hex;
        memoria = hex;
      };

      nixosModules.hex =
        { pkgs, ... }:
        {
          imports = [ ./nix/module.nix ];
          programs.hex.package = nixpkgs.lib.mkDefault (package pkgs);
        };
      nixosModules.memoria = self.nixosModules.hex;
      nixosModules.default = self.nixosModules.hex;

      homeManagerModules.hex =
        { pkgs, ... }:
        {
          imports = [ ./nix/hm-module.nix ];
          programs.hex.package = nixpkgs.lib.mkDefault (package pkgs);
        };
      homeManagerModules.memoria = self.homeManagerModules.hex;
      homeManagerModules.default = self.homeManagerModules.hex;

      darwinModules.hex = ./nix/darwin-module.nix;
      darwinModules.memoria = self.darwinModules.hex;
      darwinModules.default = self.darwinModules.hex;

      devShells = forSystems (pkgs: {
        default = (package pkgs).devShell;
      });
      checks = forSystems (pkgs: import ./nix/checks.nix { inherit self pkgs; });
      formatter = forSystems (pkgs: pkgs.nixfmt);
    };
}
