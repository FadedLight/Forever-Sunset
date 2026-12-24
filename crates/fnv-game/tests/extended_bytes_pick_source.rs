//! Which compiled units of a plugin run from their source text in `Mode::Auto`
//! (`source_compile::uses_extended`): every one whose bytes hold a statement or an
//! expression of the script extender's own byte forms (docs/spec-notes/ext-bytecode.md),
//! in a `Begin Function` block as in any other. A unit with nothing but the
//! `Begin Function` header runs from its bytes: the decoder reads that header by itself
//! since v0.10.2, and co-op's guest services count on it (`coop_guest_services`).
//!
//! Each unit's source assigns another number than its bytes do, so the program that runs
//! says which of the two it came from.
use crate::common::*;
use fnv_esm::{LoadOrder, Plugin, Schema};
use fnv_game::source_compile::{mode, Mode};
use fnv_game::GameData;
use fnv_script::ir::{Op, FUNCTION_BLOCK};
use fnv_script::{FunctionTable, Stmt, Token};
use fnv_sim::{FormId, RefTable};

const GAME_MODE: u16 = 0;
const FUNCTION: u16 = 0x000D;
/// The variables every unit declares: index, name, 1 = Integer / 0 = FloatOrRef.
const VARS: [(u32, &str, u8); 4] = [(1, "iA", 1), (2, "iB", 1), (3, "rItem", 0), (4, "rBox", 0)];
/// What the bytes set `iB` to, and what the source sets it to.
const FROM_BYTES: &str = "111";
const FROM_SOURCE: &str = "222";

/// A variable in an extended expression: `V`, type (1 number, 4 ref), u16 0, u16 index.
fn v(ty: u8, index: u16) -> Vec<u8> {
    [vec![b'V', ty, 0, 0], le16(index)].concat()
}

/// An argument block: the count, then each expression after a length that counts itself.
fn args(exprs: &[Vec<u8>]) -> Vec<u8> {
    let mut b = vec![exprs.len() as u8];
    for e in exprs {
        b.extend(le16(e.len() as u16 + 2));
        b.extend(e);
    }
    b
}

/// A loop's head: a jump size, then its expression as an argument block.
fn head(opcode: u16, e: Vec<u8>) -> Vec<u8> {
    st(opcode, &[0u32.to_le_bytes().to_vec(), args(&[e])].concat())
}

/// `let iA := 10`.
fn let_ten() -> Vec<u8> {
    st(0x1539, &args(&[[v(1, 1), vec![b'B', 10, 0x00]].concat()]))
}

/// Each form of the extender's: its name, its bytes and its source.
fn forms() -> Vec<(&'static str, Vec<u8>, &'static str)> {
    let eval = ex(&[xcall(0x153A, &args(&[[v(1, 1), v(1, 2), vec![0x01]].concat()]))]);
    let if_eval = [st(0x16, &[le16(1), le16(eval.len() as u16), eval].concat()), st(0x1E, &[]), st(0x19, &[])].concat();
    let number = ex(&[xcall(0x1585, &args(&[[vec![b'S'], le16(2), a("12")].concat()]))]);
    let embedded = script(&[(FUNCTION, Some(vec![0x01, 0x00, 0x00]), let_ten())]);
    let lambda = [vec![b'F'], (embedded.len() as u32).to_le_bytes().to_vec(), embedded].concat();
    vec![
        ("let", let_ten(), "let iA := 10"),
        ("if eval", if_eval, "if eval iA || iB\n  return\nendif"),
        ("while", [head(0x153B, [v(1, 1), vec![b'B', 5, 0x07]].concat()), st(0x153F, &[]), st(0x153C, &[])].concat(), "while iA < 5\n  break\nloop"),
        ("foreach", [head(0x153D, [v(4, 3), v(4, 4), vec![0x1A]].concat()), st(0x153E, &[]), st(0x153C, &[])].concat(), "foreach rItem <- rBox\n  continue\nloop"),
        ("a call as a statement", st(0x1546, &args(&[v(1, 1)])), "SetFunctionValue iA"),
        ("a call in a value", set(var(b's', 1), number), "set iA to ToNumber \"12\""),
        ("a lambda", st(0x1539, &args(&[[v(4, 3), lambda, vec![0x00]].concat()])), "let rItem := (begin function {}\n  let iA := 10\nend)"),
    ]
}

/// A `SCPT` with one block: `body` and then `set iB to` the bytes' number, compiled, and
/// `text` and then `set iB to` the source's number.
fn scpt(id: u32, function: bool, body: &[u8], text: &str) -> Vec<u8> {
    // `Begin Function {iA}`: one parameter, variable 1, a number; no further locals.
    let (event, params, begin) = if function { (FUNCTION, Some(vec![1, 1, 1, 0, 1, 0]), "Begin Function {iA}") } else { (GAME_MODE, None, "Begin GameMode") };
    let bytes = script(&[(event, params, [body.to_vec(), set(var(b's', 2), ex(&[a(FROM_BYTES)]))].concat())]);
    let name = format!("PickScript{id:X}");
    let mut subs = vec![sub(b"EDID", z(&name))];
    subs.extend(unit(0, &bytes, &VARS, &[]));
    subs.push(sub(b"SCTX", format!("scn {name}\nint iA\nint iB\nref rItem\nref rBox\n{begin}\n{text}\nset iB to {FROM_SOURCE}\nEnd\n").into_bytes()));
    record(b"SCPT", 0, id, &subs)
}

/// The number the unit's last statement sets `iB` to.
fn last_set(body: &[Stmt]) -> String {
    match body.last() {
        Some(Stmt::Set { expr, .. }) => match &expr.0[..] {
            [Token::Num { text, .. }] => text.clone(),
            other => panic!("{other:?}"),
        },
        other => panic!("{other:?}"),
    }
}

#[test]
fn extended_statements_and_expressions_run_from_source_and_a_function_header_alone_does_not() {
    assert_eq!(mode(), Mode::Auto, "what the game runs with");
    // Units with a form of the extender's: each in a GameMode block and in a Function block.
    let mut extended = Vec::new();
    for (name, bytes, text) in forms() {
        for function in [false, true] {
            extended.push((0x0000_0900 + extended.len() as u32, name, function, bytes.clone(), text));
        }
    }
    // Units of the base game's statements only: `if iA == 1` … `return` … `endif`.
    let cond = ex(&[var(b's', 1), a("1"), a("==")]);
    let classic = [st(0x16, &[le16(1), le16(cond.len() as u16), cond].concat()), st(0x1E, &[]), st(0x19, &[])].concat();
    let plain = [(0x0000_0980, false), (0x0000_0981, true)];

    let mut scripts = Vec::new();
    for (id, _, function, bytes, text) in &extended {
        scripts.extend(scpt(*id, *function, bytes, text));
    }
    for (id, function) in plain {
        scripts.extend(scpt(id, function, &classic, "if iA == 1\n  return\nendif"));
    }
    let plugin = [tes4(), top(b"SCPT", &scripts)].concat();
    let plugins = vec![Plugin::parse(&plugin, "Mod.esp".into()).unwrap()];
    let lo = LoadOrder::new(&plugins).unwrap();
    let schema = Schema::load_dir(concat!(env!("CARGO_MANIFEST_DIR"), "/../../schemas/fnv")).unwrap();
    let path = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../schemas/script/functions.json");
    let json: serde_json::Value = serde_json::from_str(&std::fs::read_to_string(&path).unwrap()).unwrap();
    let refs = RefTable::build(&lo, &schema);
    let data = GameData::build(&lo, &schema, FunctionTable::load(&path).unwrap(), &json, &refs);

    for (id, name, function, ..) in &extended {
        let at = format!("{name}, {}", if *function { "in a Function block" } else { "in a GameMode block" });
        let key = format!("Mod.esp|SCPT 0x{id:08X}");
        let picked = data.source_units.iter().find(|u| u.key == key).unwrap_or_else(|| panic!("{at}: not run from its source"));
        assert_eq!(picked.error, None, "{at}: its source compiles");
        let c = data.script(FormId(*id)).unwrap_or_else(|| panic!("{at}: not loaded"));
        assert_eq!(c.raw, 0, "{at}");
        assert_eq!(c.has_block(FUNCTION_BLOCK), *function, "{at}");
        assert_eq!(last_set(&c.program.blocks[0].body), FROM_SOURCE, "{at}");
    }
    assert_eq!(data.source_units.len(), extended.len(), "only those: {:?}", data.source_units);
    for (id, function) in plain {
        let c = data.script(FormId(id)).expect("loaded");
        assert_eq!((c.raw, c.has_block(FUNCTION_BLOCK)), (0, function));
        assert_eq!(last_set(&c.program.blocks[0].body), FROM_BYTES, "read from its bytes");
        assert!(matches!(&c.program.blocks[0].body[0], Stmt::If { arms, .. } if arms[0].cond.0.iter().any(|t| matches!(t, Token::Op { op: Op::Eq }))));
    }
}
