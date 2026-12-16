{
  description = "Memoria — local voice dictation for NixOS/Linux and macOS";

  inputs.nixpkgs.url = "github:NixOS/nixpkgs/c555305170f8bdcc9d420912c04cdf3d6d61d08c";

  outputs = { self, nixpkgs }:
    let
      lib = nixpkgs.lib;
      systems = [ "x86_64-linux" "aarch64-linux" "aarch64-darwin" ];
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
          version = "0.1.0";
          isX86 = pkgs.stdenv.hostPlatform.isx86_64;
          isDarwin = pkgs.stdenv.hostPlatform.isDarwin;
          modelTools = with pkgs; [ pipewire wl-clipboard wtype pulseaudio libnotify ];
          runtimeLibs = with pkgs; [ wayland libxkbcommon vulkan-loader onnxruntime ];
          linuxBuildInputs = with pkgs; [ wayland libxkbcommon vulkan-loader libGL fontconfig freetype ];
          darwinBuildInputs = with pkgs; [ onnxruntime openssl aws-lc sqlite ];
        in
        pkgs.rustPlatform.buildRustPackage {
          pname = "memoria";
          inherit version;
          src = lib.fileset.toSource {
            root = ./.;
            fileset = lib.fileset.unions [ ./Cargo.toml ./Cargo.lock ./crates ];
          };
          # Updated by `nix build .#memoria` after dependency changes.
          cargoHash = "sha256-FcTgNuYDXvcFRQlkw1SRCrTmYhoR3tWBb9FPBcwymRQ=";

          nativeBuildInputs = with pkgs; [ cmake pkg-config makeWrapper ];
          buildInputs = (with pkgs; [ onnxruntime openssl aws-lc sqlite ]) ++ (if isDarwin then [ ] else linuxBuildInputs);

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
            install -Dm755 target/${pkgs.stdenv.hostPlatform.rust.rustcTargetSpec}/release/memoria $out/bin/memoria
            ${lib.optionalString isDarwin ''
              mkdir -p $out/Applications/Memoria.app/Contents/MacOS $out/Applications/Memoria.app/Contents/Resources
              mv $out/bin/memoria $out/Applications/Memoria.app/Contents/MacOS/memoria
              sed -e "s/@VERSION@/${version}/g" ${./nix/Info.plist} > $out/Applications/Memoria.app/Contents/Info.plist
              ln -s ../Applications/Memoria.app/Contents/MacOS/memoria $out/bin/memoria
            ''}
            runHook postInstall
          '';

          postFixup = lib.optionalString (!isDarwin) ''
            wrapProgram $out/bin/memoria \
              --prefix PATH : ${lib.makeBinPath modelTools} \
              --prefix LD_LIBRARY_PATH : ${lib.makeLibraryPath runtimeLibs}
          '';

          meta = {
            description = "Local voice dictation";
            license = lib.licenses.mit;
            mainProgram = "memoria";
            platforms = lib.platforms.linux ++ lib.platforms.darwin;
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

      checks = lib.genAttrs systems (system:
        let
          pkgs = import nixpkgs { inherit system; };
          pkg = self.packages.${system}.default;
        in {
          default = pkg;
          package = pkg;
          # Headless CPU-painter rendering: no display server, GPU, config or
          # model directory is touched by the app in snapshot mode.
          ui-snapshots = pkgs.runCommand "memoria-ui-snapshots" { nativeBuildInputs = [ pkgs.python3 ]; } ''
            mkdir -p $out
            ${pkg}/bin/memoria --snap $out/general.png --scene general >/dev/null 2>&1
            ${pkg}/bin/memoria --snap $out/models.png --scene models >/dev/null 2>&1
            ${pkg}/bin/memoria --window hud --snap $out/hud.png >/dev/null 2>&1
            test -s $out/general.png
            test -s $out/models.png
            test -s $out/hud.png
            ls -l $out
          '';
        });

      formatter = lib.genAttrs systems (system: (import nixpkgs { inherit system; }).nixfmt-rfc-style);
    };
}
