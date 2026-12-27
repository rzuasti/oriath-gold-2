# NixOS module for og-prices: builds the price file of one league hourly into a folder the web server serves.
self: {
  config,
  lib,
  pkgs,
  utils,
  ...
}: let
  cfg = config.services.og-prices;
in {
  options.services.og-prices = {
    enable = lib.mkEnableOption "the Oriath Gold price service";

    package = lib.mkOption {
      type = lib.types.package;
      default = self.packages.${pkgs.stdenv.hostPlatform.system}.og-prices;
      description = "The og-prices package.";
    };

    league = lib.mkOption {
      type = lib.types.str;
      example = "Conquerors of Wraeclast";
      description = "The trade league to price, as poe.ninja names it. Change it at each league start.";
    };

    outputDir = lib.mkOption {
      type = lib.types.str;
      default = "/var/lib/og-prices";
      description = "Folder the price file and index.json are written to; serve it read-only.";
    };
  };

  config = lib.mkIf cfg.enable {
    users.users.og-prices = {
      isSystemUser = true;
      group = "og-prices";
    };
    users.groups.og-prices = {};

    systemd.tmpfiles.rules = ["d ${cfg.outputDir} 0755 og-prices og-prices -"];

    systemd.services.og-prices = {
      description = "Oriath Gold price file from poe.ninja";
      after = ["network-online.target"];
      wants = ["network-online.target"];
      serviceConfig = {
        Type = "oneshot";
        User = "og-prices";
        Group = "og-prices";
        ExecStart = utils.escapeSystemdExecArgs [(lib.getExe' cfg.package "og-prices") "--league" cfg.league "--output" cfg.outputDir];
        ReadWritePaths = [cfg.outputDir];
        UMask = "0022";
        # It only needs the network and its output folder.
        ProtectSystem = "strict";
        ProtectHome = true;
        PrivateTmp = true;
        PrivateDevices = true;
        NoNewPrivileges = true;
        ProtectKernelTunables = true;
        ProtectKernelModules = true;
        ProtectControlGroups = true;
        # AF_UNIX for name lookups through nscd.
        RestrictAddressFamilies = ["AF_UNIX" "AF_INET" "AF_INET6"];
        RestrictNamespaces = true;
        LockPersonality = true;
        MemoryDenyWriteExecute = true;
        SystemCallArchitectures = "native";
        SystemCallFilter = ["@system-service"];
        ProtectProc = "invisible";
        ProtectClock = true;
        ProtectHostname = true;
        ProtectKernelLogs = true;
        RestrictRealtime = true;
        RestrictSUIDSGID = true;
        RemoveIPC = true;
        CapabilityBoundingSet = "";
      };
    };

    # Hourly; a 429 stops a run and the next hour is the wait (decision 33).
    systemd.timers.og-prices = {
      wantedBy = ["timers.target"];
      timerConfig = {
        OnCalendar = "hourly";
        RandomizedDelaySec = "5m";
        Persistent = true;
      };
    };
  };
}
