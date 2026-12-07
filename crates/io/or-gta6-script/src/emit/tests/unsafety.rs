//! `unsafe` on the types and members whose text holds a pointer.

use super::*;

#[test]
fn a_type_whose_text_holds_a_pointer_is_unsafe_and_its_head_laid_again() {
    let text = "\
static partial class demo
{
    static void func_000000(void* p0)
    {
    }
}

class type_A
{
    int f_8;

    int func_000010(int p1)
    {
        return p1 * 2 & p1;
    }
}

struct type_B
{
    void Run()
    {
        DEMO.USE(&f_8, p->f_10, *ptr);
    }
}
";
    let made = unsafe_where_pointed(text, &BTreeSet::new());
    assert!(
        made.starts_with("static unsafe partial class demo\n"),
        "{made}"
    );
    // A product and a bitwise and are no pointer; an address, an arrow and a deref are.
    assert!(made.contains("\nclass type_A\n"), "{made}");
    assert!(made.contains("\nunsafe struct type_B\n"), "{made}");
    for (line, pointed) in [
        ("    void* f_8;", true),
        ("    x = (Cells2*)p;", true),
        ("    x = a * b & c;", false),
        ("    x = a && b;", false),
        ("    // void* in a comment", false),
    ] {
        assert_eq!(holds_pointer(line), pointed, "{line}");
    }
    // A type that only reads a member of a pointer's type another declares needs the word too:
    // on the type whole where it holds no `async` method, and on the reading member alone where
    // the type holds `async`/`await` so `await` does not stand in an unsafe context (`CS4004`).
    let text = "\
class type_P
{
    internal void* f_8;
}

class type_R
{
    void Read(type_P p1)
    {
        DEMO.USE(p1.f_8);
    }
}

class type_Q
{
    int f_10;

    void Read(type_P p1)
    {
        DEMO.USE(p1.f_8);
    }

    async Task Wait()
    {
        await DEMO.LATER();
    }

    int Plain()
    {
        return f_10;
    }
}
";
    let made = unsafe_where_pointed(text, &BTreeSet::new());
    assert!(made.starts_with("unsafe class type_P\n"), "{made}");
    assert!(made.contains("\nunsafe class type_R\n"), "{made}");
    assert!(made.contains("\nclass type_Q\n"), "{made}");
    assert!(!made.contains("\nunsafe class type_Q\n"), "{made}");
    assert!(
        made.contains("\n    unsafe void Read(type_P p1)\n"),
        "{made}"
    );
    assert!(made.contains("\n    async Task Wait()\n"), "{made}");
    assert!(made.contains("\n    unsafe int Plain()\n"), "{made}");
    // A head the word passes the width with is laid again at it.
    let bases: Vec<String> = (0..4).map(|n| format!("type_00000000000000B{n}")).collect();
    let head = format!("class type_A0123456789ABCDE : {}", bases.join(", "));
    assert!(head.len() <= 120 && head.len() + 7 > 120, "{}", head.len());
    let wide = unsafe_where_pointed(
        &format!("{head}\n{{\n    void* f_8;\n}}\n"),
        &BTreeSet::new(),
    );
    assert!(wide.lines().all(|line| line.len() <= 120), "{wide}");
    assert!(
        wide.starts_with("unsafe class type_A0123456789ABCDE : type_00000000000000B0,"),
        "{wide}"
    );
}

#[test]
fn multiline_pointer_globals_mark_using_classes_unsafe() {
    let text = "\
static partial class demo
{
    internal static void* Global_0, Global_20, Global_58,
        Global_C8, Global_D0;
    internal static Cell Global_10;
}

class type_FirstLine
{
    void Run()
    {
        object local_0 = Global_20;
    }
}

class type_SecondLine
{
    void Run()
    {
        object local_0 = Global_D0;
    }
}

class type_Clean
{
    void Run()
    {
        Cell local_0 = Global_10;
    }
}
";
    let made = unsafe_where_pointed(text, &BTreeSet::new());
    assert!(
        made.starts_with("static unsafe partial class demo\n"),
        "{made}"
    );
    assert!(made.contains("\nunsafe class type_FirstLine\n"), "{made}");
    assert!(made.contains("\nunsafe class type_SecondLine\n"), "{made}");
    assert!(made.contains("\nclass type_Clean\n"), "{made}");
}

#[test]
fn cs4004_async_classes_and_program_classes_emit_per_member_unsafe_and_reparse() {
    use crate::reparse::unfiled;

    // 1. Program static partial class with both `void*` globals/functions and an `async` function:
    //    `static partial class` must NOT be `unsafe`, pointer globals & non-async functions get
    //    per-member `unsafe`, and `reparse::unfiled` still reads the file cleanly.
    let prog = "\
// OpenRage: GTA VI script, program 0x1234ABCD

static partial class program_1234ABCD
{
    // the globals and statics of this program that its code names
    internal static void* Global_0, Global_8;
    internal static int Global_10;

    internal static void func_000000(void* p0)
    {
        DEMO.USE(p0);
    }

    internal static async Task func_000020()
    {
        await DEMO.LATER();
    }

    internal static void func_000040()
    {
        DEMO.USE(Global_10);
    }
}
";
    let made = unsafe_where_pointed(prog, &BTreeSet::new());
    assert!(
        made.contains("\nstatic partial class program_1234ABCD\n"),
        "{made}"
    );
    assert!(!made.contains("static unsafe partial class"), "{made}");
    assert!(
        made.contains("\n    internal unsafe static void* Global_0, Global_8;\n"),
        "{made}"
    );
    assert!(
        made.contains("\n    internal static int Global_10;\n"),
        "{made}"
    );
    assert!(
        made.contains("\n    internal unsafe static void func_000000(void* p0)\n"),
        "{made}"
    );
    assert!(
        made.contains("\n    internal static async Task func_000020()\n"),
        "{made}"
    );
    assert!(
        made.contains("\n    internal unsafe static void func_000040()\n"),
        "{made}"
    );
    let parsed = unfiled(&made).expect("per-member unsafe file must reparse cleanly");
    assert_eq!(parsed.program, "program_1234ABCD");
    assert!(
        parsed
            .members
            .contains("internal unsafe static void func_000000(void* p0)"),
        "{}",
        parsed.members
    );

    // 2. Class with `async` method, pointer field, pointer virtual method, pointer property,
    //    and non-async nested class with pointer field:
    //    outer class stays safe; pointer members get per-member `unsafe`; non-async nested class
    //    gets `internal unsafe class`.
    // 3. Non-async outer class whose nested class has `async`:
    //    outer class stays safe so nested `await` does not inherit an unsafe context.
    let classes = "\
class type_AsyncHost
{
    internal void* f_8;
    int f_10;

    internal Cell Prop => *f_8; // func_000060

    public virtual void Method_3(int p1) // func_000080
    {
        DEMO.USE(&p1);
    }

    public override async Task Method_10(int p1) // func_0000A0
    {
        await DEMO.LATER();
    }

    internal class type_NestedSync
    {
        internal void* f_8;
    }
}

class type_OuterWithAsyncNested
{
    internal void* f_8;

    internal class type_NestedAsync
    {
        async Task Wait()
        {
            await DEMO.LATER();
        }
    }
}

class type_PureSync
{
    internal void* f_8;

    void Run()
    {
        DEMO.USE(f_8);
    }
}
";
    let made = unsafe_where_pointed(classes, &BTreeSet::new());
    assert!(made.starts_with("class type_AsyncHost\n"), "{made}");
    assert!(
        made.contains("\n    internal unsafe void* f_8;\n"),
        "{made}"
    );
    assert!(made.contains("\n    int f_10;\n"), "{made}");
    assert!(
        made.contains("\n    internal unsafe Cell Prop => *f_8; // func_000060\n"),
        "{made}"
    );
    assert!(
        made.contains("\n    public unsafe virtual void Method_3(int p1) // func_000080\n"),
        "{made}"
    );
    assert!(
        made.contains("\n    public override async Task Method_10(int p1) // func_0000A0\n"),
        "{made}"
    );
    assert!(
        made.contains("\n    internal unsafe class type_NestedSync\n"),
        "{made}"
    );
    assert!(
        made.contains("\nclass type_OuterWithAsyncNested\n"),
        "{made}"
    );
    assert!(
        !made.contains("\nunsafe class type_OuterWithAsyncNested\n"),
        "{made}"
    );
    assert!(
        made.contains("\n    internal class type_NestedAsync\n"),
        "{made}"
    );
    // Pure non-async class keeps class-level `unsafe`.
    assert!(made.contains("\nunsafe class type_PureSync\n"), "{made}");
    assert!(made.contains("\n    void Run()\n"), "{made}");
}

#[test]
fn with_unsafe_relays_long_member_heads_within_width_and_heads_relaid_fixed_point() {
    // 1. A member head with ` // func_005E7F` that fits <= 120 before `unsafe ` and exceeds 120
    //    after `unsafe `, while the head alone fits <= 120: moves `// func_005E7F` above the head.
    let params: Vec<String> = (1..=7).map(|n| format!("Cell p{n}")).collect();
    let multi_head = format!(
        "    public virtual void Method_3000000({}) // func_005E7F",
        params.join(", ")
    );
    assert!(
        multi_head.len() <= 120 && multi_head.len() + 7 > 120,
        "len={}",
        multi_head.len()
    );
    // 2. A 1-parameter head with ` // func_005E80` (no comma) pushed past 120 by `unsafe `.
    let one_param_head = format!(
        "    public virtual void Method_31({} p1) // func_005E80",
        "VeryLongTypeName".repeat(4)
    );
    assert!(
        one_param_head.len() <= 120 && one_param_head.len() + 7 > 120,
        "len={}",
        one_param_head.len()
    );
    // 3. A head already > 120 even without comment after `unsafe ` wraps across lines <= 120.
    let wide_params: Vec<String> = (1..=9).map(|n| format!("Cell p{n}")).collect();
    let wide_head = format!(
        "    public virtual void Method_32000({})",
        wide_params.join(", ")
    );
    assert!(
        wide_head.len() <= 120 && wide_head.len() + 7 > 120,
        "len={}",
        wide_head.len()
    );

    let text = format!(
        "\
class type_AsyncUnsafeHead
{{
    internal void* f_8;

{multi_head}
    {{
        DEMO.USE(f_8);
    }}

{one_param_head}
    {{
        DEMO.USE(f_8);
    }}

{wide_head}
    {{
        DEMO.USE(f_8);
    }}

    public async Task Wait()
    {{
        await DEMO.LATER();
    }}
}}
"
    );

    let made = unsafe_where_pointed(&text, &BTreeSet::new());
    assert!(
        made.lines().all(|l| l.chars().count() <= 120),
        "line exceeded 120 cols:\n{made}"
    );
    assert_eq!(
        print::heads_relaid(&made),
        made,
        "unsafe_where_pointed must leave heads at heads_relaid fixed point:\n{made}"
    );
    assert!(
        made.contains("\n    // func_005E7F\n    public unsafe virtual void Method_3000000("),
        "{made}"
    );
    assert!(
        made.contains("\n    // func_005E80\n    public unsafe virtual void Method_31("),
        "{made}"
    );
    assert!(
        made.contains("\n    public unsafe virtual void Method_32000(Cell p1, "),
        "{made}"
    );
}

#[test]
fn a_type_whose_head_goes_on_before_its_bases_is_unsafe_where_it_holds_a_pointer() {
    let text = "// the code of a runtime type\nstruct type_A0123456789ABCDE\n    : System.IDisposable,\n    \
                IEnumerator // base System.ValueType\n{\n    internal void* f_0;\n}\n";
    let made = unsafe_where_pointed(text, &BTreeSet::new());
    assert!(
        made.contains("\nunsafe struct type_A0123456789ABCDE : System.IDisposable, IEnumerator"),
        "{made}"
    );
    assert!(made.contains("\n{\n    internal void* f_0;\n}\n"), "{made}");
}

#[test]
fn a_type_that_reaches_a_pointer_field_another_file_declares_is_unsafe() {
    // ⚠ The type at 0x22 is declared in another file: this one shows no pointer where its field is read.
    let mut project = Project::default();
    let pointer = |offset| crate::project::FieldFacts {
        offset,
        bytes: 8,
        kind: Kind::Pointer,
    };
    project
        .fields
        .insert(TypeKey(0x22), vec![pointer(0x10), pointer(0x18)]);
    let read = Expr::sugar(
        ExprSugar::Field {
            owner: TypeKey(0x22),
        },
        load(Scalar::U64, 0x10),
    );
    let reader = function(0x40, 1, Returns::Cell, vec![tree::Stmt::Return(Some(read))]);
    let stored = tree::Stmt::Sugar(Box::new(tree::Sugar::Group {
        kind: tree::Group::Field {
            owner: TypeKey(0x22),
        },
        parts: vec![Stmt::Store {
            kind: StoreKind::U64,
            addr: p(0),
            offset: 0x18,
            value: Expr::Const(Const::i32(0)),
        }],
    }));
    let writer = function(0x60, 1, Returns::Void, vec![stored]);
    let plain = function(0x80, 1, Returns::Cell, vec![tree::Stmt::Return(Some(p(0)))]);
    let mut reads = class(0x11, ClassKind::Class);
    reads.methods = vec![member(Role::Method, false, reader)];
    let mut writes = class(0x12, ClassKind::Class);
    writes.methods = vec![member(Role::Method, false, writer)];
    let mut neither = class(0x13, ClassKind::Class);
    neither.methods = vec![member(Role::Method, false, plain)];
    let unit = Unit {
        program: PROGRAM,
        imports: Vec::new(),
        classes: vec![reads, writes, neither],
        functions: Vec::new(),
        front: None,
    };
    let names = Names::default();
    let text = file(&unit, &names, &project, Options::default()).text;
    assert!(
        text.contains("\nunsafe class type_0000000000000011\n"),
        "{text}"
    );
    assert!(
        text.contains("\nunsafe class type_0000000000000012\n"),
        "{text}"
    );
    assert!(text.contains("\nclass type_0000000000000013\n"), "{text}");
}
