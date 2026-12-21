extends SceneTree
##
## EIC Phase 4B - headless self-test for the contract dependency graph.
## Duplicates the minimal parse logic of editor/main.gd (the main scene is NOT
## instanced and nothing is rendered) and reuses the production graph builder
## build_dependency_graph() by loading res://main.gd as a script only.
## Asserts:
##   (a) all 8 instance files parse as JSON objects,
##   (b) the graph contains the edge memory-loop-gate-accepted -> engine-operations-v1,
##   (c) building the graph twice yields an identical result (determinism).
## Run: godot --headless --path <editor> --script res://selftest.gd
##

const EXPECTED_INSTANCES := 8
const EDGE_FROM := "memory-loop-gate-accepted"
const EDGE_TO := "engine-operations-v1"


func _initialize() -> void:
	var failures: Array[String] = []
	var base := ProjectSettings.globalize_path("res://..").simplify_path()
	var dir_path := base.path_join("contracts/instances")
	var found: Array[String] = []
	var contracts: Dictionary = {}
	var parse_errors: Array[String] = []
	var parsed_files := 0

	var dir := DirAccess.open(dir_path)
	if dir == null:
		parse_errors.append("cannot open %s (errno %d)" % [dir_path, DirAccess.get_open_error()])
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
			var text := FileAccess.get_file_as_string(dir_path.path_join(file_name))
			var open_err := FileAccess.get_open_error()
			if text.is_empty() and open_err != OK:
				parse_errors.append("%s: unreadable (errno %d)" % [file_name, open_err])
				continue
			var json := JSON.new()
			if json.parse(text) != OK:
				parse_errors.append("%s: JSON error at line %d: %s" % [file_name, json.get_error_line(), json.get_error_message()])
				continue
			var data: Variant = json.get_data()
			if not (data is Dictionary):
				parse_errors.append("%s: top-level JSON value is not an object" % file_name)
				continue
			parsed_files += 1
			var id := str(data.get("contract_id", file_name.get_basename()))
			if contracts.has(id):
				print("[selftest] WARNING duplicate contract_id %s (from %s); keeping first" % [id, file_name])
				continue
			contracts[id] = data

	print("[selftest] instances dir: %s" % dir_path)
	print("[selftest] found=%d parsed_files=%d unique_contracts=%d parse_errors=%d" % [
		found.size(), parsed_files, contracts.size(), parse_errors.size()])
	for e in parse_errors:
		failures.append(e)
	if parsed_files != EXPECTED_INSTANCES:
		failures.append("expected %d instances to parse, got %d" % [EXPECTED_INSTANCES, parsed_files])

	var graph: Dictionary = {}
	var graph_again: Dictionary = {}
	var main_script: Variant = load("res://main.gd")
	if main_script is GDScript:
		graph = main_script.build_dependency_graph(contracts)
		graph_again = main_script.build_dependency_graph(contracts)
	else:
		failures.append("cannot load res://main.gd as a script (got %s)" % type_string(typeof(main_script)))

	if failures.is_empty():
		var deps_map: Dictionary = graph.get("deps", {})
		if not deps_map.has(EDGE_FROM):
			failures.append("graph has no deps entry for %s" % EDGE_FROM)
		elif not deps_map[EDGE_FROM].has(EDGE_TO):
			failures.append("edge %s -> %s missing (deps=%s)" % [EDGE_FROM, EDGE_TO, str(deps_map[EDGE_FROM])])
		if int(graph.get("contracts", -1)) != contracts.size():
			failures.append("graph contract count %d != %d parsed contracts" % [
				int(graph.get("contracts", -1)), contracts.size()])
		if JSON.stringify(graph, "", false) != JSON.stringify(graph_again, "", false):
			failures.append("build_dependency_graph is not deterministic: two builds differ")

	if failures.is_empty():
		for u in graph.get("unresolved", []):
			print("[selftest] unresolved reference: %s -> %s (file %s)" % [u["from"], u["target"], u["file"]])
		print("SELFTEST PASS instances=%d contracts=%d edges=%d unresolved=%d edge %s->%s=present determinism=ok" % [
			parsed_files,
			int(graph.get("contracts", 0)),
			int(graph.get("edges", 0)),
			(graph.get("unresolved", []) as Array).size(),
			EDGE_FROM,
			EDGE_TO,
		])
		quit(0)
	else:
		for f in failures:
			print("[selftest] failure: %s" % f)
		print("SELFTEST FAIL ", "; ".join(failures))
		quit(1)
