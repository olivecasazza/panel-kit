{
  description = "panel-kit — generic Dioxus panel-workspace library (wasm32)";

  inputs = {
    nixpkgs.url = "github:NixOS/nixpkgs/nixos-unstable";
    # nixos-25.05 is the last channel shipping dioxus-cli 0.6.x, which must
    # match the dioxus 0.6 the library (and its examples) build against.
    nixpkgs-dioxus.url = "github:NixOS/nixpkgs/nixos-25.05";
    flake-utils.url = "github:numtide/flake-utils";
    crane.url = "github:ipetkov/crane";
    rust-overlay = {
      url = "github:oxalica/rust-overlay";
      inputs.nixpkgs.follows = "nixpkgs";
    };
  };

  outputs = { self, nixpkgs, nixpkgs-dioxus, flake-utils, crane, rust-overlay }:
    let
      # Systems the Schrodinger Hydra farm can actually build. Deliberately a
      # subset of eachDefaultSystem: the farm has no x86_64-darwin machine, and
      # a job with no capable builder is not "pending", it is permanently red
      # (Hydra reports it as unsupported(9)).
      #
      # aarch64-linux is omitted for a different reason — the only builder is a
      # 1-job GCP VM, and this crate cross-compiles to wasm32 so its output does
      # not vary by host anyway. x86_64-linux carries the farm's capacity;
      # aarch64-darwin is kept because that is what developers here build on, so
      # a toolchain break on macOS should turn CI red rather than surface as a
      # local surprise.
      hydraSystems = [ "x86_64-linux" "aarch64-darwin" ];

      perSystem = flake-utils.lib.eachDefaultSystem (system:
      let
        pkgs = import nixpkgs {
          inherit system;
          overlays = [ rust-overlay.overlays.default ];
        };
        pkgsDioxus = import nixpkgs-dioxus { inherit system; };
        # The library only ever compiles to wasm32 (Dioxus web) — check it
        # for the target its consumers (jump-cannon, apple-notes-ocr-flow)
        # actually build.
        rustWasm = pkgs.rust-bin.stable.latest.default.override {
          targets = [ "wasm32-unknown-unknown" ];
        };
        rustHost = pkgs.rust-bin.stable.latest.default;
        wasmCraneLib = (crane.mkLib pkgs).overrideToolchain rustWasm;
        src = pkgs.lib.fileset.toSource {
          root = ./.;
          fileset = pkgs.lib.fileset.unions [
            ./Cargo.toml
            ./Cargo.lock
            ./build.rs # generates OUT_DIR/panel-kit-boot.css from core tokens
            ./DESIGN.md # generated token region read by build.rs during crane builds
            ./src
            ./crates
            ./assets # panel-kit.css + panel-kit-boot.css.in, include_str!'d/generated
            ./tools # workspace member manifest only; wasm builds still target panel-kit
            ./examples # one browser demo per component, clippy'd by checks
            ./vendor # vendored third-party crates (vendor/*/VENDORED.md), incl. their WGSL
          ];
        };
        hostSrc = pkgs.lib.fileset.toSource {
          root = ./.;
          fileset = pkgs.lib.fileset.unions [
            ./Cargo.toml
            ./Cargo.lock
            ./build.rs
            ./DESIGN.md
            ./src
            ./crates
            ./assets
            ./examples
            ./tools
            ./tests # integration tests run by the native test lanes
            ./nix # schema, producer, and repository specs used by native parity/tool tests
            ./vendor
          ];
        };
        commonArgs = {
          inherit src;
          strictDeps = true;
          CARGO_BUILD_TARGET = "wasm32-unknown-unknown";
          doCheck = false; # no test runner on bare wasm32
        };
        cargoArtifacts = wasmCraneLib.buildDepsOnly commonArgs;
        panel-kit = wasmCraneLib.buildPackage (commonArgs // {
          inherit cargoArtifacts;
        });
        hostCraneLib = (crane.mkLib pkgs).overrideToolchain rustHost;
        hostArgs = (builtins.removeAttrs commonArgs [ "CARGO_BUILD_TARGET" ]) // {
          src = hostSrc;
          doCheck = true;
        };
        hostCargoArtifacts = hostCraneLib.buildDepsOnly hostArgs;

        mkLayoutLib = import ./nix/lib/mkLayout.nix { inherit (pkgs) lib; };
        workspaceSpecSchema = builtins.fromJSON (
          builtins.readFile ./nix/schema/workspace-spec.schema.json
        );
        mkWorkspaceSpecLib = import ./nix/lib/mkWorkspaceSpec.nix {
          inherit (pkgs) lib;
          inherit workspaceSpecSchema;
        };
        workspaceCanary = import ./nix/specs/workspace-canary.nix {
          inherit (pkgs) lib;
        };
        workspaceCanaryAscii = mkWorkspaceSpecLib.mkWorkspaceSpec
          (workspaceCanary.value // {
            glyphs = "ascii";
          });
        workspace-canary = pkgs.writeText "panel-kit-workspace-canary.json"
          workspaceCanary.json;
        workspace-canary-ascii = pkgs.writeText "panel-kit-workspace-canary-ascii.json"
          workspaceCanaryAscii.json;
        webWorkspace = import ./nix/specs/web-workspace.nix {
          inherit (pkgs) lib;
        };
        # One trio topos spec pair per surface; the ascii pair is the cells layout
        # with the ASCII glyph family, for the ratzilla/WebGL2 backend.
        toposSpecsFor = surface: glyphs: {
          agentic = import ./nix/specs/topos-agentic.nix {
            inherit (pkgs) lib;
            inherit surface glyphs;
          };
          membrane = import ./nix/specs/topos-membrane.nix {
            inherit (pkgs) lib;
            inherit surface glyphs;
          };
        };
        toposWebSpecs = toposSpecsFor "web" "unicode";
        toposCellsSpecs = toposSpecsFor "cells" "unicode";
        toposAsciiSpecs = toposSpecsFor "cells" "ascii";
        # The subobject topos demo reads its own spec pair over the same sorts:
        # the trio's panel grid is shared by every regime, while the demo's
        # carries the Morphism and Invariants host overlays.
        subobjectSpecsFor = surface: glyphs: {
          agentic = import ./nix/specs/topos-agentic-subobject.nix {
            inherit (pkgs) lib;
            inherit surface glyphs;
          };
          membrane = import ./nix/specs/topos-membrane-subobject.nix {
            inherit (pkgs) lib;
            inherit surface glyphs;
          };
        };
        subobjectWebSpecs = subobjectSpecsFor "web" "unicode";
        subobjectCellsSpecs = subobjectSpecsFor "cells" "unicode";
        subobjectAsciiSpecs = subobjectSpecsFor "cells" "ascii";
        # The OKF knowledge catalog is the trio's third regime: one topos per
        # surface, plus its physics morphism.
        okfCatalogSpecFor = surface: glyphs:
          import ./nix/specs/topos-okf-catalog.nix {
            inherit (pkgs) lib;
            inherit surface glyphs;
          };
        okfWebSpec = okfCatalogSpecFor "web" "unicode";
        okfCellsSpec = okfCatalogSpecFor "cells" "unicode";
        okfAsciiSpec = okfCatalogSpecFor "cells" "ascii";
        web-workspace = pkgs.writeText "panel-kit-web-workspace.json"
          webWorkspace.json;
        statechart-workspace = pkgs.writeText "panel-kit-statechart-workspace.json"
          (import ./nix/specs/statechart.nix { inherit (pkgs) lib; }).json;
        statechartEnv = {
          PANEL_KIT_STATECHART_SPEC = "${statechart-workspace}";
        };
        web-workspace-provider-manifest = pkgs.writeText
          "panel-kit-web-workspace-provider-manifest.json"
          (builtins.readFile ./tools/spec-parity/fixtures/web-workspace-provider-manifest.json);
        onePanelWorkspace = mkWorkspaceSpecLib.mkWorkspaceSpec (workspaceCanary.value // {
          id = "workspace-canary-one-panel";
          chrome = workspaceCanary.value.chrome // {
            hit_target_min = 0.0;
            panel_header_h = 0.0;
            panel_frame = false;
            title_in_border = false;
            mode_control = false;
            minimize_control = false;
            maximize_control = false;
            resize_grip = false;
            dock = false;
            dock_label = "";
          };
          persistence = workspaceCanary.value.persistence // {
            key = "panel_kit_canary_one_panel";
            restore = false;
            save_policy = "manual";
          };
          panels = [ (builtins.elemAt workspaceCanary.value.panels 0) ];
        });
        workspace-one-panel = pkgs.writeText "panel-kit-workspace-one-panel.json"
          onePanelWorkspace.json;
        topos-agentic-web = pkgs.writeText "panel-kit-topos-agentic-web.json"
          toposWebSpecs.agentic.json;
        topos-membrane-web = pkgs.writeText "panel-kit-topos-membrane-web.json"
          toposWebSpecs.membrane.json;
        topos-agentic-cells = pkgs.writeText "panel-kit-topos-agentic-cells.json"
          toposCellsSpecs.agentic.json;
        topos-membrane-cells = pkgs.writeText "panel-kit-topos-membrane-cells.json"
          toposCellsSpecs.membrane.json;
        topos-agentic-ascii = pkgs.writeText "panel-kit-topos-agentic-ascii.json"
          toposAsciiSpecs.agentic.json;
        topos-membrane-ascii = pkgs.writeText "panel-kit-topos-membrane-ascii.json"
          toposAsciiSpecs.membrane.json;
        topos-agentic-subobject-web = pkgs.writeText "panel-kit-topos-agentic-subobject-web.json"
          subobjectWebSpecs.agentic.json;
        topos-membrane-subobject-web = pkgs.writeText "panel-kit-topos-membrane-subobject-web.json"
          subobjectWebSpecs.membrane.json;
        topos-agentic-subobject-cells = pkgs.writeText "panel-kit-topos-agentic-subobject-cells.json"
          subobjectCellsSpecs.agentic.json;
        topos-membrane-subobject-cells = pkgs.writeText "panel-kit-topos-membrane-subobject-cells.json"
          subobjectCellsSpecs.membrane.json;
        topos-agentic-subobject-ascii = pkgs.writeText "panel-kit-topos-agentic-subobject-ascii.json"
          subobjectAsciiSpecs.agentic.json;
        topos-membrane-subobject-ascii = pkgs.writeText "panel-kit-topos-membrane-subobject-ascii.json"
          subobjectAsciiSpecs.membrane.json;
        topos-okf-catalog-web = pkgs.writeText "panel-kit-topos-okf-catalog-web.json"
          okfWebSpec.json;
        topos-okf-catalog-cells = pkgs.writeText "panel-kit-topos-okf-catalog-cells.json"
          okfCellsSpec.json;
        topos-okf-catalog-ascii = pkgs.writeText "panel-kit-topos-okf-catalog-ascii.json"
          okfAsciiSpec.json;
        # Base physics topos and the three geometric morphisms are surface-neutral.
        topos-physics = pkgs.writeText "panel-kit-topos-physics.json"
          (import ./nix/specs/topos-physics.nix { inherit (pkgs) lib; }).json;
        morphism-agentic-membrane = pkgs.writeText "panel-kit-morphism-agentic-membrane.json"
          (import ./nix/specs/morphism-agentic-membrane.nix { inherit (pkgs) lib; }).json;
        morphism-agentic-physics = pkgs.writeText "panel-kit-morphism-agentic-physics.json"
          (import ./nix/specs/morphism-agentic-physics.nix { inherit (pkgs) lib; }).json;
        morphism-membrane-physics = pkgs.writeText "panel-kit-morphism-membrane-physics.json"
          (import ./nix/specs/morphism-membrane-physics.nix { inherit (pkgs) lib; }).json;
        morphism-okf-catalog-physics = pkgs.writeText "panel-kit-morphism-okf-catalog-physics.json"
          (import ./nix/specs/morphism-okf-catalog-physics.nix { inherit (pkgs) lib; }).json;
        morphism-okf-catalog-membrane = pkgs.writeText "panel-kit-morphism-okf-catalog-membrane.json"
          (import ./nix/specs/morphism-okf-catalog-membrane.nix { inherit (pkgs) lib; }).json;
        morphism-okf-catalog-agentic = pkgs.writeText "panel-kit-morphism-okf-catalog-agentic.json"
          (import ./nix/specs/morphism-okf-catalog-agentic.nix { inherit (pkgs) lib; }).json;
        morphism-agentic-okf-catalog = pkgs.writeText "panel-kit-morphism-agentic-okf-catalog.json"
          (import ./nix/specs/morphism-agentic-okf-catalog.nix { inherit (pkgs) lib; }).json;
        grammar-trace-lines = pkgs.writeText "panel-kit-grammar-trace-lines.json"
          (import ./nix/grammars/trace-lines.nix { inherit (pkgs) lib; }).json;
        grammar-trace-json = pkgs.writeText "panel-kit-grammar-trace-json.json"
          (import ./nix/grammars/trace-json.nix { inherit (pkgs) lib; }).json;
        # The subobject topos demo parses the original trace site; the trio's
        # grammars above read the merged site.
        grammar-topos-trace-lines = pkgs.writeText "panel-kit-grammar-topos-trace-lines.json"
          (import ./nix/grammars/topos-trace-lines.nix { inherit (pkgs) lib; }).json;
        grammar-topos-trace-json = pkgs.writeText "panel-kit-grammar-topos-trace-json.json"
          (import ./nix/grammars/topos-trace-json.nix { inherit (pkgs) lib; }).json;
        # omp auto-loop: two regimes over the trace and control sites glued
        # along `repo`, each with its own physics morphism into the base.
        topos-autoloop-trace-web = pkgs.writeText "panel-kit-topos-autoloop-trace-web.json"
          (import ./nix/specs/topos-autoloop-trace.nix { inherit (pkgs) lib; surface = "web"; }).json;
        topos-autoloop-control-web = pkgs.writeText "panel-kit-topos-autoloop-control-web.json"
          (import ./nix/specs/topos-autoloop-control.nix { inherit (pkgs) lib; surface = "web"; }).json;
        morphism-autoloop-trace-physics = pkgs.writeText "panel-kit-morphism-autoloop-trace-physics.json"
          (import ./nix/specs/morphism-autoloop-trace-physics.nix { inherit (pkgs) lib; }).json;
        morphism-autoloop-control-physics = pkgs.writeText "panel-kit-morphism-autoloop-control-physics.json"
          (import ./nix/specs/morphism-autoloop-control-physics.nix { inherit (pkgs) lib; }).json;
        grammar-autoloop-trace = pkgs.writeText "panel-kit-grammar-autoloop-trace.json"
          (import ./nix/grammars/autoloop-trace.nix { inherit (pkgs) lib; }).json;
        grammar-autoloop-control = pkgs.writeText "panel-kit-grammar-autoloop-control.json"
          (import ./nix/grammars/autoloop-control.nix { inherit (pkgs) lib; }).json;
        # The pinned OKF corpus as one JSON envelope, plus the grammar
        # package whose rules are data over it. The grammar crate's tests
        # read both from the environment, so the snapshot is canaried by
        # `cargo test -p panel-kit-grammar` rather than by a Rust fixture.
        okf-knowledge-catalog = pkgs.writeText "panel-kit-okf-knowledge-catalog.json"
          (import ./nix/data/okf-knowledge-catalog.nix { inherit (pkgs) lib; });
        grammar-okf = pkgs.writeText "panel-kit-grammar-okf.json"
          (import ./nix/grammars/okf.nix { inherit (pkgs) lib; }).json;
        # The pinned OKF corpus and its grammar package, plus the catalog
        # topos the trio reads as its third regime.
        okfEnv = {
          PANEL_KIT_OKF_GRAMMAR = "${grammar-okf}";
          PANEL_KIT_OKF_DATA = "${okf-knowledge-catalog}";
          PANEL_KIT_OKF_CATALOG = "${topos-okf-catalog-web}";
          PANEL_KIT_OKF_BASE = "${topos-physics}";
          PANEL_KIT_OKF_CATALOG_PHYSICS = "${morphism-okf-catalog-physics}";
        };
        autoloopEnv = {
          PANEL_KIT_TOPOS_PHYSICS = "${topos-physics}";
          PANEL_KIT_AUTOLOOP_TOPOS_TRACE = "${topos-autoloop-trace-web}";
          PANEL_KIT_AUTOLOOP_TOPOS_CONTROL = "${topos-autoloop-control-web}";
          PANEL_KIT_AUTOLOOP_MORPHISM_TRACE_PHYSICS = "${morphism-autoloop-trace-physics}";
          PANEL_KIT_AUTOLOOP_MORPHISM_CONTROL_PHYSICS = "${morphism-autoloop-control-physics}";
          PANEL_KIT_AUTOLOOP_GRAMMAR_TRACE = "${grammar-autoloop-trace}";
          PANEL_KIT_AUTOLOOP_GRAMMAR_CONTROL = "${grammar-autoloop-control}";
          # Written by omp-auto-loop's own producers (graph projection, controlSite).
          PANEL_KIT_AUTOLOOP_DATA_TRACE = "${./nix/data/autoloop-trace.lines}";
          PANEL_KIT_AUTOLOOP_DATA_CONTROL = "${./nix/data/autoloop-control.json}";
        };
        # Every topos host reads its surface's two regime topoi, the base physics
        # topos, the three geometric morphisms, and the shared grammar packages
        # and trace data from the environment.
        toposSpecEnv = agentic: membrane: {
          PANEL_KIT_TOPOS_A = "${agentic}";
          PANEL_KIT_TOPOS_B = "${membrane}";
          PANEL_KIT_TOPOS_PHYSICS = "${topos-physics}";
          PANEL_KIT_MORPHISM = "${morphism-agentic-membrane}";
          PANEL_KIT_MORPHISM_A_PHYSICS = "${morphism-agentic-physics}";
          PANEL_KIT_MORPHISM_B_PHYSICS = "${morphism-membrane-physics}";
          PANEL_KIT_GRAMMAR_LINES = "${grammar-topos-trace-lines}";
          PANEL_KIT_GRAMMAR_JSON = "${grammar-topos-trace-json}";
          PANEL_KIT_DATA_LINES = "${./nix/data/topos-trace.lines}";
          PANEL_KIT_DATA_JSON = "${./nix/data/topos-trace.json}";
        };
        toposWebEnv = toposSpecEnv topos-agentic-subobject-web topos-membrane-subobject-web;
        toposCellsEnv = toposSpecEnv topos-agentic-subobject-cells topos-membrane-subobject-cells;
        toposAsciiEnv = toposSpecEnv topos-agentic-subobject-ascii topos-membrane-subobject-ascii;

        # The trio host reads one site in all three regimes: the three topos
        # specs for one surface, the one physics base, the four morphisms
        # between the regimes, the three morphisms from a regime into the base,
        # and the merged site's two grammars with their one data pair. One env
        # carries the lot, so a trio host and its contract test never have to
        # merge three others.
        trioSpecEnv = agentic: membrane: okfCatalog: {
          PANEL_KIT_TRIO_AGENTIC = "${agentic}";
          PANEL_KIT_TRIO_MEMBRANE = "${membrane}";
          PANEL_KIT_TRIO_OKF_CATALOG = "${okfCatalog}";
          PANEL_KIT_TRIO_BASE = "${topos-physics}";
          PANEL_KIT_TRIO_F = "${morphism-agentic-membrane}";
          PANEL_KIT_TRIO_PSI = "${morphism-okf-catalog-membrane}";
          PANEL_KIT_TRIO_CHI = "${morphism-okf-catalog-agentic}";
          PANEL_KIT_TRIO_OMEGA = "${morphism-agentic-okf-catalog}";
          PANEL_KIT_TRIO_AGENTIC_PHYSICS = "${morphism-agentic-physics}";
          PANEL_KIT_TRIO_MEMBRANE_PHYSICS = "${morphism-membrane-physics}";
          PANEL_KIT_TRIO_OKF_CATALOG_PHYSICS = "${morphism-okf-catalog-physics}";
          PANEL_KIT_TRIO_GRAMMAR_LINES = "${grammar-trace-lines}";
          PANEL_KIT_TRIO_GRAMMAR_JSON = "${grammar-trace-json}";
          PANEL_KIT_TRIO_DATA_LINES = "${./nix/data/trace.lines}";
          PANEL_KIT_TRIO_DATA_JSON = "${./nix/data/trace.json}";
        };
        trioEnv = trioSpecEnv topos-agentic-web topos-membrane-web topos-okf-catalog-web;
        trioCellsEnv = trioSpecEnv topos-agentic-cells topos-membrane-cells topos-okf-catalog-cells;
        trioAsciiEnv = trioSpecEnv topos-agentic-ascii topos-membrane-ascii topos-okf-catalog-ascii;

        workspaceSpecReference = import ./nix/tests/workspace-spec.nix {
          inherit (pkgs) lib;
        };
        workspace-spec-reference = pkgs.writeText "panel-kit-workspace-spec-reference.json"
          workspaceSpecReference.json;
        specParityTool = hostCraneLib.buildPackage (hostArgs // {
          cargoArtifacts = hostCargoArtifacts;
          cargoExtraArgs = "-p spec-parity";
          doCheck = false;
        });
        # --all-targets compiles the TUI crate's tests, which include the shared
        # canary providers the moved examples also include.
        hostClippy = hostCraneLib.cargoClippy (hostArgs // trioCellsEnv // {
          cargoArtifacts = hostCargoArtifacts;
          cargoClippyExtraArgs = "-p panel-kit-tui -p spec-parity -p panel-kit-bb --features panel-kit-tui/spec-plan --all-targets -- -D warnings";
        });
        webExampleClippy = wasmCraneLib.cargoClippy (commonArgs // (workspaceSpecEnv workspace-canary) // {
          inherit cargoArtifacts;
          cargoClippyExtraArgs = "-p panel-kit --features web-runtime --example workspace --target wasm32-unknown-unknown -- -D warnings";
        });
        trioWebExampleClippy = wasmCraneLib.cargoClippy (commonArgs // trioEnv // {
          inherit cargoArtifacts;
          cargoClippyExtraArgs = "-p panel-kit --features web-runtime --example trio --target wasm32-unknown-unknown -- -D warnings";
        });
        autoloopWebExampleClippy = wasmCraneLib.cargoClippy (commonArgs // autoloopEnv // {
          inherit cargoArtifacts;
          cargoClippyExtraArgs = "-p panel-kit --features web-runtime --example autoloop --target wasm32-unknown-unknown -- -D warnings";
        });
        toposWebExampleClippy = wasmCraneLib.cargoClippy (commonArgs // toposWebEnv // {
          inherit cargoArtifacts;
          cargoClippyExtraArgs = "-p panel-kit --features web-runtime --example topos --target wasm32-unknown-unknown -- -D warnings";
        });
        statechartWebExampleClippy = wasmCraneLib.cargoClippy (commonArgs // statechartEnv // {
          inherit cargoArtifacts;
          cargoClippyExtraArgs = "-p panel-kit --features web-runtime --example statechart --target wasm32-unknown-unknown -- -D warnings";
        });
        # The bb engine's artifact is the wasm blob the plugin loads; its gate
        # is clippy over the lib itself, no example needed.
        bbWasmClippy = wasmCraneLib.cargoClippy (commonArgs // {
          inherit cargoArtifacts;
          cargoClippyExtraArgs = "-p panel-kit-bb --target wasm32-unknown-unknown -- -D warnings";
        });
        vendoredWebExampleClippy = wasmCraneLib.cargoClippy (commonArgs // {
          inherit cargoArtifacts;
          cargoClippyExtraArgs = "-p panel-kit --features web-runtime --example vendored --target wasm32-unknown-unknown -- -D warnings";
        });
        # The TUI demos are examples of the root crate, which forwards
        # `spec-plan` to this crate.
        toposTuiNativeClippy = hostCraneLib.cargoClippy (hostArgs // toposCellsEnv // {
          cargoArtifacts = hostCargoArtifacts;
          cargoClippyExtraArgs = "-p panel-kit --features spec-plan --example topos_tui -- -D warnings";
        });
        toposBrowserTuiClippy = wasmCraneLib.cargoClippy (commonArgs // toposAsciiEnv // {
          inherit cargoArtifacts;
          cargoClippyExtraArgs = "-p panel-kit --features spec-plan --example topos_browser_tui --target wasm32-unknown-unknown -- -D warnings";
        });
        trioTuiNativeClippy = hostCraneLib.cargoClippy (hostArgs // trioCellsEnv // {
          cargoArtifacts = hostCargoArtifacts;
          cargoClippyExtraArgs = "-p panel-kit --features spec-plan --example trio_tui -- -D warnings";
        });
        trioBrowserTuiClippy = wasmCraneLib.cargoClippy (commonArgs // trioAsciiEnv // {
          inherit cargoArtifacts;
          cargoClippyExtraArgs = "-p panel-kit --features spec-plan --example trio_browser_tui --target wasm32-unknown-unknown -- -D warnings";
        });
        standalonePanelClippy = hostCraneLib.cargoClippy (hostArgs // {
          cargoArtifacts = hostCargoArtifacts;
          cargoClippyExtraArgs = "-p panel-kit --features spec-plan --example standalone_panel -- -D warnings";
        });
        statechartTuiNativeClippy = hostCraneLib.cargoClippy (hostArgs // {
          cargoArtifacts = hostCargoArtifacts;
          cargoClippyExtraArgs = "-p panel-kit --features spec-plan --example statechart_tui -- -D warnings";
        });
        panelKitExportClippy = hostCraneLib.cargoClippy (hostArgs // {
          cargoArtifacts = hostCargoArtifacts;
          cargoClippyExtraArgs = "-p panel-kit --features static-export --bin panel-kit-export -- -D warnings";
        });
        clippy = pkgs.runCommand "panel-kit-clippy" { } ''
          mkdir -p "$out"
          ln -s ${hostClippy} "$out/host"
          ln -s ${webExampleClippy} "$out/web-example"
          ln -s ${trioWebExampleClippy} "$out/trio-web"
          ln -s ${toposWebExampleClippy} "$out/topos-web"
          ln -s ${autoloopWebExampleClippy} "$out/autoloop-web"
          ln -s ${vendoredWebExampleClippy} "$out/vendored-web"
          ln -s ${statechartWebExampleClippy} "$out/statechart-web"
          ln -s ${toposTuiNativeClippy} "$out/topos-tui-native"
          ln -s ${toposBrowserTuiClippy} "$out/topos-browser-tui"
          ln -s ${trioTuiNativeClippy} "$out/trio-tui-native"
          ln -s ${trioBrowserTuiClippy} "$out/trio-browser-tui"
          ln -s ${standalonePanelClippy} "$out/standalone-panel"
          ln -s ${statechartTuiNativeClippy} "$out/statechart-tui-native"
          ln -s ${panelKitExportClippy} "$out/panel-kit-export"
          ln -s ${bbWasmClippy} "$out/bb-wasm"
        '';
        workspaceSpecEnv = spec: {
          PANEL_KIT_WORKSPACE_SPEC = "${spec}";
        };
        workspaceSpecBuildEnv = workspaceSpecEnv workspace-canary;
        workspaceSpecAsciiBuildEnv = workspaceSpecEnv workspace-canary-ascii;
        workspace-spec-web-canary-wasm = wasmCraneLib.buildPackage (commonArgs // (workspaceSpecEnv workspace-canary) // {
          inherit cargoArtifacts;
          cargoExtraArgs = "--example workspace";
        });
        workspace-spec-web-remainder-wasm = wasmCraneLib.buildPackage (commonArgs // (workspaceSpecEnv web-workspace) // {
          inherit cargoArtifacts;
          cargoExtraArgs = "--example workspace";
        });
        workspace-spec-web-one-panel-wasm = wasmCraneLib.buildPackage (commonArgs // (workspaceSpecEnv workspace-one-panel) // {
          inherit cargoArtifacts;
          cargoExtraArgs = "--example workspace";
        });
        workspace-spec-web-wasm = pkgs.runCommand "workspace-spec-web-wasm" { } ''
          mkdir -p "$out"
          ln -s ${workspace-spec-web-canary-wasm} "$out/canary"
          ln -s ${workspace-spec-web-remainder-wasm} "$out/web-workspace"
          ln -s ${workspace-spec-web-one-panel-wasm} "$out/one-panel"
        '';
        trio-web-wasm = wasmCraneLib.buildPackage (commonArgs // trioEnv // {
          inherit cargoArtifacts;
          cargoExtraArgs = "-p panel-kit --features web-runtime --example trio";
        });
        topos-web-wasm = wasmCraneLib.buildPackage (commonArgs // toposWebEnv // {
          inherit cargoArtifacts;
          cargoExtraArgs = "-p panel-kit --features web-runtime --example topos";
        });
        # The trio as a static site under https://ocasazza.github.io/panel-kit/:
        # trunk bundles the Dioxus example from examples/trio.html with the
        # project path as public URL. Deployed by .github/workflows/pages.yml.
        trio-web-pages = wasmCraneLib.buildTrunkPackage (commonArgs // trioEnv // {
          pname = "panel-kit-trio-pages";
          inherit cargoArtifacts;
          trunkIndexPath = "examples/trio.html";
          trunkExtraBuildArgs = "--example trio --features web-runtime --public-url /panel-kit/ --dist examples/dist";
          wasm-bindgen-cli = pkgs.wasm-bindgen-cli;
        });
        autoloop-web-wasm = wasmCraneLib.buildPackage (commonArgs // autoloopEnv // {
          inherit cargoArtifacts;
          cargoExtraArgs = "-p panel-kit --features web-runtime --example autoloop";
        });
        vendored-web-wasm = wasmCraneLib.buildPackage (commonArgs // {
          inherit cargoArtifacts;
          cargoExtraArgs = "-p panel-kit --features web-runtime --example vendored";
        });
        trio-tui-native = hostCraneLib.buildPackage (hostArgs // trioCellsEnv // {
          cargoArtifacts = hostCargoArtifacts;
          cargoExtraArgs = "-p panel-kit --features spec-plan --example trio_tui";
          doCheck = false;
        });
        trio-browser-tui-wasm = wasmCraneLib.buildPackage (commonArgs // trioAsciiEnv // {
          inherit cargoArtifacts;
          cargoExtraArgs = "-p panel-kit --features spec-plan --example trio_browser_tui";
        });
        topos-tui-native = hostCraneLib.buildPackage (hostArgs // toposCellsEnv // {
          cargoArtifacts = hostCargoArtifacts;
          cargoExtraArgs = "-p panel-kit --features spec-plan --example topos_tui";
          doCheck = false;
        });
        statechart-tui-native = hostCraneLib.buildPackage (hostArgs // {
          cargoArtifacts = hostCargoArtifacts;
          cargoExtraArgs = "-p panel-kit --features spec-plan --example statechart_tui";
          doCheck = false;
        });
        topos-browser-tui-wasm = wasmCraneLib.buildPackage (commonArgs // toposAsciiEnv // {
          inherit cargoArtifacts;
          cargoExtraArgs = "-p panel-kit --features spec-plan --example topos_browser_tui";
        });
        # The topos demo model is renderer-neutral, so its behaviour test runs on
        # the host with the web specs in the environment: the same assertions then
        # cover the shared model and the authored binding tables.
        topos-grammar-test = hostCraneLib.cargoTest (hostArgs // toposWebEnv // {
          cargoArtifacts = hostCargoArtifacts;
          cargoTestExtraArgs = "-p panel-kit --test topos_grammar";
        });
        topos-autoloop-test = hostCraneLib.cargoTest (hostArgs // autoloopEnv // {
          cargoArtifacts = hostCargoArtifacts;
          cargoTestExtraArgs = "-p panel-kit --test topos_autoloop";
        });
        # psi and chi against the real Nix JSON: each validates on its domain
        # and codomain, both commute over the physics base, and the triangle
        # f . chi = psi holds on every sort (a broken psi must fail it).
        topos-trio-morphisms-test = hostCraneLib.cargoTest (hostArgs // trioEnv // {
          cargoArtifacts = hostCargoArtifacts;
          cargoTestExtraArgs = "-p panel-kit --test topos_trio_morphisms";
        });
        # The trio host over the real Nix JSON: every workspace binding of every
        # available (site, regime) pair resolves, the trace site is refused in
        # okf-catalog by name, the graph's tuning is invariant across a site's
        # regimes while its sorts and colours move, the trace site assembles
        # into every stage, a selection survives the trip along psi, and a
        # broken psi fails the load with the triangle named.
        topos-trio-test = hostCraneLib.cargoTest (hostArgs // trioEnv // {
          cargoArtifacts = hostCargoArtifacts;
          cargoTestExtraArgs = "-p panel-kit --test topos_trio";
        });
        workspace-spec-browser-tui-wasm = wasmCraneLib.buildPackage (commonArgs // workspaceSpecAsciiBuildEnv // {
          inherit cargoArtifacts;
          cargoExtraArgs = "-p panel-kit --features spec-plan --example workspace_browser_tui";
        });
        workspace-spec-tui-native = hostCraneLib.buildPackage (hostArgs // workspaceSpecBuildEnv // {
          cargoArtifacts = hostCargoArtifacts;
          cargoExtraArgs = "-p panel-kit --features spec-plan --example workspace_tui";
          doCheck = false;
        });
        # `nix run .#panel-kit-export -- statechart Spec.dot Spec.tla -o chart.svg`
        panel-kit-export = hostCraneLib.buildPackage (hostArgs // {
          cargoArtifacts = hostCargoArtifacts;
          pname = "panel-kit-export";
          cargoExtraArgs = "-p panel-kit --features static-export --bin panel-kit-export";
          doCheck = false;
          meta.mainProgram = "panel-kit-export";
        });
        # The OKF engine is canaried against the pinned corpus itself: the
        # snapshot is only ever read through these two environment
        # variables, so the test asserts real counts, not a fixture.
        okf-grammar-test = hostCraneLib.cargoTest (hostArgs // okfEnv // {
          cargoArtifacts = hostCargoArtifacts;
          cargoTestExtraArgs = "-p panel-kit-grammar";
        });
      in {
        packages.default = panel-kit;
        packages.panel-kit = panel-kit;
        packages.workspace-canary = workspace-canary;
        packages.workspace-spec-reference = workspace-spec-reference;
        packages.workspace-canary-ascii = workspace-canary-ascii;
        packages.web-workspace = web-workspace;
        packages.statechart-workspace = statechart-workspace;
        packages.workspace-one-panel = workspace-one-panel;
        packages.workspace-spec-web-wasm = workspace-spec-web-wasm;
        packages.topos-agentic-web = topos-agentic-web;
        packages.topos-membrane-web = topos-membrane-web;
        packages.topos-agentic-cells = topos-agentic-cells;
        packages.topos-membrane-cells = topos-membrane-cells;
        packages.topos-agentic-ascii = topos-agentic-ascii;
        packages.topos-membrane-ascii = topos-membrane-ascii;
        packages.topos-agentic-subobject-web = topos-agentic-subobject-web;
        packages.topos-membrane-subobject-web = topos-membrane-subobject-web;
        packages.topos-agentic-subobject-cells = topos-agentic-subobject-cells;
        packages.topos-membrane-subobject-cells = topos-membrane-subobject-cells;
        packages.topos-agentic-subobject-ascii = topos-agentic-subobject-ascii;
        packages.topos-membrane-subobject-ascii = topos-membrane-subobject-ascii;
        packages.topos-okf-catalog-web = topos-okf-catalog-web;
        packages.topos-okf-catalog-cells = topos-okf-catalog-cells;
        packages.topos-okf-catalog-ascii = topos-okf-catalog-ascii;
        packages.morphism-okf-catalog-physics = morphism-okf-catalog-physics;
        packages.morphism-okf-catalog-membrane = morphism-okf-catalog-membrane;
        packages.morphism-okf-catalog-agentic = morphism-okf-catalog-agentic;
        packages.topos-physics = topos-physics;
        packages.morphism-agentic-membrane = morphism-agentic-membrane;
        packages.morphism-agentic-physics = morphism-agentic-physics;
        packages.morphism-membrane-physics = morphism-membrane-physics;
        packages.grammar-trace-lines = grammar-trace-lines;
        packages.grammar-trace-json = grammar-trace-json;
        packages.topos-autoloop-trace-web = topos-autoloop-trace-web;
        packages.topos-autoloop-control-web = topos-autoloop-control-web;
        packages.morphism-autoloop-trace-physics = morphism-autoloop-trace-physics;
        packages.morphism-autoloop-control-physics = morphism-autoloop-control-physics;
        packages.grammar-autoloop-trace = grammar-autoloop-trace;
        packages.grammar-autoloop-control = grammar-autoloop-control;
        packages.grammar-okf = grammar-okf;
        packages.okf-knowledge-catalog = okf-knowledge-catalog;
        packages.trio-web-wasm = trio-web-wasm;
        packages.topos-web-wasm = topos-web-wasm;
        packages.trio-web-pages = trio-web-pages;
        packages.autoloop-web-wasm = autoloop-web-wasm;
        packages.trio-tui-native = trio-tui-native;
        packages.trio-browser-tui-wasm = trio-browser-tui-wasm;
        packages.topos-tui-native = topos-tui-native;
        packages.topos-browser-tui-wasm = topos-browser-tui-wasm;
        packages.workspace-spec-browser-tui-wasm = workspace-spec-browser-tui-wasm;
        packages.workspace-spec-tui-native = workspace-spec-tui-native;
        packages.panel-kit-export = panel-kit-export;

        # Version bumper for semantic-release's @semantic-release/exec step
        # (`nix run .#update-version -- 1.2.3`), mirroring how nixstation
        # drives its own lib/version.nix.
        #
        # cargo set-version rather than sed: this is a workspace, so a bump has
        # to touch the root package, both member crates, AND the `version` field
        # of the path-dependency on panel-kit-core — which a naive
        # search-and-replace gets wrong as soon as two crates disagree on
        # version. It rewrites Cargo.lock in the same pass.
        packages.update-version = pkgs.writeShellApplication {
          name = "update-version";
          runtimeInputs = [ pkgs.cargo-edit rustHost ];
          text = ''
            if [ $# -ne 1 ]; then
              echo "usage: update-version <semver>" >&2
              exit 1
            fi
            cargo set-version --workspace "$1"
          '';
        };

        # mkLayout is retained for layout-only downstream flakes; mkWorkspaceSpec
        # is the full authored workspace-spec producer used by the canary.
        lib = {
          inherit (mkLayoutLib)
            mkLayout winStates modes unitKinds schemaVersion tileWMax tileHMax;
          inherit (mkWorkspaceSpecLib) mkWorkspaceSpec defaultTheme;
          inherit workspaceSpecSchema;
        };

        checks = {
          inherit panel-kit;
          clippy = clippy;
          core-unit-tests = hostCraneLib.cargoTest (hostArgs // {
            cargoArtifacts = hostCargoArtifacts;
            cargoTestExtraArgs = "-p panel-kit-core --features spec-json,spec-schema";
            # Wall-clock budgets are calibrated on a laptop; a sandboxed
            # builder of unknown speed reports the timings without failing.
            PANEL_KIT_BUDGETS = "report";
          });
          # Native JSON contract tests for the bb wasm mount.
          bb-native-test = hostCraneLib.cargoTest (hostArgs // {
            cargoArtifacts = hostCargoArtifacts;
            cargoTestExtraArgs = "-p panel-kit-bb";
          });
          spec-parity = pkgs.runCommand "panel-kit-spec-parity" {
            nativeBuildInputs = [ specParityTool ];
            SPEC_PARITY_SCHEMA_PATH = "${./nix/schema/workspace-spec.schema.json}";
            SPEC_PARITY_WORKSPACE_CANARY_JSON = "${workspace-canary}";
            SPEC_PARITY_WORKSPACE_REFERENCE_JSON = "${workspace-spec-reference}";
            SPEC_PARITY_WEB_WORKSPACE_JSON = "${web-workspace}";
            SPEC_PARITY_WEB_WORKSPACE_PROVIDER_MANIFEST_JSON = "${web-workspace-provider-manifest}";
            SPEC_PARITY_FIXED_LAYOUT_JSON = "${./tools/spec-parity/fixtures/fixed-canary-layout.json}";
          } ''
            spec-parity check
            touch "$out"
          '';
          # Filtering by test name still compiles every test target and example,
          # including topos_grammar and the topos, trio and autoloop hosts.
          theme-parity = hostCraneLib.cargoTest (hostArgs // toposWebEnv // trioEnv // autoloopEnv // {
            cargoArtifacts = hostCargoArtifacts;
            cargoTestExtraArgs = "-p panel-kit --features web-runtime theme_parity";
          });
          workspace-spec-web-wasm = workspace-spec-web-wasm;
          trio-web-wasm = trio-web-wasm;
          topos-web-wasm = topos-web-wasm;
          autoloop-web-wasm = autoloop-web-wasm;
          vendored-web-wasm = vendored-web-wasm;
          # The trio demo's laws are only visible once rendered, so the native
          # build runs its offscreen canary: braille graph, resolved bodies,
          # in-place regime switch, site switch, and the refused pair.
          trio-tui-native = pkgs.runCommand "panel-kit-trio-tui-native-check" { } ''
            ${trio-tui-native}/bin/trio_tui --check-offscreen
            touch "$out"
          '';
          trio-browser-tui-wasm = trio-browser-tui-wasm;
          topos-tui-native = topos-tui-native;
          topos-browser-tui-wasm = topos-browser-tui-wasm;
          topos-autoloop-test = topos-autoloop-test;
          topos-grammar-test = topos-grammar-test;
          topos-trio-morphisms-test = topos-trio-morphisms-test;
          topos-trio-test = topos-trio-test;
          okf-grammar-test = okf-grammar-test;
          workspace-spec-browser-tui-wasm = workspace-spec-browser-tui-wasm;
          workspace-spec-tui-native = pkgs.runCommand "panel-kit-workspace-spec-tui-native-check" { } ''
            ${workspace-spec-tui-native}/bin/workspace_tui --check-offscreen
            touch "$out"
          '';
          topos-tui-native-offscreen = pkgs.runCommand "panel-kit-topos-tui-native-check" { } ''
            ${topos-tui-native}/bin/topos_tui --check-offscreen
            touch "$out"
          '';
          statechart-tui-native-offscreen = pkgs.runCommand "panel-kit-statechart-tui-native-check" { } ''
            ${statechart-tui-native}/bin/statechart_tui --check-offscreen
            touch "$out"
          '';
          # Docs must build clean (missing_docs is warn-level in lib.rs;
          # -D warnings promotes it + broken intra-doc links to errors).
          doc = wasmCraneLib.cargoDoc (commonArgs // {
            inherit cargoArtifacts;
            RUSTDOCFLAGS = "-D warnings";
          });
        };

        devShells.default = pkgs.mkShell (toposWebEnv // autoloopEnv // okfEnv // trioEnv // statechartEnv // {
          PANEL_KIT_WORKSPACE_SPEC = "${workspace-canary}";
          packages = [
            rustWasm
            # `dx serve --example <name> --platform web` runs the demos.
            # dx 0.6 shells out to lld for debug wasm links and expects a
            # wasm-bindgen-cli on PATH matching Cargo.lock's wasm-bindgen
            # (0.2.121 — kept in lockstep with nixpkgs' wasm-bindgen-cli).
            pkgsDioxus.dioxus-cli
            pkgs.trunk
            pkgs.wasm-bindgen-cli
            pkgs.lld
          ];
        });
      });
    in
    perSystem // {
      # What Hydra builds. Hydra's flake jobsets evaluate the `hydraJobs`
      # output specifically — `checks` alone is invisible to it — so this
      # re-exports the current check set per buildable system. Job names come
      # out as `<system>.<check>`.
      #
      # Jobsets themselves are declared in hydra-project.json; the project is
      # registered in schrodinger/hydra .hydra/declarative-projects.json.
      hydraJobs =
        let
          perSys = nixpkgs.lib.genAttrs hydraSystems (system: perSystem.checks.${system});
        in
        perSys // {
          # Single green/red summary over every check on every system.
          #
          # This is what the release pipeline hangs off. Hydra's RunCommand
          # plugin fires once per BUILD, so hooking it to a wildcard job
          # matcher would trigger a release once for each check on each system.
          # An aggregate is one build that succeeds only if
          # all its constituents did, so `panel-kit:main:release` fires exactly
          # once — and only when everything is genuinely green.
          #
          # releaseTools.aggregate marks the job `_hydraAggregate`, which is
          # how Hydra knows to wait for the constituents rather than treat this
          # as an ordinary (and trivially empty) derivation.
          release =
            (import nixpkgs { system = "x86_64-linux"; }).releaseTools.aggregate {
              name = "panel-kit-release";
              constituents =
                builtins.concatMap builtins.attrValues (builtins.attrValues perSys);
            };
        };
    };
}
