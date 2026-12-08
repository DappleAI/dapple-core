//! Checks that the security policy holds both when a script is validated and, for a script
//! that was not validated, when it runs.

use super::*;
use std::path::Path;

/// Scripts that each try to start `TOUCH`, which creates the file `MARKER`.
const START_A_PROGRAM: &[&str] = &[
    "^TOUCH MARKER",
    "let c = 'TOUCH'; ^$c MARKER",
    "run-external 'TOUCH' 'MARKER'",
    "%run-external 'TOUCH' 'MARKER'",
    "%('run-external') 'TOUCH' 'MARKER'",
    "let c = 'run-external'; %$c 'TOUCH' 'MARKER'",
    "run-internal 'run-external' 'TOUCH' 'MARKER'",
    "%('run-internal') 'run-external' 'TOUCH' 'MARKER'",
    "alias t = run-external 'TOUCH'; t 'MARKER'",
    "alias t = ^TOUCH; t 'MARKER'",
    "extern 'TOUCH' [...args]; TOUCH MARKER",
    "module m { export extern 'TOUCH' [...args] }; use m *; TOUCH MARKER",
    "module m { export def f [] { ^TOUCH MARKER } }; use m f; f",
    "def f [] { ^TOUCH MARKER }; f",
    "if false { 1 } else { ^TOUCH MARKER }",
    "if false { 1 } else if true { ^TOUCH MARKER }",
    "try { error make {msg: x} } catch { ^TOUCH MARKER }",
    "try { 1 } finally { ^TOUCH MARKER | ignore }",
    "match 1 { $x if ((^TOUCH MARKER | length) == 0) => 1, _ => 2 }",
    "match 1 { 1 => { ^TOUCH MARKER } }",
    "0..(^TOUCH MARKER | length)",
    "(^TOUCH MARKER | length)..2",
    "0..(^TOUCH MARKER | length)..2",
    "-(^TOUCH MARKER | length)",
    "do {\n@example 'x' { 1 }\ndef f [] { ^TOUCH MARKER }\nf\n}",
    "'x' o> (^TOUCH MARKER | default '/dev/null')",
    "[1] | each {|x| ^TOUCH MARKER }",
    "[1] | where (^TOUCH MARKER | is-empty)",
    "echo ...(^TOUCH MARKER | lines)",
    "[1] | first --strict=(^TOUCH MARKER | is-empty)",
    "{a: (^TOUCH MARKER)}",
    "[[a]; [(^TOUCH MARKER)]]",
    "$\"(^TOUCH MARKER)\"",
    "job spawn { ^TOUCH MARKER }; sleep 200ms",
];

fn fill_in(script: &str, marker: &Path) -> String {
    script
        .replace("TOUCH", "/usr/bin/touch")
        .replace("MARKER", &marker.to_string_lossy())
}

fn as_task(script: &str) -> String {
    format!("let r = (\n{script}\n); {{ payload: $r, signals: {{}} }}")
}

/// Parse and run a script without validating it, to test what holds at run time alone.
/// Returns why it stopped, if it did.
fn run_unvalidated(engine: &mut StepEngine, script: &str) -> Result<(), String> {
    let mut working_set = StateWorkingSet::new(&engine.engine_state);
    let block = parse(&mut working_set, None, script.as_bytes(), false);
    if let Some(e) = working_set.parse_errors.first() {
        return Err(format!("parse: {e}"));
    }
    engine
        .engine_state
        .merge_delta(working_set.render())
        .unwrap();
    engine
        .execute_block(&block, &serde_json::json!({}), None)
        .map(|_| ())
        .map_err(|e| format!("run: {e}"))
}

fn unrestricted_engine() -> StepEngine {
    StepEngine {
        engine_state: nu_command::add_shell_command_context(create_default_context()),
        error_cache: HashMap::new(),
        security_policy: SecurityPolicy::default(),
    }
}

fn both_policies() -> [SecurityPolicy; 2] {
    [
        SecurityPolicy::new_permissive(),
        SecurityPolicy::new_with_standard_allowlist(),
    ]
}

/// Without the policy, every script does start the program, so the tests below are not
/// passing because of a mistake in a script.
#[test]
fn the_scripts_work_on_an_unrestricted_engine() {
    let dir = tempfile::tempdir().unwrap();
    for (i, script) in START_A_PROGRAM.iter().enumerate() {
        let marker = dir.path().join(format!("marker{i}"));
        let task = as_task(&fill_in(script, &marker));
        let outcome = run_unvalidated(&mut unrestricted_engine(), &task);
        assert!(marker.exists(), "{script}: {outcome:?}");
    }
}

#[test]
fn validation_rejects_every_way_to_start_a_program() {
    let dir = tempfile::tempdir().unwrap();
    for policy in both_policies() {
        for (i, script) in START_A_PROGRAM.iter().enumerate() {
            let marker = dir.path().join(format!("marker{i}"));
            let task = as_task(&fill_in(script, &marker));
            let mut engine = StepEngine::with_policy(policy.clone());
            let result = engine.execute_script(&task, &serde_json::json!({}), None);
            assert!(result.is_err(), "ran to completion: {script}");
            assert!(!marker.exists(), "started a program: {script}");
        }
    }
}

#[test]
fn no_program_starts_when_validation_is_skipped() {
    let dir = tempfile::tempdir().unwrap();
    for policy in both_policies() {
        for (i, script) in START_A_PROGRAM.iter().enumerate() {
            let marker = dir.path().join(format!("marker{i}"));
            let task = as_task(&fill_in(script, &marker));
            let _ = run_unvalidated(&mut StepEngine::with_policy(policy.clone()), &task);
            assert!(!marker.exists(), "started a program: {script}");
        }
    }
}

/// Scripts that each run or load the code in `FILE`.
const LOAD_A_FILE: &[&str] = &[
    "source FILE; f",
    "source-env FILE",
    "use FILE f; f",
    "use FILE *; f",
    "overlay use FILE; f",
    "module FILE",
    "module m { export use FILE * }",
    "module m { export module FILE }",
    "run FILE",
    "nu-check FILE",
    "%('nu-check') FILE",
];

#[test]
fn code_in_files_is_never_loaded() {
    let dir = tempfile::tempdir().unwrap();
    let marker = dir.path().join("marker");
    let file = dir.path().join("code.nu");
    let code = fill_in(
        "export def f [] { ^TOUCH MARKER }\ndef main [] { f }",
        &marker,
    );
    std::fs::write(&file, code).unwrap();

    for policy in both_policies() {
        for script in LOAD_A_FILE {
            let task = as_task(&script.replace("FILE", &file.to_string_lossy()));
            let mut engine = StepEngine::with_policy(policy.clone());
            let result = engine.execute_script(&task, &serde_json::json!({}), None);
            assert!(result.is_err(), "loaded the file: {script}");
            let mut engine = StepEngine::with_policy(policy.clone());
            let outcome = run_unvalidated(&mut engine, &task);
            assert!(outcome.is_err(), "loaded the file: {script}");
            assert!(!marker.exists(), "started a program: {script}");
        }
    }
}

/// The parser opens the files that `source` and similar name, so rejecting the parsed
/// script would be too late to keep it from reading them.
#[test]
fn the_parser_does_not_open_files() {
    let dir = tempfile::tempdir().unwrap();
    let file = dir.path().join("a.nu");
    for script in LOAD_A_FILE {
        let task = as_task(&script.replace("FILE", &file.to_string_lossy()));
        let engine = StepEngine::new();
        let _ = std::fs::remove_file(&file);
        let missing = format!("{:?}", engine.validate_script(&task));
        std::fs::write(&file, "let x = ) }").unwrap();
        let broken = format!("{:?}", engine.validate_script(&task));
        assert_eq!(missing, broken, "{script}");
    }
}

#[test]
fn the_error_names_the_blocked_command() {
    for name in ["source", "use", "module"] {
        let error = StepEngine::new()
            .validate_script(&format!("{name} a.nu"))
            .unwrap_err();
        assert!(
            matches!(&error, NuError::Security(SecurityError::DisallowedCommand(n)) if n == name),
            "{name}: {error:?}"
        );
    }
}

#[test]
fn blocked_commands_cannot_be_reached_by_any_name_lookup() {
    for policy in both_policies() {
        let engine = StepEngine::with_policy(policy);
        for name in security::BLOCKED_COMMANDS {
            assert!(
                engine
                    .engine_state
                    .find_decl(name.as_bytes(), &[])
                    .is_none(),
                "`{name}` is visible"
            );
            let id = nu_engine::find_builtin_decl(&engine.engine_state, name)
                .unwrap_or_else(|| panic!("`{name}` has no replacement"));
            assert_eq!(
                engine.engine_state.get_decl(id).description(),
                "Not available in task scripts.",
                "`{name}`"
            );
        }
    }
}

/// A nushell upgrade that renames one of these would silently lift the block.
#[test]
fn blocked_commands_exist_in_nushell() {
    let engine = unrestricted_engine();
    for name in security::BLOCKED_COMMANDS {
        assert!(
            engine
                .engine_state
                .find_decl(name.as_bytes(), &[])
                .is_some(),
            "nushell has no `{name}`"
        );
    }
}

#[test]
fn the_allowlist_is_enforced() {
    let allowlist = || StepEngine::with_policy(SecurityPolicy::new_with_standard_allowlist());
    for script in [
        "ls",
        "%ls",
        "%('ls')",
        "[1] | each {|x| ls }",
        "alias l = ls; l",
        "def f [] { ls }; f",
    ] {
        let task = as_task(script);
        assert!(allowlist().validate_script(&task).is_err(), "{script}");
        assert!(
            run_unvalidated(&mut allowlist(), &task).is_err(),
            "{script}"
        );
        StepEngine::with_policy(SecurityPolicy::new_permissive())
            .validate_script(&task)
            .unwrap();
    }

    let output = allowlist()
        .execute_script(
            "def double [x] { $x * 2 }; { payload: ([1 2] | each {|x| double $x }), signals: {} }",
            &serde_json::json!({}),
            None,
        )
        .expect("a script may define and call its own commands");
    assert_eq!(output.payload, serde_json::json!([2, 4]));
}

/// Every nushell block in the guides this repository ships still passes.
#[test]
fn shipped_guides_validate() {
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
    let engine = StepEngine::new();
    let mut checked = 0;
    for guide in [
        "examples/guides/hello-dapple/hello.md",
        "examples/guides/tagline-studio/tagline.md",
        "examples/guides/trip-budget/budget.md",
        "crates/dapple-prompt-external-api/assets/guides/stub-flow/introduction.md",
        "crates/dapple-parser/tests/fixtures/crosstalk/crosstalk.md",
        "crates/dapple-parser/tests/fixtures/simple-guide/intro.md",
        "crates/dapple-parser/tests/fixtures/vod-recap/vod-recap.md",
    ] {
        let text = std::fs::read_to_string(root.join(guide)).unwrap();
        let mut lines = text.lines();
        while let Some(line) = lines.next() {
            if line.trim_start().starts_with(":::nushell") {
                let script: Vec<&str> = lines.by_ref().take_while(|l| l.trim() != ":::").collect();
                if let Err(e) = engine.validate_script(&script.join("\n")) {
                    panic!("{guide}: {e}");
                }
                checked += 1;
            }
        }
    }
    assert!(checked >= 9, "only found {checked} scripts");
}

/// Scripts that each read or change something outside the script. `DIR` holds a file `a`.
const REACH_OUTSIDE: &[&str] = &[
    "open --raw DIR/a",
    "%open --raw DIR/a",
    "%('open') --raw DIR/a",
    "let c = 'open'; %$c --raw DIR/a",
    "ls DIR",
    "glob DIR/*",
    "'DIR/a' | path exists",
    "rm DIR/a",
    "mv DIR/a DIR/new",
    "cp DIR/a DIR/new",
    "mkdir DIR/new",
    "touch DIR/new",
    "'x' | save DIR/new",
    "'x' o> DIR/new",
    "'x' o>> DIR/new",
    "'x' e> DIR/new",
    "'x' o+e> DIR/new",
    "[1] | each {|x| 'x' o> DIR/new }",
    "[[a]; [1]] | into sqlite DIR/new",
    "stor open",
    "http get http://127.0.0.1:1",
    "port",
    "ps",
    "sys host",
    "whoami",
    "job spawn { 1 }",
];

#[test]
fn the_default_policy_keeps_scripts_to_values() {
    let dir = tempfile::tempdir().unwrap();
    std::fs::write(dir.path().join("a"), "x").unwrap();
    for script in REACH_OUTSIDE {
        let task = as_task(&script.replace("DIR", &dir.path().to_string_lossy()));
        assert!(
            StepEngine::new().validate_script(&task).is_err(),
            "{script}"
        );
        let result = StepEngine::new().execute_script(&task, &serde_json::json!({}), None);
        assert!(result.is_err(), "{script}");
        // Redirection is syntax, so only validation can stop it.
        if !script.contains("> DIR") {
            let outcome = run_unvalidated(&mut StepEngine::new(), &task);
            assert!(outcome.is_err(), "{script}");
        }
        let files: Vec<_> = std::fs::read_dir(dir.path())
            .unwrap()
            .map(|f| f.unwrap().file_name())
            .collect();
        assert_eq!(files, ["a"], "{script}");
    }
}

/// Dapple commands take the address of their service from `$env.DAPPLE_METADATA`.
#[test]
fn a_script_cannot_change_the_environment() {
    for change in [
        "$env.DAPPLE_METADATA = {}",
        "$env.DAPPLE_METADATA.conduit_url = 'x'",
        "$env.dapple_metadata = {}",
        "$env.\"DAPPLE_METADATA\" = {}",
        "$env.A ++= 'x'",
        "do --env { $env.DAPPLE_METADATA = {} }",
        "def --env f [] { $env.DAPPLE_METADATA = {} }; f",
        "if true { $env.DAPPLE_METADATA = {} }",
        "load-env { DAPPLE_METADATA: {} }",
        "with-env { DAPPLE_METADATA: {} } { 1 }",
        "hide-env DAPPLE_METADATA",
        "export-env { $env.DAPPLE_METADATA = {} }",
    ] {
        let script = format!("{change}\n{{ payload: 1, signals: {{}} }}");
        let result = StepEngine::new().validate_script(&script);
        assert!(
            matches!(result, Err(NuError::Security(_))),
            "{change}: {result:?}"
        );
    }

    // Other ways to write it either fail or leave the value alone.
    let metadata = serde_json::json!({ "conduit_url": "real" });
    for script in [
        "DAPPLE_METADATA=x do { $env.DAPPLE_METADATA }",
        "mut env = { DAPPLE_METADATA: 1 }; $env.DAPPLE_METADATA",
        "for env in [{ DAPPLE_METADATA: 1 }] { }; $env.DAPPLE_METADATA",
        "mut e = $env; $e.DAPPLE_METADATA = 1; $env.DAPPLE_METADATA",
    ] {
        let script = format!("let r = (do {{ {script} }}); {{ payload: $r, signals: {{}} }}");
        let result =
            StepEngine::new().execute_script(&script, &serde_json::json!({}), Some(&metadata));
        if let Ok(output) = result {
            assert_eq!(output.payload, metadata, "{script}");
        }
    }
}

/// An author who uses a nushell command that is not available is told so, not that they
/// called an external program.
#[test]
fn the_error_names_the_unavailable_command() {
    for (script, name) in [
        ("open a", "open"),
        ("[1] | each {|x| open a }", "open"),
        ("http get http://127.0.0.1:1", "http get"),
        ("job spawn { 1 }", "job spawn"),
    ] {
        let error = StepEngine::new().validate_script(script).unwrap_err();
        assert!(
            matches!(&error, NuError::Security(SecurityError::DisallowedCommand(n)) if n == name),
            "{script}: {error:?}"
        );
    }
    let error = StepEngine::new().validate_script("^ls").unwrap_err();
    assert!(
        matches!(
            &error,
            NuError::Security(SecurityError::ExternalCommandNotAllowed { .. })
        ),
        "{error:?}"
    );
}

#[test]
fn the_standard_list_has_every_dapple_command_and_no_unknown_ones() {
    let mut engine = unrestricted_engine();
    let nushell = engine.engine_state.num_decls();
    crate::commands::register_dapple_commands(&mut engine.engine_state);
    let names: Vec<String> = (0..engine.engine_state.num_decls())
        .map(|id| {
            let id = nu_protocol::DeclId::new(id);
            engine.engine_state.get_decl(id).name().to_string()
        })
        .collect();
    for name in &names[nushell..] {
        assert!(
            security::STANDARD_COMMANDS.contains(&name.as_str()),
            "`{name}` is not on the list"
        );
    }
    for name in security::STANDARD_COMMANDS {
        assert!(names.iter().any(|n| n == name), "there is no `{name}`");
    }
}
