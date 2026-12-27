{
  config,
  lib,
  pkgs,
  ...
}:

let
  cfg = config.programs.hex;
  json = pkgs.formats.json { };
  home = config.users.users.${cfg.user}.home or "/Users/${cfg.user}";
  supportDir = "${home}/Library/Application Support/hex";
  appPath = cfg.appPath;
  executable = "${appPath}/Contents/MacOS/hex";
  runtimePath = "${lib.makeBinPath [ pkgs.ffmpeg-headless ]}:/opt/homebrew/bin:/usr/local/bin:/usr/bin:/bin:/usr/sbin:/sbin";
  settings =
    lib.filterAttrs (_: value: value != null) {
      dictation_hotkey = cfg.shortcut;
      "transcription.model" = cfg.model;
      "transcription.language" = cfg.language;
    }
    // cfg.settings;
  applySettings = lib.optionalString (settings != { }) ''
    if [ -x ${lib.escapeShellArg executable} ]; then
      /usr/bin/sudo --user=${lib.escapeShellArg cfg.user} -- \
        /usr/bin/env HOME=${lib.escapeShellArg home} \
        HEX_APPLICATION_SUPPORT_DIR=${lib.escapeShellArg supportDir} \
        PATH=/opt/homebrew/bin:/usr/local/bin:/usr/bin:/bin:/usr/sbin:/sbin \
        ${lib.escapeShellArg executable} settings apply ${json.generate "memoria-settings.json" settings} \
        || echo "warning: Memoria could not apply programs.hex.settings" >&2
    fi
  '';
  installModel = pkgs.writeShellApplication {
    name = "memoria-install-model";
    runtimeInputs = [ pkgs.coreutils ];
    text = ''
      if [ -x ${lib.escapeShellArgs [ executable ]} ]; then
        exec ${lib.escapeShellArgs [ executable ]} model install
      fi
    '';
  };
in
{
  options.programs.hex = {
    enable = lib.mkEnableOption "Memoria local voice dictation (Hex fork)";
    package = lib.mkOption {
      type = lib.types.nullOr lib.types.package;
      default = null;
      description = "Optional package providing /Applications/Memoria.app or an app bundle to install.";
    };
    appBundle = lib.mkOption {
      type = lib.types.nullOr lib.types.path;
      default = null;
      description = ''
        A built Memoria.app (or Hex.app) bundle to copy to /Applications on
        activation. Build it on the Mac with scripts/build-app.sh; Nix cannot
        build Hex's Swift/Metal bridges on this host.
      '';
    };
    appPath = lib.mkOption {
      type = lib.types.str;
      default = "/Applications/Memoria.app";
      description = "Stable application bundle path used for TCC and launchd.";
    };
    user = lib.mkOption {
      type = lib.types.str;
      default = config.system.primaryUser;
      description = "The logged-in GUI user that owns the app, settings, and launch agent.";
    };
    autostart = lib.mkEnableOption "Memoria at login with launchd";
    signingIdentity = lib.mkOption {
      type = lib.types.nullOr lib.types.str;
      default = null;
      example = "Developer ID Application: Your Name (TEAMID)";
      description = "Codesign identity for the installed bundle. Null signs ad hoc, which re-prompts TCC after a rebuild.";
    };
    shortcut = lib.mkOption {
      type = lib.types.nullOr lib.types.str;
      default = null;
      example = "control+option+space";
      description = "Dictation shortcut, the dictation_hotkey setting.";
    };
    model = lib.mkOption {
      type = lib.types.nullOr lib.types.str;
      default = null;
      example = "parakeet_v3";
      description = "Transcription model id from hex model list.";
    };
    language = lib.mkOption {
      type = lib.types.nullOr lib.types.str;
      default = null;
      example = "en";
      description = "Dictation language.";
    };
    installModel = lib.mkEnableOption "Download the selected model at login";
    settings = lib.mkOption {
      inherit (json) type;
      default = { };
      example = {
        "dictation_processing.rules.enabled" = true;
        "insertion.enabled" = true;
        "labs.filler_words" = true;
      };
      description = ''
        Settings applied on every activation, keyed as hex settings list
        names them. Declared keys overwrite Memoria's values; settings changed
        in the window that are not declared keep their values.
      '';
    };
  };

  config = lib.mkIf cfg.enable {
    assertions = [
      {
        assertion = config.system.primaryUser != null;
        message = "programs.hex.user needs nix-darwin's system.primaryUser or an explicit programs.hex.user.";
      }
      {
        assertion = cfg.appBundle != null || cfg.package != null;
        message = "programs.hex needs appBundle (built Memoria.app) or package (with an app bundle).";
      }
    ];

    system.activationScripts.applications.text = lib.mkAfter ''
      ${lib.optionalString (cfg.appBundle != null || cfg.package != null) ''
        bundle=""
        if [ -n ${lib.escapeShellArg (if cfg.appBundle != null then toString cfg.appBundle else "${cfg.package}/Applications/Memoria.app")} ]; then
          bundle=${lib.escapeShellArg (if cfg.appBundle != null then toString cfg.appBundle else "${cfg.package}/Applications/Memoria.app")}
        fi
        if [ -d "$bundle" ]; then
          /bin/rm -rf ${lib.escapeShellArg appPath}
          /usr/bin/ditto "$bundle" ${lib.escapeShellArg appPath}
          /usr/sbin/chown -R ${lib.escapeShellArg "${cfg.user}:staff"} ${lib.escapeShellArg appPath}
          plist=${lib.escapeShellArg "${appPath}/Contents/Info.plist"}
          /usr/libexec/PlistBuddy -c "Delete :LSEnvironment" "$plist" >/dev/null 2>&1 || true
          /usr/libexec/PlistBuddy -c "Add :LSEnvironment dict" "$plist" || true
          /usr/libexec/PlistBuddy -c "Add :LSEnvironment:HEX_DISABLE_UPDATES string 1" "$plist" || true
          /usr/libexec/PlistBuddy -c "Add :LSEnvironment:PATH string ${runtimePath}" "$plist" || true
          /usr/libexec/PlistBuddy -c "Set :CFBundleDisplayName Memoria" "$plist" || true
          /usr/libexec/PlistBuddy -c "Set :CFBundleName Memoria" "$plist" || true
          sign=${lib.escapeShellArg (if cfg.signingIdentity != null then cfg.signingIdentity else "-")}
          /usr/bin/codesign --force --deep --sign "$sign" \
            --entitlements ${lib.escapeShellArg "${../.github/release/hex.entitlements}"} \
            ${lib.escapeShellArg appPath} || true
        else
          echo "warning: no Memoria.app bundle at $bundle; leaving ${appPath} unchanged" >&2
        fi
      ''}
      /bin/mkdir -p ${lib.escapeShellArg "${home}/Library/Application Support/hex"}
      /bin/mkdir -p ${lib.escapeShellArg "${home}/Library/Logs/Memoria"}
      /usr/sbin/chown -R ${lib.escapeShellArg "${cfg.user}:staff"} \
        ${lib.escapeShellArg "${home}/Library/Application Support/hex"} \
        ${lib.escapeShellArg "${home}/Library/Logs/Memoria"}
    '';

    system.activationScripts.postActivation.text = lib.mkAfter ''
      ${applySettings}
    '';

    launchd.user.agents.hex = lib.mkIf cfg.autostart {
      command = "${lib.escapeShellArg executable} app --hidden";
      path = [ pkgs.ffmpeg-headless ];
      environment = {
        HEX_APPLICATION_SUPPORT_DIR = supportDir;
        HEX_DISABLE_UPDATES = "1";
      };
      serviceConfig = {
        Label = "org.nixos.memoria";
        RunAtLoad = true;
        KeepAlive = { SuccessfulExit = false; };
        LimitLoadToSessionType = "Aqua";
        StandardOutPath = "${home}/Library/Logs/Memoria/launchd.out.log";
        StandardErrorPath = "${home}/Library/Logs/Memoria/launchd.err.log";
      };
    };

    launchd.user.agents.hex-model = lib.mkIf (cfg.autostart && cfg.installModel) {
      command = "${installModel}/bin/memoria-install-model";
      environment = {
        HEX_APPLICATION_SUPPORT_DIR = supportDir;
        HEX_DISABLE_UPDATES = "1";
      };
      serviceConfig = {
        Label = "org.nixos.memoria-model";
        RunAtLoad = true;
        KeepAlive = { SuccessfulExit = false; };
        ThrottleInterval = 60;
        LimitLoadToSessionType = "Aqua";
      };
    };

    environment.systemPackages = lib.optional (cfg.appBundle != null || cfg.package != null) (
      pkgs.writeShellScriptBin "memoria" ''
        exec /usr/bin/env HEX_DISABLE_UPDATES=1 ${lib.escapeShellArg executable} "$@"
      ''
    );
  };
}
