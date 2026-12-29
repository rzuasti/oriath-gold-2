# home-manager module for the Oriath Gold overlay: its config file and a user service for the daemon.
self: {
  config,
  lib,
  pkgs,
  ...
}: let
  cfg = config.programs.oriath-gold;
  toml = pkgs.formats.toml {};
in {
  options.programs.oriath-gold = {
    enable = lib.mkEnableOption "the Oriath Gold price-check overlay";

    package = lib.mkOption {
      type = lib.types.package;
      default = self.packages.${pkgs.stdenv.hostPlatform.system}.default;
      description = "The oriath-gold package.";
    };

    settings = lib.mkOption {
      type = toml.type;
      default = {};
      example = {
        league = "Conquerors of Wraeclast";
        price_service = "https://prices.example/prices/";
      };
      description = "config.toml: league (required), price_service, game_class, smart_defaults, stat_range, collapse_by_account, budget_requests, budget_seconds, stash (account, tab, quad, folder, trash_below).";
    };
  };

  config = lib.mkIf cfg.enable {
    # Without it the daemon fails at every start.
    assertions = [
      {
        assertion = cfg.settings ? league;
        message = "programs.oriath-gold.settings.league must name the trade league.";
      }
    ];

    home.packages = [cfg.package];
    xdg.configFile."oriath-gold/config.toml".source = toml.generate "oriath-gold-config.toml" cfg.settings;

    systemd.user.services.oriath-gold = {
      Unit = {
        Description = "Oriath Gold price-check overlay";
        PartOf = ["graphical-session.target"];
        After = ["graphical-session.target"];
        X-Restart-Triggers = [config.xdg.configFile."oriath-gold/config.toml".source];
      };
      Service = {
        ExecStart = "${lib.getExe cfg.package} daemon";
        Restart = "on-failure";
        RestartSec = 5;
      };
      Install.WantedBy = ["graphical-session.target"];
    };
  };
}
