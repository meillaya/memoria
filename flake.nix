{
  description = "Memoria — local voice dictation for NixOS/Linux and macOS";

  inputs.nixpkgs.url = "github:NixOS/nixpkgs/c555305170f8bdcc9d420912c04cdf3d6d61d08c";

  outputs = { self, nixpkgs }:
    let
      lib = nixpkgs.lib;
      systems = [ "x86_64-linux" "aarch64-linux" ];
      modelsSpec = import ./nix/models.nix;

      mkModels = pkgs:
        let
          artifact = id: spec: pkgs.fetchurl { inherit (spec) url hash; };
        in
        lib.mapAttrs (id: spec:
          if spec.kind == "file" then
            pkgs.runCommand "${id}" { } ''
              mkdir -p $out
              ln -s ${artifact id spec} $out/${id}.bin
            ''
          else
            pkgs.runCommand "${id}" { nativeBuildInputs = [ pkgs.unzip ]; } ''
              mkdir -p $out/${id} work
              unzip -q ${artifact id spec} -d work
              if [ -f work/${id}/encoder-model.int8.onnx ]; then
                cp work/${id}/* $out/${id}/
              else
                cp work/* $out/${id}/ 2>/dev/null || true
              fi
              test -f $out/${id}/encoder-model.int8.onnx
              test -f $out/${id}/decoder_joint-model.int8.onnx
              test -f $out/${id}/nemo128.onnx
              test -f $out/${id}/vocab.txt
            ''
        ) modelsSpec;

      mkPackage = pkgs:
        let
          isX86 = pkgs.stdenv.hostPlatform.isx86_64;
          modelTools = with pkgs; [ pipewire wl-clipboard wtype pulseaudio libnotify ];
          runtimeLibs = with pkgs; [ wayland libxkbcommon vulkan-loader onnxruntime ];
        in
        pkgs.rustPlatform.buildRustPackage {
          pname = "memoria";
          version = "0.1.0";
          src = lib.fileset.toSource {
            root = ./.;
            fileset = lib.fileset.unions [ ./Cargo.toml ./Cargo.lock ./crates ];
          };
          # Updated by `nix build .#memoria` after dependency changes.
          cargoHash = "sha256-HXCBJcwWtX9YIiv+shHIdPN1dlvgthmRKXV6RVmBdI4=";

          nativeBuildInputs = with pkgs; [ cmake pkg-config makeWrapper ];
          buildInputs = with pkgs; [ onnxruntime openssl aws-lc sqlite wayland libxkbcommon vulkan-loader libGL fontconfig freetype ];

          env = {
            ORT_LIB_LOCATION = "${pkgs.onnxruntime}/lib";
            ORT_PREFER_DYNAMIC_LINK = "1";
            WHISPER_DONT_GENERATE_BINDINGS = "1";
          } // lib.optionalAttrs isX86 {
            GGML_NATIVE = "OFF";
            GGML_AVX = "ON";
            GGML_AVX2 = "ON";
            GGML_FMA = "ON";
            GGML_F16C = "ON";
          };

          doCheck = false;

          installPhase = ''
            runHook preInstall
            mkdir -p $out/bin
            install -Dm755 target/${pkgs.stdenv.hostPlatform.rust.rustcTargetSpec}/release/memoria $out/bin/memoria
            runHook postInstall
          '';

          postFixup = ''
            wrapProgram $out/bin/memoria \
              --prefix PATH : ${lib.makeBinPath modelTools} \
              --prefix LD_LIBRARY_PATH : ${lib.makeLibraryPath runtimeLibs}
          '';

          meta = {
            description = "Local voice dictation";
            license = lib.licenses.mit;
            mainProgram = "memoria";
            platforms = lib.platforms.linux;
          };
        };
    in
    {
      packages = lib.genAttrs systems (system:
        let pkgs = import nixpkgs { inherit system; };
        in {
          default = mkPackage pkgs;
          memoria = mkPackage pkgs;
          models = mkModels pkgs;
        });

      apps = lib.genAttrs systems (system: {
        default = {
          type = "app";
          program = "${self.packages.${system}.default}/bin/memoria";
        };
      });

      homeManagerModules.default = import ./nix/hm-module.nix { inherit self; };
      nixosModules.default = import ./nix/nixos-module.nix { inherit self; };
      darwinModules.default = import ./nix/darwin-module.nix { inherit self; };

      checks = lib.genAttrs systems (system: {
        package = self.packages.${system}.default;
      });

      formatter = lib.genAttrs systems (system: (import nixpkgs { inherit system; }).nixfmt-rfc-style);
    };
}
