{
  description = "Oriath Gold 2 - a price-check overlay for Path of Exile 2";

  inputs = {
    nixpkgs.url = "nixpkgs/nixos-unstable";
  };

  outputs = {
    self,
    nixpkgs,
  }: let
    # System types to support.
    supportedSystems = ["x86_64-linux" "aarch64-linux"];

    # Helper function to generate an attrset '{ x86_64-linux = f "x86_64-linux"; ... }'.
    forEachSystem = nixpkgs.lib.genAttrs supportedSystems;

    # Nixpkgs instantiated for supported system types.
    pkgsBySystem = forEachSystem (system: import nixpkgs {inherit system;});
  in {
    # Development shell to build and test the app locally
    devShells = forEachSystem (system: let
      pkgs = pkgsBySystem.${system};

      # Loaded at run time by the overlay (Wayland, keyboard maps, Vulkan/GL).
      runtimeLibs = with pkgs; [
        wayland
        libxkbcommon
        vulkan-loader
        libGL
      ];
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
            rust-analyzer
          ]
          ++ runtimeLibs;

        # dlopen'd, so they must be on the library path too.
        LD_LIBRARY_PATH = pkgs.lib.makeLibraryPath runtimeLibs;
      };
    });
  };
}
