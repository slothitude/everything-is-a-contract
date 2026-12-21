extends Control
##
## EIC Phase 4A/4B - contract editor (us1-spec section 15, layout spec section 10.1).
## Four panes: left contract tree, centre raw JSON view, right inspector, bottom diagnostics.
## Reads contracts/instances/*.json directly from the repository.
## Phase 4B adds the dependency view: a pure, scene-free graph builder
## (build_dependency_graph), tree highlighting (direct dependencies vs dependents),
## inspector rows for both directions, an "Isolate" check button that restricts the
## tree to the selected contract and its direct dependencies, and unresolved-reference
## diagnostics (nothing silently dropped).
## No engine-crate binding in this increment (planned for a later phase).
##

const INSTANCES_REL := "contracts/instances"

## Direct dependencies of the selected contract; contracts that DEPEND ON the
## selection are tinted COLOR_DEPENDENT instead.
const COLOR_DEPENDENCY := Color(0.5, 0.72, 1.0)
const COLOR_DEPENDENT := Color(1.0, 0.74, 0.36)

@onready var contract_tree: Tree = $RootSplit/TopHSplit/ContractTree
@onready var contract_view: TextEdit = $RootSplit/TopHSplit/CentreHSplit/ContractView
@onready var inspector_rows: VBoxContainer = $RootSplit/TopHSplit/CentreHSplit/InspectorScroll/InspectorRows
@onready var diagnostics: RichTextLabel = $RootSplit/Diagnostics

var _first_leaf: TreeItem = null

# --- Phase 4B state ---
var _parsed_records: Array[Dictionary] = []
var _records_by_id: Dictionary = {}       # contract_id -> record ({"data", "file", ...})
var _graph_result: Dictionary = {}        # build_dependency_graph output
var _graph_deps: Dictionary = {}          # contract_id -> Array[String] referenced target ids
var _graph_dependents: Dictionary = {}    # contract_id -> Array[String] ids that reference it
var _items_by_id: Dictionary = {}         # contract_id -> TreeItem (leaf)
var _all_leaf_items: Array[TreeItem] = []
var _selected_record: Dictionary = {}
var _isolated := false
var _isolate_seed_id := ""
var _isolate_check: CheckButton = null
var _tree_pane: VBoxContainer = null


func _ready() -> void:
	contract_tree.item_selected.connect(_on_tree_item_selected)
	_install_isolate_check()
	_load_and_populate()


# ---------- Phase 4B: dependency graph (pure functions, no scene access) ----------

## Build the contract dependency graph from parsed contract records.
## contracts: Dictionary mapping contract_id -> record; each record is either the
## parsed instance JSON itself or the editor record shape {"data": <json>, "file": <name>}.
## References are read from each record's "dependencies" array; each entry names its
## target via "target_contract_id" (a bare string entry or a "contract_id" key is also
## honoured). Nothing is silently dropped: entries whose target is not a known contract
## id, or that carry no usable reference field, are returned in "unresolved".
## Returns:
##   contracts  : int - number of input contracts
##   deps       : contract_id -> Array[String] every referenced target id (resolved or not)
##   dependents : contract_id -> Array[String] known contracts whose deps reference it
##   edges      : int - total dependency references found (one per dependencies[] entry)
##   unresolved : Array[Dictionary] {from, target, file} - unresolvable references
static func build_dependency_graph(contracts: Dictionary) -> Dictionary:
	var deps: Dictionary = {}
	var dependents: Dictionary = {}
	var unresolved: Array = []
	var edges := 0
	for id in contracts.keys():
		var init_key := str(id)
		deps[init_key] = []
		dependents[init_key] = []
	for id in contracts.keys():
		var key := str(id)
		var rec: Variant = contracts[id]
		var data := _record_data(rec)
		var file_name := _record_file(rec)
		for e in _dep_entries(data):
			edges += 1
			var target := str(e["target"])
			if bool(e["ok"]):
				if not deps[key].has(target):
					deps[key].append(target)
				if contracts.has(target):
					if key != target and not dependents[target].has(key):
						dependents[target].append(key)
				else:
					unresolved.append({"from": key, "target": target, "file": file_name})
			else:
				unresolved.append({"from": key, "target": "(no reference field)", "file": file_name})
	return {
		"contracts": contracts.size(),
		"deps": deps,
		"dependents": dependents,
		"edges": edges,
		"unresolved": unresolved,
	}


static func _record_data(rec: Variant) -> Dictionary:
	if rec is Dictionary:
		if rec.has("data") and rec["data"] is Dictionary:
			return rec["data"]
		return rec
	return {}


static func _record_file(rec: Variant) -> String:
	if rec is Dictionary and rec.has("file"):
		return str(rec["file"])
	return "-"


## Extract one {"target", "ok"} pair per dependencies[] entry of an instance document.
## "ok" is false for entries that carry no usable reference field (reported, not dropped).
static func _dep_entries(data: Dictionary) -> Array:
	var out: Array = []
	if not data.has("dependencies") or not (data["dependencies"] is Array):
		return out
	for entry in data["dependencies"]:
		var target := ""
		var ok := false
		if entry is String:
			target = entry
			ok = not entry.is_empty()
		elif entry is Dictionary:
			if entry.has("target_contract_id"):
				target = str(entry["target_contract_id"])
			elif entry.has("contract_id"):
				target = str(entry["contract_id"])
			ok = not target.is_empty()
		out.append({"target": target, "ok": ok})
	return out


# ---------- Isolate check button (added in code, layout stays valid) ----------

## Wrap the tree in a VBox inside its split cell: an "Isolate" CheckButton header
## above the tree. No .tscn edit needed; the split keeps the same child index.
func _install_isolate_check() -> void:
	var parent := contract_tree.get_parent()
	if parent == null:
		return
	_tree_pane = VBoxContainer.new()
	_tree_pane.name = "ContractTreePane"
	var idx := contract_tree.get_index()
	parent.remove_child(contract_tree)
	parent.add_child(_tree_pane)
	parent.move_child(_tree_pane, idx)
	_isolate_check = CheckButton.new()
	_isolate_check.text = "Isolate"
	_isolate_check.tooltip_text = "Show only the selected contract and its direct dependencies."
	_isolate_check.toggled.connect(_on_isolate_toggled)
	_tree_pane.add_child(_isolate_check)
	contract_tree.size_flags_horizontal = Control.SIZE_EXPAND_FILL
	contract_tree.size_flags_vertical = Control.SIZE_EXPAND_FILL
	_tree_pane.size_flags_horizontal = Control.SIZE_EXPAND_FILL
	_tree_pane.size_flags_vertical = Control.SIZE_EXPAND_FILL
	_tree_pane.add_child(contract_tree)


func _on_isolate_toggled(pressed: bool) -> void:
	_isolated = pressed
	_rebuild_tree()


# ---------- Loading ----------

func _load_and_populate() -> void:
	var base := ProjectSettings.globalize_path("res://..").simplify_path()
	var dir_path := base.path_join(INSTANCES_REL)
	var found: Array[String] = []
	var parsed: Array[Dictionary] = []
	var errors: Array[String] = []

	var dir := DirAccess.open(dir_path)
	if dir == null:
		var msg := "cannot open %s (errno %d)" % [dir_path, DirAccess.get_open_error()]
		errors.append(msg)
		print("[EIC] ERROR ", msg)
	else:
		dir.list_dir_begin()
		var entry := dir.get_next()
		while entry != "":
			if not dir.current_is_dir() and entry.get_extension().to_lower() == "json":
				found.append(entry)
			entry = dir.get_next()
		dir.list_dir_end()
		found.sort()

		for file_name in found:
			var full_path := dir_path.path_join(file_name)
			var text := FileAccess.get_file_as_string(full_path)
			var open_err := FileAccess.get_open_error()
			if text.is_empty() and open_err != OK:
				errors.append("%s: unreadable (errno %d)" % [file_name, open_err])
				continue
			var json := JSON.new()
			var parse_err := json.parse(text)
			if parse_err != OK:
				errors.append("%s: JSON error at line %d: %s" % [file_name, json.get_error_line(), json.get_error_message()])
				continue
			var data: Variant = json.get_data()
			if not (data is Dictionary):
				errors.append("%s: top-level JSON value is not an object" % file_name)
				continue
			var rec := _make_record(file_name, full_path, data)
			parsed.append(rec)
			print("[EIC] parsed %s -> %s (%s)" % [file_name, rec["contract_id"], rec["contract_type"]])

	_parsed_records = parsed
	_records_by_id.clear()
	for rec in parsed:
		_records_by_id[str(rec["contract_id"])] = rec
	_graph_result = build_dependency_graph(_records_by_id)
	_graph_deps = _graph_result["deps"]
	_graph_dependents = _graph_result["dependents"]

	_rebuild_tree()
	_write_diagnostics(dir_path, found, parsed, errors, _graph_result)
	if _first_leaf != null:
		_first_leaf.select(0)
	if not parsed.is_empty():
		_select_record(parsed[0])


func _make_record(file_name: String, full_path: String, data: Dictionary) -> Dictionary:
	return {
		"file": file_name,
		"path": full_path,
		"data": data,
		"contract_id": str(data.get("contract_id", file_name.get_basename())),
		"contract_type": str(data.get("contract_type", "unknown")),
		"version": _value_str(data.get("version")),
		"owner": _value_str(data.get("owner")),
		"status": _status_str(data),
	}


func _value_str(v: Variant) -> String:
	if v == null:
		return "-"
	if v is Dictionary:
		if v.has("name"):
			return str(v["name"])
		if v.has("id"):
			return str(v["id"])
		return JSON.stringify(v, "", false)
	if v is Array:
		var parts: Array[String] = []
		for item in v:
			parts.append(str(item))
		return ", ".join(parts)
	return str(v)


## The instance files carry status as lifecycle.current_state (no top-level "status" key);
## fall back to it so the inspector shows real state instead of a blank.
func _status_str(data: Dictionary) -> String:
	if data.has("status"):
		return _value_str(data["status"])
	if data.has("lifecycle") and data["lifecycle"] is Dictionary:
		return _value_str(data["lifecycle"].get("current_state"))
	return "-"


# ---------- Tree population, isolation, highlighting ----------

func _populate_tree(records: Array[Dictionary]) -> void:
	contract_tree.clear()
	_first_leaf = null
	_items_by_id.clear()
	_all_leaf_items.clear()
	var root := contract_tree.create_item()
	root.set_text(0, "SYSTEM_ROOT")
	var by_type := {}
	for rec in records:
		var t := str(rec["contract_type"])
		if not by_type.has(t):
			by_type[t] = []
		var bucket: Array = by_type[t]
		bucket.append(rec)
	var types: Array = by_type.keys()
	types.sort()
	for t in types:
		var list: Array = by_type[t]
		list.sort_custom(func(a, b): return str(a["contract_id"]) < str(b["contract_id"]))
		var type_item := contract_tree.create_item(root)
		type_item.set_text(0, "%s (%d)" % [t, list.size()])
		for rec in list:
			var leaf := contract_tree.create_item(type_item)
			leaf.set_text(0, str(rec["contract_id"]))
			leaf.set_metadata(0, rec)
			_items_by_id[str(rec["contract_id"])] = leaf
			_all_leaf_items.append(leaf)
			if _first_leaf == null:
				_first_leaf = leaf


## Rebuild the tree for the current mode: full list, or (isolated) only the selected
## contract plus its direct dependencies. Others are hidden, never deleted.
func _rebuild_tree() -> void:
	var recs: Array[Dictionary] = _parsed_records
	if _isolated:
		recs = _isolated_record_set()
	_populate_tree(recs)
	if _isolated and _selected_record.is_empty():
		var hint := contract_tree.create_item(contract_tree.get_root())
		hint.set_text(0, "(select a contract - nothing to isolate)")
	_hint_selection_or_highlight()


## The isolation set: the selected record first, then its direct dependencies that
## exist among the parsed contracts (unresolvable targets have no record to show).
func _isolated_record_set() -> Array[Dictionary]:
	var out: Array[Dictionary] = []
	if _selected_record.is_empty():
		_isolate_seed_id = ""
		return out
	var sel_id := str(_selected_record["contract_id"])
	_isolate_seed_id = sel_id
	out.append(_selected_record)
	var included: Array[String] = [sel_id]
	var dep_ids: Array = _graph_deps.get(sel_id, [])
	for dep_id in dep_ids:
		var dep_key := str(dep_id)
		if dep_key == sel_id or included.has(dep_key) or not _records_by_id.has(dep_key):
			continue
		included.append(dep_key)
		out.append(_records_by_id[dep_key])
	return out


func _hint_selection_or_highlight() -> void:
	var sel_id := str(_selected_record.get("contract_id", ""))
	if not sel_id.is_empty() and _items_by_id.has(sel_id):
		(_items_by_id[sel_id] as TreeItem).select(0)
	else:
		_apply_highlights()


func _apply_highlights() -> void:
	_clear_highlights()
	var sel_id := str(_selected_record.get("contract_id", ""))
	if sel_id.is_empty():
		return
	var dep_ids: Array = _graph_deps.get(sel_id, [])
	for dep_id in dep_ids:
		var dep_key := str(dep_id)
		if _items_by_id.has(dep_key):
			(_items_by_id[dep_key] as TreeItem).set_custom_color(0, COLOR_DEPENDENCY)
	var dependent_ids: Array = _graph_dependents.get(sel_id, [])
	for dependent_id in dependent_ids:
		var dependent_key := str(dependent_id)
		if _items_by_id.has(dependent_key):
			(_items_by_id[dependent_key] as TreeItem).set_custom_color(0, COLOR_DEPENDENT)


func _clear_highlights() -> void:
	for item in _all_leaf_items:
		if is_instance_valid(item):
			item.clear_custom_color(0)


func _on_tree_item_selected() -> void:
	var item := contract_tree.get_selected()
	if item == null:
		return
	var rec: Variant = item.get_metadata(0)
	if rec is Dictionary:
		_select_record(rec)


func _select_record(rec: Dictionary) -> void:
	_selected_record = rec
	contract_view.text = JSON.stringify(rec["data"], "  ", false)
	_fill_inspector(rec)
	# While isolated, a new selection re-seeds the isolated view around that contract.
	if _isolated and str(rec["contract_id"]) != _isolate_seed_id:
		_rebuild_tree()
	else:
		_apply_highlights()


# ---------- Inspector ----------

func _fill_inspector(rec: Dictionary) -> void:
	_clear_children(inspector_rows)
	var data: Dictionary = rec["data"]
	var sel_id := str(rec["contract_id"])
	_add_row("contract_id", str(rec["contract_id"]))
	_add_row("contract_type", str(rec["contract_type"]))
	_add_row("version", str(rec["version"]))
	_add_row("owner", str(rec["owner"]))
	_add_row("status", str(rec["status"]))
	_add_row("definitions", str(_count_of(data, "definitions")))
	_add_row("obligations", str(_count_of(data, "obligations")))
	_add_row("permissions", str(_count_of(data, "permissions")))
	_add_row("prohibitions", str(_count_of(data, "prohibitions")))

	# Phase 4B rows: resolved dependencies of the selection, and who references it.
	var dep_ids: Array = _graph_deps.get(sel_id, [])
	var resolved: Array[String] = []
	var unresolved_count := 0
	for dep_id in dep_ids:
		var dep_key := str(dep_id)
		if _records_by_id.has(dep_key):
			resolved.append(dep_key)
		else:
			unresolved_count += 1
	var dep_text := ", ".join(resolved) if not resolved.is_empty() else "(none)"
	if unresolved_count > 0:
		dep_text += "  [%d unresolved - see diagnostics]" % unresolved_count
	_add_row("dependencies (%d)" % resolved.size(), dep_text)

	var dependent_ids: Array = _graph_dependents.get(sel_id, [])
	var dependent_text := ", ".join(dependent_ids) if not dependent_ids.is_empty() else "(none)"
	_add_row("dependents (%d)" % dependent_ids.size(), dependent_text)

	_add_row("source file", str(rec["file"]))


func _count_of(data: Dictionary, key: String) -> int:
	if not data.has(key):
		return 0
	var v: Variant = data[key]
	if v is Array or v is Dictionary:
		return v.size()
	return 1


func _add_row(label_text: String, value_text: String) -> void:
	var row := HBoxContainer.new()
	var key := Label.new()
	key.text = label_text
	key.custom_minimum_size = Vector2(120, 0)
	var val := Label.new()
	val.text = value_text
	val.size_flags_horizontal = Control.SIZE_EXPAND_FILL
	val.autowrap_mode = TextServer.AUTOWRAP_WORD_SMART
	row.add_child(key)
	row.add_child(val)
	inspector_rows.add_child(row)


func _clear_children(node: Node) -> void:
	for child in node.get_children():
		child.queue_free()


# ---------- Diagnostics ----------

func _write_diagnostics(dir_path: String, found: Array[String], parsed: Array[Dictionary], errors: Array[String], graph: Dictionary) -> void:
	var type_counts := {}
	for rec in parsed:
		var t := str(rec["contract_type"])
		type_counts[t] = int(type_counts.get(t, 0)) + 1
	var keys: Array = type_counts.keys()
	keys.sort()
	var type_bits: Array[String] = []
	for t in keys:
		type_bits.append("%s=%d" % [t, type_counts[t]])

	var unresolved: Array = graph.get("unresolved", [])
	var graph_line := "graph: %d contracts, %d dependency edges, %d unresolved references" % [
		int(graph.get("contracts", parsed.size())), int(graph.get("edges", 0)), unresolved.size()]

	var lines: Array[String] = [
		"[b]Diagnostics[/b]",
		"instances dir: %s" % dir_path,
		"files found: %d" % found.size(),
		"files parsed: %d" % parsed.size(),
		"parse errors: %d" % errors.size(),
	]
	for e in errors:
		lines.append("[color=#c0392b]ERROR %s[/color]" % e)
	lines.append(graph_line)
	for u in unresolved:
		lines.append("[color=#b9770e]UNRESOLVED %s -> %s (file %s)[/color]" % [u["from"], u["target"], u["file"]])
	if type_bits.is_empty():
		lines.append("counts by contract_type: (none)")
	else:
		lines.append("counts by contract_type: %s" % ", ".join(type_bits))
	diagnostics.text = "\n".join(lines)

	print("[EIC] Load summary: found=%d parsed=%d errors=%d types: %s" % [
		found.size(), parsed.size(), errors.size(), ", ".join(type_bits)])
	print("[EIC] %s" % graph_line)
	for e in errors:
		print("[EIC] Load error: ", e)
	for u in unresolved:
		print("[EIC] Unresolved dependency: %s -> %s (file %s)" % [u["from"], u["target"], u["file"]])
