{
  description = "Oriath Gold 2 - a price-check overlay for Path of Exile 2";

  inputs = {
    nixpkgs.url = "github:NixOS/nixpkgs/nixos-unstable";
    flake-utils.url = "github:numtide/flake-utils";
  };

  outputs = {
    nixpkgs,
    flake-utils,
    ...
  }:
    flake-utils.lib.eachDefaultSystem (
      system: let
        pkgs = import nixpkgs {inherit system;};

        # Loaded at run time by the overlay (Wayland, keyboard maps, Vulkan/GL).
        runtimeDeps = with pkgs; [
          wayland
          libxkbcommon
          vulkan-loader
          libGL
        ];
      in {
        devShells.default = pkgs.mkShell {
          DEV_SHELL = "oriath-gold-2";

          nativeBuildInputs = with pkgs; [
            pkg-config
            rustc
            cargo
            rust-analyzer
            clippy
            rustfmt
          ];

          buildInputs = runtimeDeps;

          # dlopen'd, so they must be on the library path too.
          LD_LIBRARY_PATH = pkgs.lib.makeLibraryPath runtimeDeps;
        };
      }
    );
}
