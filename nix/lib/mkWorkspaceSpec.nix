{ lib, workspaceSpecSchema }:

let
  schemaValidator = import ./validateSchema.nix { inherit lib; };

  die = pointer: message: throw "mkWorkspaceSpec: ${pointer}: ${message}";
  join = pointer: segment: if pointer == "" then "/${toString segment}" else "${pointer}/${toString segment}";
  has = value: name: builtins.hasAttr name value;
  require = pointer: value: name: if has value name then value.${name} else die (join pointer name) "missing required field";
  allowed = pointer: names: value:
    if !(builtins.isAttrs value) || value == null then die pointer "expected attrset, got ${builtins.typeOf value}" else
    let unknown = lib.subtractLists names (builtins.attrNames value);
        checked = if unknown == [] then true else die (join pointer (builtins.head unknown))
          "unknown field; allowed fields: ${lib.concatStringsSep ", " names}";
    in builtins.seq checked value;
  asFloat = value: value + 0.0;
  mapIndex = f: values: lib.imap0 f values;
  unique = values: lib.unique (builtins.filter (value: value != null) values);
  enumField = pointer: name: allowed: value:
    let text = if builtins.isString value then value else die (join pointer name) "expected string";
    in if lib.elem text allowed then text else die (join pointer name) "unsupported ${name} ${text}";
  enumList = pointer: name: allowed: value:
    let entries = if builtins.isList value then value else die pointer "expected a list of ${name} values";
    in mapIndex (index: entry:
      let at = join pointer index;
          text = if builtins.isString entry then entry else die at "expected string";
      in if lib.elem text allowed then text else die at "unsupported ${name} ${text}"
    ) entries;

  componentContracts = [ "graph" ];
  capabilities = [ "webgpu" ];
  componentEventKinds = [ "select" "hover" ];
  componentFallbacks = [ "cells" "notice" ];
  layoutAlgorithms = [ "force" "amphiphile" "circle" "grid" "concentric" "spectral" "dagre" "fcose" "sphere" ];

  defaultTheme = {
    colors = {
      background = "#0a0a0a"; surface = "#0d0d0d"; text = "#ededed"; text_muted = "#7a7a7a";
      divider = "#262626"; border = "#5f5f5f"; inverse_background = "#ededed"; inverse_text = "#0a0a0a";
      focus_ring = "#ededed"; primary = "#3b9bff"; secondary = "#ff5fc3"; tertiary = "#ffbd2e";
      highlight = "#5ef38c"; success = "#27c93f"; failure = "#ff5f56"; error = "#ff5f56";
      warning = "#ffbd2e"; info = "#83b7cc";
    };
    typography = {
      family = "ui-monospace, \"SF Mono\", \"JetBrains Mono\", \"Menlo\", \"Consolas\", monospace";
      body_size = 13.0; body_line_height = 1.5; label_size = 0.72; label_weight = 700; label_tracking = 0.06;
    };
    density = { panel_radius = 4.0; badge_radius = 999.0; spacing_xs = 4.0; spacing_sm = 6.0; spacing_md = 8.0; };
  };

  normalizeWorkspace = spec:
    let input = allowed "" [ "spec_version" "id" "layout" "surface" "chrome" "input" "glyphs" "theme" "persistence" "panels" "components" ] spec; in {
      spec_version = require "" input "spec_version";
      id = require "" input "id";
      layout = normalizeLayout "/layout" (require "" input "layout");
      surface = normalizeSurface "/surface" (require "" input "surface");
      chrome = normalizeChrome "/chrome" (require "" input "chrome");
      input = normalizeInput "/input" (require "" input "input");
      glyphs = require "" input "glyphs";
      theme = normalizeTheme "/theme" (require "" input "theme");
      persistence = normalizePersistence "/persistence" (require "" input "persistence");
      panels = mapIndex normalizePanel (require "" input "panels");
      components = mapIndex normalizeComponent (input.components or [ ]);
    };

  normalizeLayout = pointer: value:
    let input = allowed pointer [ "units" "viewport" "preferred_mode" "clamp" "tile" ] value; in {
      units = require pointer input "units";
      viewport = builtins.map asFloat (require pointer input "viewport");
      preferred_mode = require pointer input "preferred_mode";
      clamp = normalizeByFields (join pointer "clamp") [ "outer_w" "outer_h" "floor_w" "floor_h" "inner" "edge" "min_w" "min_h" "max_frac" ] asFloat (require pointer input "clamp");
      tile = normalizeByShape (join pointer "tile") [ "resize" "row_min" "gap" "padding" "fill_viewport" ] {
        resize = normalizeByFields (join pointer "tile/resize") [ "row" "col_floor" "outer" ] asFloat (require (join pointer "tile") (require pointer input "tile") "resize");
        row_min = asFloat (require (join pointer "tile") (require pointer input "tile") "row_min");
        gap = asFloat (require (join pointer "tile") (require pointer input "tile") "gap");
        padding = asFloat (require (join pointer "tile") (require pointer input "tile") "padding");
        fill_viewport = require (join pointer "tile") (require pointer input "tile") "fill_viewport";
      } (require pointer input "tile");
    };

  normalizeSurface = pointer: value:
    let input = allowed pointer [ "compact_max" "tablet_max" "fallback_capabilities" "resize_policy" ] value; in {
      compact_max = asFloat (require pointer input "compact_max");
      tablet_max = asFloat (require pointer input "tablet_max");
      fallback_capabilities = normalizeByFields (join pointer "fallback_capabilities") [ "coarse_pointer" "hover" "keyboard" ] (x: x) (require pointer input "fallback_capabilities");
      resize_policy = require pointer input "resize_policy";
    };

  normalizeChrome = pointer: value:
    let fields = [ "metrics" "hit_target_min" "panel_header_h" "panel_frame" "title_in_border" "mode_control" "minimize_control" "maximize_control" "resize_grip" "dock" "dock_label" ];
        input = allowed pointer fields value; in
    normalizeByShape pointer fields (input // {
      metrics = normalizeByFields (join pointer "metrics") [ "inset" "dock_h" ] asFloat input.metrics;
      hit_target_min = asFloat input.hit_target_min; panel_header_h = asFloat input.panel_header_h;
    }) value;

  normalizeInput = pointer: value:
    let input = allowed pointer [ "steps" "keymaps" ] value; in {
      steps = normalizeByFields (join pointer "steps") [ "coarse" "fine" ] asFloat input.steps;
      keymaps = mapIndex (index: normalizeKeymap (join (join pointer "keymaps") index)) (require pointer input "keymaps");
    };

  normalizeKeymap = pointer: value:
    let input = allowed pointer [ "spec_version" "id" "modes" "rules" ] value; in {
      spec_version = require pointer input "spec_version";
      id = require pointer input "id";
      modes = require pointer input "modes";
      rules = mapIndex (index: normalizeKeymapRule (join (join pointer "rules") index)) (require pointer input "rules");
    };

  normalizeKeymapRule = pointer: value:
    let input = allowed pointer [ "keys" "intent" "modes" "enter" "label" "group" ] value; in {
      keys = require pointer input "keys";
      intent = require pointer input "intent";
      modes = input.modes or null;
      enter = input.enter or null;
      label = input.label or null;
      group = input.group or null;
    };

  normalizePersistence = pointer: value:
    let input = allowed pointer [ "enabled" "key" "restore" "save_policy" ] value; in input;

  normalizeTheme = pointer: value:
    let input = allowed pointer [ "colors" "typography" "density" ] value; in {
      colors = normalizeByFields (join pointer "colors") [ "background" "surface" "text" "text_muted" "divider" "border" "inverse_background" "inverse_text" "focus_ring" "primary" "secondary" "tertiary" "highlight" "success" "failure" "error" "warning" "info" ] (x: x) input.colors;
      typography = normalizeByFields (join pointer "typography") [ "family" "body_size" "body_line_height" "label_size" "label_weight" "label_tracking" ] (x: x) input.typography;
      density = normalizeByFields (join pointer "density") [ "panel_radius" "badge_radius" "spacing_xs" "spacing_sm" "spacing_md" ] asFloat input.density;
    };

  normalizePanel = index: value:
    let pointer = join "/panels" index; input = allowed pointer [ "id" "title" "slug" "window" "content" ] value; in {
      id = input.id; title = input.title; slug = input.slug;
      window = normalizeWindow (join pointer "window") input.window;
      content = normalizeContent (join pointer "content") input.content;
    };

  normalizeWindow = pointer: value:
    let input = allowed pointer [ "x" "y" "w" "h" "state" "z" "tile_w" "tile_h" ] value; in
    input // { x = asFloat input.x; y = asFloat input.y; w = asFloat input.w; h = asFloat input.h; };

  normalizeContent = pointer: value:
    let
      input = if builtins.isAttrs value && value != null then value else allowed pointer [] value;
      kind = require pointer input "kind";
    in
    if kind == "custom" then
      let content = allowed pointer [ "kind" "binding" ] input; in
      { inherit kind; binding = require pointer content "binding"; }
    else if kind == "text" then
      let content = allowed pointer [ "kind" "source" "scroll" ] input; in
      { inherit kind; source = normalizeDataSource (join pointer "source") normalizeText (require pointer content "source"); scroll = require pointer content "scroll"; }
    else if kind == "editor" then
      let content = allowed pointer [ "kind" "binding" "multiline" "placeholder" ] input; in
      { inherit kind; binding = require pointer content "binding"; multiline = require pointer content "multiline"; placeholder = require pointer content "placeholder"; }
    else if kind == "badges" then
      let content = allowed pointer [ "kind" "source" ] input; in
      { inherit kind; source = normalizeDataSource (join pointer "source") normalizeBadges (require pointer content "source"); }
    else if kind == "table" then
      let content = allowed pointer [ "kind" "source" ] input; in
      { inherit kind; source = normalizeDataSource (join pointer "source") normalizeTable (require pointer content "source"); }
    else if kind == "time_series" then
      let content = allowed pointer [ "kind" "source" "unit" ] input; in
      { inherit kind; source = normalizeDataSource (join pointer "source") normalizeSeriesList (require pointer content "source"); unit = require pointer content "unit"; }
    else if kind == "gauges" then
      let content = allowed pointer [ "kind" "source" ] input; in
      { inherit kind; source = normalizeDataSource (join pointer "source") normalizeGaugeList (require pointer content "source"); }
    else if kind == "flamegraph" then
      let content = allowed pointer [ "kind" "source" ] input; in
      { inherit kind; source = normalizeDataSource (join pointer "source") normalizeFlameList (require pointer content "source"); }
    else if kind == "boxplot" then
      let content = allowed pointer [ "kind" "source" ] input; in
      { inherit kind; source = normalizeDataSource (join pointer "source") normalizeBoxList (require pointer content "source"); }
    else if kind == "histogram" then
      let content = allowed pointer [ "kind" "source" "unit" ] input; in
      { inherit kind; source = normalizeDataSource (join pointer "source") normalizeHistogram (require pointer content "source"); unit = require pointer content "unit"; }
    else if kind == "funnel" then
      let content = allowed pointer [ "kind" "source" ] input; in
      { inherit kind; source = normalizeDataSource (join pointer "source") normalizeFunnel (require pointer content "source"); }
    else if kind == "forest" then
      let content = allowed pointer [ "kind" "source" "unit" ] input; in
      { inherit kind; source = normalizeDataSource (join pointer "source") normalizeForest (require pointer content "source"); unit = require pointer content "unit"; }
    else if kind == "meter" then
      let content = allowed pointer [ "kind" "source" ] input; in
      { inherit kind; source = normalizeDataSource (join pointer "source") normalizeMeter (require pointer content "source"); }
    else if kind == "status" then
      let content = allowed pointer [ "kind" "source" ] input; in
      { inherit kind; source = normalizeDataSource (join pointer "source") normalizeStatus (require pointer content "source"); }
    else if kind == "spinner" then
      let content = allowed pointer [ "kind" "label" ] input; in
      { inherit kind; label = normalizeDataSource (join pointer "label") normalizeString (require pointer content "label"); }
    else if kind == "external" then
      let content = allowed pointer [ "kind" "component" "source" "layout" ] input; in
      { inherit kind;
        component = require pointer content "component";
        source = normalizeDataSource (join pointer "source") normalizeGraph (require pointer content "source");
        layout = normalizeGraphLayout (join pointer "layout") (require pointer content "layout"); }
    else if kind == "form" then
      let content = allowed pointer [ "kind" "source" ] input; in
      { inherit kind; source = normalizeDataSource (join pointer "source") normalizeForm (require pointer content "source"); }
    else die (join pointer "kind") "unsupported content kind ${toString kind}";

  normalizeDataSource = pointer: normalizeValue: value:
    let
      sourceInput = if builtins.isAttrs value && value != null then value else allowed pointer [] value;
      source = require pointer sourceInput "source";
    in
    if source == "inline" then
      let input = allowed pointer [ "source" "value" ] sourceInput; in
      { inherit source; value = normalizeValue (join pointer "value") (require pointer input "value"); }
    else if source == "binding" then
      let input = allowed pointer [ "source" "id" ] sourceInput; in
      { inherit source; id = require pointer input "id"; }
    else die (join pointer "source") "expected inline or binding";

  normalizeString = _pointer: value: value;

  normalizeComponent = index: value:
    let
      pointer = join "/components" index;
      input = allowed pointer [ "id" "contract" "requires" "keep_mounted" "min_size" "events" "fallback" ] value;
    in {
      id = require pointer input "id";
      contract = enumField (join pointer "contract") "component contract" componentContracts (require pointer input "contract");
      requires = enumList (join pointer "requires") "capability" capabilities (require pointer input "requires");
      keep_mounted = require pointer input "keep_mounted";
      min_size = map asFloat (require pointer input "min_size");
      events = enumList (join pointer "events") "component event" componentEventKinds (require pointer input "events");
      fallback = enumField (join pointer "fallback") "component fallback" componentFallbacks (require pointer input "fallback");
    };

  normalizeGraphLayout = pointer: value:
    let
      input = allowed pointer [ "algorithm" "group_by" "params" ] value;
      groupBy = require pointer input "group_by";
      params = normalizeByFields (join pointer "params") (builtins.attrNames (require pointer input "params")) asFloat (require pointer input "params");
    in {
      algorithm = enumField (join pointer "algorithm") "layout algorithm" layoutAlgorithms (require pointer input "algorithm");
      group_by = if groupBy == null then null else groupBy;
      params = normalizeByFields (join pointer "params") (builtins.attrNames (require pointer input "params")) asFloat (require pointer input "params");
    };

  normalizeGraph = pointer: value:
    let input = allowed pointer [ "nodes" "edges" ] value; in {
      nodes = mapIndex (index: normalizeGraphNode (join (join pointer "nodes") index)) (require pointer input "nodes");
      edges = mapIndex (index: normalizeGraphEdge (join (join pointer "edges") index)) (require pointer input "edges");
    };

  normalizeGraphNode = pointer: value:
    let
      fields = [ "id" "label" "sort" "color" "size" "mass" "repulsion" ];
      input = allowed pointer fields value;
    in {
      id = require pointer input "id";
      label = require pointer input "label";
      sort = require pointer input "sort";
      color = require pointer input "color";
      size = asFloat (require pointer input "size");
      mass = asFloat (require pointer input "mass");
      repulsion = asFloat (require pointer input "repulsion");
    };

  normalizeGraphEdge = pointer: value:
    let
      fields = [ "source" "target" "kind" "weight" "rest_length" ];
      input = allowed pointer fields value;
    in {
      source = require pointer input "source";
      target = require pointer input "target";
      kind = require pointer input "kind";
      weight = asFloat (require pointer input "weight");
      rest_length = asFloat (require pointer input "rest_length");
    };
  normalizeText = pointer: value: normalizeByShape pointer [ "text" ] value value;
  normalizeBadges = pointer: items: mapIndex (index: normalizeBadge (join pointer index)) items;
  normalizeBadge = pointer: value:
    let input = allowed pointer [ "kind" "field" "value" "active" "with_x" "with_plus" "small" "override_color" "accent_color" "click_kind" "emit_hover" "tone" "variant" ] value; in {
      kind = normalizeBadgeKind (require pointer input "kind");
      field = require pointer input "field";
      value = require pointer input "value";
      active = require pointer input "active";
      with_x = require pointer input "with_x";
      with_plus = require pointer input "with_plus";
      small = require pointer input "small";
      override_color = require pointer input "override_color";
      accent_color = require pointer input "accent_color";
      click_kind = normalizeBadgeClick (require pointer input "click_kind");
      emit_hover = require pointer input "emit_hover";
    } // lib.optionalAttrs (input ? tone) { inherit (input) tone; }
      // lib.optionalAttrs (input ? variant) { inherit (input) variant; };
  normalizeBadgeKind = kind: if builtins.isString kind then { tag = "Tag"; doctype = "Doctype"; folder = "Folder"; author = "Author"; date = "Date"; status = "Status"; generic = "Generic"; }.${kind} or kind else kind;
  normalizeBadgeClick = click: if click == "toggle" then "Toggle" else if click == "clicked" then "Clicked" else click;
  normalizeTable = pointer: value:
    let input = allowed pointer [ "columns" "rows" ] value; in { columns = require pointer input "columns"; rows = require pointer input "rows"; };
  normalizeSeriesList = _pointer: value: value;
  normalizeGaugeList = _pointer: value: value;
  normalizeHistogram = pointer: value:
    let input = allowed pointer [ "samples" "bins" ] value; in
    { samples = require pointer input "samples"; } // lib.optionalAttrs (input ? bins) { inherit (input) bins; };
  normalizeFunnel = _pointer: value: value;
  normalizeForest = pointer: value:
    let input = allowed pointer [ "estimates" "reference" ] value; in
    { estimates = require pointer input "estimates"; } // lib.optionalAttrs (input ? reference) { inherit (input) reference; };
  normalizeFlameList = _pointer: value: value;
  normalizeBoxList = _pointer: value: value;
  normalizeMeter = _pointer: value: value;
  normalizeStatus = _pointer: value: value;
  normalizeForm = _pointer: value: value;

  normalizeByFields = pointer: names: normalize: value:
    let input = allowed pointer names value; in lib.genAttrs names (name: normalize (require pointer input name));
  normalizeByShape = pointer: names: normalized: original: builtins.deepSeq (allowed pointer names original) normalized;

  contentBindings = content:
    if content.kind == "custom" || content.kind == "editor" then [ content.binding ]
    else if content.kind == "spinner" then dataSourceBinding content.label
    else dataSourceBinding (content.source or null);
  dataSourceBinding = source: if source != null && source.source == "binding" then [ source.id ] else [];


  validateValue = value:
    let errors = schemaValidator.validate workspaceSpecSchema value; in
    if errors == [] then value else die "" (lib.concatStringsSep "; " errors);

  mkWorkspaceSpec = spec:
    let value = validateValue (normalizeWorkspace spec); in {
      inherit value;
      json = builtins.toJSON value;
      panel_ids = builtins.map (panel: panel.id) value.panels;
      bindings = unique (lib.concatMap (panel: contentBindings panel.content) value.panels);
    };
in
{
  inherit mkWorkspaceSpec defaultTheme;
}
