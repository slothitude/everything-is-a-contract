extends Control
##
## EIC Phase 4A - contract editor skeleton (us1-spec section 15, layout spec section 10.1).
## Four panes: left contract tree, centre raw JSON view, right inspector, bottom diagnostics.
## Reads contracts/instances/*.json directly from the repository.
## No engine-crate binding in this increment (planned for a later phase).
##

const INSTANCES_REL := "contracts/instances"

@onready var contract_tree: Tree = $RootSplit/TopHSplit/ContractTree
@onready var contract_view: TextEdit = $RootSplit/TopHSplit/CentreHSplit/ContractView
@onready var inspector_rows: VBoxContainer = $RootSplit/TopHSplit/CentreHSplit/InspectorScroll/InspectorRows
@onready var diagnostics: RichTextLabel = $RootSplit/Diagnostics

var _first_leaf: TreeItem = null


func _ready() -> void:
	contract_tree.item_selected.connect(_on_tree_item_selected)
	_load_and_populate()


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

	_populate_tree(parsed)
	_write_diagnostics(dir_path, found, parsed, errors)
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


func _populate_tree(records: Array[Dictionary]) -> void:
	contract_tree.clear()
	_first_leaf = null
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
			if _first_leaf == null:
				_first_leaf = leaf


func _on_tree_item_selected() -> void:
	var item := contract_tree.get_selected()
	if item == null:
		return
	var rec: Variant = item.get_metadata(0)
	if rec is Dictionary:
		_select_record(rec)


func _select_record(rec: Dictionary) -> void:
	contract_view.text = JSON.stringify(rec["data"], "  ", false)
	_fill_inspector(rec)


func _fill_inspector(rec: Dictionary) -> void:
	_clear_children(inspector_rows)
	var data: Dictionary = rec["data"]
	_add_row("contract_id", str(rec["contract_id"]))
	_add_row("contract_type", str(rec["contract_type"]))
	_add_row("version", str(rec["version"]))
	_add_row("owner", str(rec["owner"]))
	_add_row("status", str(rec["status"]))
	_add_row("definitions", str(_count_of(data, "definitions")))
	_add_row("obligations", str(_count_of(data, "obligations")))
	_add_row("permissions", str(_count_of(data, "permissions")))
	_add_row("prohibitions", str(_count_of(data, "prohibitions")))
	_add_row("dependencies", str(_count_of(data, "dependencies")))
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


func _write_diagnostics(dir_path: String, found: Array[String], parsed: Array[Dictionary], errors: Array[String]) -> void:
	var type_counts := {}
	for rec in parsed:
		var t := str(rec["contract_type"])
		type_counts[t] = int(type_counts.get(t, 0)) + 1
	var keys: Array = type_counts.keys()
	keys.sort()
	var type_bits: Array[String] = []
	for t in keys:
		type_bits.append("%s=%d" % [t, type_counts[t]])

	var lines: Array[String] = [
		"[b]Diagnostics[/b]",
		"instances dir: %s" % dir_path,
		"files found: %d" % found.size(),
		"files parsed: %d" % parsed.size(),
		"parse errors: %d" % errors.size(),
	]
	for e in errors:
		lines.append("[color=#c0392b]ERROR %s[/color]" % e)
	if type_bits.is_empty():
		lines.append("counts by contract_type: (none)")
	else:
		lines.append("counts by contract_type: %s" % ", ".join(type_bits))
	diagnostics.text = "\n".join(lines)

	print("[EIC] Load summary: found=%d parsed=%d errors=%d types: %s" % [
		found.size(), parsed.size(), errors.size(), ", ".join(type_bits)])
	for e in errors:
		print("[EIC] Load error: ", e)
