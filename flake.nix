{
  description = "hwc — general-purpose agentic hardware compiler, verifier, MCP engine & OpenPhone PoC";

  inputs = {
    nixpkgs.url = "github:NixOS/nixpkgs/nixpkgs-unstable";
  };

  outputs = { self, nixpkgs }:
    let
      systems = [ "aarch64-darwin" "x86_64-darwin" "x86_64-linux" "aarch64-linux" ];
      forAllSystems = f: nixpkgs.lib.genAttrs systems (system: f system nixpkgs.legacyPackages.${system});
    in
    {
      devShells = forAllSystems (system: pkgs:
        let
          isDarwin = pkgs.stdenv.hostPlatform.isDarwin;
        in
        {
          default = pkgs.mkShell {
            name = "hwc-dev";

            packages = with pkgs; [
              rustc
              cargo
              clippy
              rustfmt
              pkg-config
              git
              jq
              python313
            ];

            shellHook = pkgs.lib.optionalString isDarwin ''
              export CARGO_HTTP_MULTIPLEXING=false
            '';
          };
        });
    };
}
