# magic-coin — torogao-coin presentation layer — reproducible dev environment via Nix flake.
#
# BLOCKED (package build): no Cargo.lock is tracked in this repo, so crane cannot vendor from a tracked lock inside the sandbox (same class as bloch). DevShell lands now; package build unblocks when the repo tracks its lock. Toolchain note: the repo's rust-toolchain.toml is also untracked, so the flake pins the same nightly date (2026-10-30) via fenix toolchainOf instead of deferring to the file.
# What this flake does provide today: a pinned devShell with the
# toolchain and native inputs the build needs, and a flake check that
# builds that shell. `nix flake check` is the gate; cargo on the host
# remains the build path until the blocker clears.
#
# Estate pins: nixpkgs pinned to the same revision across the estate
# (proven by phlow's flake.lock, 2026-12-02).
{
  description = "magic-coin — torogao-coin presentation layer";

  inputs = {
    nixpkgs.url = "github:NixOS/nixpkgs/7a0f122f5090cf4c2ade2a13a0e229d4e19ba71f";
    fenix = {
      url = "github:nix-community/fenix/d30cd5c9c2d376fbecb7cabf999270b62b51dda3";
      inputs.nixpkgs.follows = "nixpkgs";
    };
  };

  outputs = { self, nixpkgs, fenix }:
    let
      system = "x86_64-linux";
      pkgs = nixpkgs.legacyPackages.${system};

      # The repo pins its toolchain by date (nightly-2026-10-30);
      # its rust-toolchain.toml is not tracked in git, so the flake
      # cannot defer to the file and pins the same date via fenix
      # (manifest hash recorded at lock time).
      toolchain = (fenix.packages.${system}.toolchainOf {
        date = "2026-10-30";
        sha256 = "sha256-+Q/GLwBzUc0A/elRKNFL5OkV2z/gKEj2EdIiLT3CS3E=";
      }).defaultToolchain;
      devShell = pkgs.mkShell {
        nativeBuildInputs = with pkgs; [
          pkg-config
          toolchain
        ];
        buildInputs = with pkgs; [ ];
      };
    in
    {
      devShells.${system}.default = devShell;

      checks.${system}.devShell = devShell;
    };
}
