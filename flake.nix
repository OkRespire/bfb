{
  description = "Boring File Browser (bfb): A TUI File Browser";

  outputs =
    { self, ... }@args:
    let
      pins = (import ./.tack) {
        overrides = args.tackOverrides or { };
      };

      inherit (pins)
        nixpkgs
        fenix
        crane
        flake-utils
        ;
    in
    flake-utils.lib.eachDefaultSystem (
      system:
      let
        pkgs = import nixpkgs { inherit system; };

        toolchain = fenix.packages.${system}.stable.toolchain;

        devToolchain = fenix.packages.${system}.combine [
          fenix.packages.${system}.stable.toolchain
          fenix.packages.${system}.stable.rust-src
          fenix.packages.${system}.stable.rust-analyzer
        ];

        craneLib = (crane.mkLib pkgs).overrideToolchain toolchain;

        cargoToml = builtins.fromTOML (builtins.readFile ./Cargo.toml);

        # Programs bfb shells out to at runtime
        runtimeDeps = if pkgs.stdenv.hostPlatform.isLinux then [ pkgs.xdg-utils ] else [ ];

        commonArgs = {
          pname = cargoToml.package.name;
          version = cargoToml.package.version;

          src = craneLib.cleanCargoSource (craneLib.path ./.);

          strictDeps = true;
          buildInputs = [
            pkgs.chafa
            pkgs.glib
          ];

          nativeBuildInputs = [
            pkgs.pkg-config
            pkgs.makeWrapper
          ]
          ++ pkgs.lib.optionals pkgs.stdenv.hostPlatform.isLinux [
            pkgs.mold
          ];

          RUSTFLAGS = pkgs.lib.optionalString pkgs.stdenv.hostPlatform.isLinux "-C link-arg=-fuse-ld=mold -C link-arg=-B${pkgs.mold}/bin";
        };

        cargoArtifacts = craneLib.buildDepsOnly commonArgs;

        bfb = craneLib.buildPackage (
          commonArgs
          // {
            inherit cargoArtifacts;

            postInstall = ''
              wrapProgram $out/bin/bfb \
                --suffix PATH : ${pkgs.lib.makeBinPath runtimeDeps}
            '';

            meta = {
              description = "Boring File Browser: a simple TUI file browser";
              mainProgram = "bfb";
              license = pkgs.lib.licenses.mit;
            };
          }
        );
      in
      {
        packages.bfb = bfb;
        packages.default = bfb;

        apps.default = {
          type = "app";
          program = pkgs.lib.getExe bfb;
        };

        checks = {
          inherit bfb;

          clippy = craneLib.cargoClippy (
            commonArgs
            // {
              inherit cargoArtifacts;
              cargoClippyExtraArgs = "--all-targets -- --deny warnings";
            }
          );

          fmt = craneLib.cargoFmt {
            inherit (commonArgs) pname version src;
          };

          test = craneLib.cargoTest (commonArgs // { inherit cargoArtifacts; });
        };

        devShells.default = pkgs.mkShell {
          packages = [
            devToolchain
            pkgs.mold
            pkgs.ffmpeg
          ]
          ++ runtimeDeps;

          nativeBuildInputs = [
            pkgs.pkg-config
          ];

          buildInputs = [
            pkgs.glib
            pkgs.chafa
          ];
        };
      }
    );
}
