{
  description = "Oriath Gold 2 - a price-check overlay for Path of Exile 2";

  inputs = {
    nixpkgs.url = "nixpkgs/nixos-unstable";

    # Builds the dependencies once, so a code change rebuilds only the workspace.
    crane.url = "github:ipetkov/crane";
  };

  outputs = {
    self,
    nixpkgs,
    crane,
  }: let
    # System types to support.
    supportedSystems = ["x86_64-linux" "aarch64-linux"];

    # Helper function to generate an attrset '{ x86_64-linux = f "x86_64-linux"; ... }'.
    forEachSystem = nixpkgs.lib.genAttrs supportedSystems;

    # Nixpkgs instantiated for supported system types.
    pkgsBySystem = forEachSystem (system: import nixpkgs {inherit system;});

    # Loaded at run time by the overlay (Wayland, keyboard maps, Vulkan/GL).
    runtimeLibsFor = pkgs:
      with pkgs; [
        wayland
        libxkbcommon
        vulkan-loader
        libGL
      ];
  in {
    packages = forEachSystem (system: let
      pkgs = pkgsBySystem.${system};
      craneLib = crane.mkLib pkgs;
      commonArgs = {
        pname = "oriath-gold";
        # The game data is embedded in the binary.
        src = pkgs.lib.fileset.toSource {
          root = ./.;
          fileset = pkgs.lib.fileset.unions [(craneLib.fileset.commonCargoSources ./.) ./data];
        };
        strictDeps = true;
        nativeBuildInputs = [pkgs.pkg-config];
        buildInputs = runtimeLibsFor pkgs; # smithay-client-toolkit links libxkbcommon
        # Tests run in scripts/check.sh; skipping them here keeps deploys fast.
        doCheck = false;
      };
      cargoArtifacts = craneLib.buildDepsOnly commonArgs;
    in {
      default = craneLib.buildPackage (commonArgs
        // {
          inherit cargoArtifacts;
          cargoExtraArgs = "-p oriath-gold";
          meta.mainProgram = "oriath-gold";
          # dlopen'd libraries are found through the RPATH.
          postFixup = ''
            patchelf --add-rpath ${pkgs.lib.makeLibraryPath (runtimeLibsFor pkgs)} $out/bin/oriath-gold
          '';
        });
      # The price service, for the homelab: its own dependencies only, without the overlay's GUI libraries.
      og-prices = let
        args =
          commonArgs
          // {
            pname = "og-prices";
            buildInputs = [];
            cargoExtraArgs = "-p og-prices";
          };
      in
        craneLib.buildPackage (args
          // {
            cargoArtifacts = craneLib.buildDepsOnly args;
            meta.mainProgram = "og-prices";
          });
    });

    nixosModules.og-prices = import ./nix/og-prices.nix self;
    homeManagerModules.default = import ./nix/home-manager.nix self;

    # Development shell to build and test the app locally
    devShells = forEachSystem (system: let
      pkgs = pkgsBySystem.${system};
      runtimeLibs = runtimeLibsFor pkgs;
    in {
      default = pkgs.mkShell {
        DEV_SHELL = "oriath-gold-2";

        # rust-analyzer: standard library sources
        RUST_SRC_PATH = "${pkgs.rustPlatform.rustLibSrc}";

        # Pretty backtraces when tests fail
        RUST_BACKTRACE = "1";

        nativeBuildInputs = with pkgs; [
          pkg-config
        ];
        buildInputs = with pkgs;
          [
            rustc
            cargo
            clippy # Rust linter
            rustfmt # Rust formatter
            cargo-deny # Dependency licenses and advisories
            rust-analyzer
          ]
          ++ runtimeLibs;

        # dlopen'd, so they must be on the library path too.
        LD_LIBRARY_PATH = pkgs.lib.makeLibraryPath runtimeLibs;
      };
    });
  };
}
