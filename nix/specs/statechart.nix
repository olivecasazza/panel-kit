{ lib ? (import <nixpkgs> { }).lib }:

# Statechart demo workspace (examples/statechart.rs): every panel body is a
# host binding painted by the example.
let
  workspaceSpecSchema = builtins.fromJSON (builtins.readFile ../schema/workspace-spec.schema.json);
  workspace = import ../lib/mkWorkspaceSpec.nix { inherit lib workspaceSpecSchema; };
  inherit (workspace) mkWorkspaceSpec defaultTheme;

  window = x: y: w: h: z: tile_w: tile_h: {
    inherit x y w h z tile_w tile_h;
    state = "Floating";
  };

  panel = id: title: windowSpec: binding: {
    inherit id title;
    slug = id;
    window = windowSpec;
    content = { kind = "custom"; inherit binding; };
  };
in
mkWorkspaceSpec {
  spec_version = 1;
  id = "statechart";

  layout = {
    units = "CssPx";
    viewport = [ 1280.0 800.0 ];
    preferred_mode = "Floating";
    clamp = {
      outer_w = 0.0;
      outer_h = 0.0;
      floor_w = 320.0;
      floor_h = 240.0;
      inner = 24.0;
      edge = 8.0;
      min_w = 180.0;
      min_h = 120.0;
      max_frac = 0.95;
    };
    tile = {
      resize = { row = 150.0; col_floor = 180.0; outer = 0.0; };
      row_min = 120.0;
      gap = 8.0;
      padding = 8.0;
      fill_viewport = true;
    };
  };

  surface = {
    compact_max = 760.0;
    tablet_max = 1180.0;
    fallback_capabilities = {
      coarse_pointer = false;
      hover = true;
      keyboard = true;
    };
    resize_policy = "scale_floating";
  };

  chrome = {
    metrics = { inset = 0.0; dock_h = 30.0; };
    hit_target_min = 24.0;
    panel_header_h = 22.0;
    panel_frame = true;
    title_in_border = true;
    mode_control = true;
    minimize_control = true;
    maximize_control = true;
    resize_grip = true;
    dock = true;
    dock_label = "dock:";
  };

  input = {
    steps = { coarse = 16.0; fine = 1.0; };
    keymaps = [ ];
  };

  glyphs = "unicode";
  theme = defaultTheme;

  persistence = {
    enabled = true;
    key = "panel_kit_statechart";
    restore = true;
    save_policy = "on_settle";
  };

  panels = [
    (panel "chart" "Statechart" (window 12.0 12.0 820.0 730.0 1 3 4) "statechart.chart")
    (panel "run" "Run" (window 844.0 12.0 424.0 200.0 2 1 1) "statechart.run")
    (panel "trace" "Trace" (window 844.0 224.0 424.0 340.0 3 1 2) "statechart.trace")
    (panel "inspect" "Inspect" (window 844.0 576.0 424.0 166.0 4 1 1) "statechart.inspect")
  ];
}
