//! A class written as the kind C# holds it as, its members in order and its lambdas in place.

use super::*;

#[test]
fn a_class_is_written_as_the_kind_c_sharp_can_hold_it_as() {
    let (names, project) = (Names::default(), project());
    let write = |class: Class| {
        let unit = Unit {
            program: PROGRAM,
            imports: Vec::new(),
            classes: vec![class],
            functions: Vec::new(),
            front: None,
        };
        file(&unit, &names, &project, unworded()).text
    };
    // ⚠ An enum with members is no enum of C#: it is written as the value type it is.
    let mut listed = class(2, ClassKind::Enum);
    listed.fields = vec![field(0, 4, Kind::I32, false)];
    let text = write(listed);
    let expected = "\
struct type_0000000000000002 // an enum
{
    // values: 0, 1, 2
    int f_0;
}
";
    assert!(text.ends_with(expected), "{text}");

    let mut machine = class(3, ClassKind::StateMachine);
    machine.interfaces = vec![TypeKey(0xDD), TypeKey(0xEE)];
    machine.fields = vec![field(0x8, 12, Kind::Unknown, false)];
    let text = write(machine);
    let expected = "\
class type_0000000000000003 : type_00000000000000DD, type_00000000000000EE // a state machine
{
    Bytes12 f_8;
}
";
    assert!(text.ends_with(expected), "{text}");

    let text = write(class(4, ClassKind::Interface));
    assert!(
        text.ends_with("\ninterface type_0000000000000004\n{\n}\n"),
        "{text}"
    );
}

#[test]
fn a_lambda_bound_once_is_written_where_it_is_bound_and_left_out_of_its_closure_class() {
    let (names, project) = (Names::default(), Project::default());
    let text = file(&binding(), &names, &project, unworded()).text;
    let written = "\
static partial class program_1234ABCD
{
    static Cell func_000000(Cell p0)
    {
        Cell local_0 = new type_00000000000000BB();
        local_0.f_8 = p0;
        return del((Cell p1) => shared.func_00A1B2(local_0.f_8, p1));
    }
}

class type_00000000000000BB // a closure
{
    Cell f_8;
}
";
    assert!(text.ends_with(written), "{text}");
    assert!(!text.contains("func_0000E0"), "{text}");

    // With `lambdas` off the delegate names the function, and the function stands in its class.
    let off = unworded().without(Pass::Lambdas);
    let text = file(&binding(), &names, &project, off).text;
    assert!(
        text.contains("\n        return del(local_0.func_0000E0);\n"),
        "{text}"
    );
    let member = "\n    void func_0000E0(Cell p1)\n    {\n        \
                  shared.func_00A1B2(f_8, p1);\n    }\n}\n";
    assert!(text.ends_with(member), "{text}");

    // ⚠ A body the unit names twice is written once, in its class: neither place is the one.
    let mut twice = binding();
    let again = Expr::FunctionRef {
        program: PROGRAM,
        at: 0xE0,
    };
    let names_it = function(
        0x100,
        0,
        Returns::Cell,
        vec![tree::Stmt::Return(Some(again))],
    );
    twice.functions.push(Method::free(names_it));
    let text = file(&twice, &names, &project, unworded()).text;
    assert!(
        text.contains("\n        return del(local_0.func_0000E0);\n"),
        "{text}"
    );
    assert!(text.contains("\n    void func_0000E0(Cell p1)\n"), "{text}");
}

#[test]
fn a_class_writes_its_constructors_then_its_properties_then_its_methods_each_by_offset() {
    let (names, project) = (Names::default(), Project::default());
    let got = tree::Stmt::Return(Some(load(Scalar::I32, 0x8)));
    let made = store(StoreKind::I32, 0x8, p(1));
    // ⚠ A constructor that hands back a value has no constructor's form: it is a method, and stands with them.
    let handed = tree::Stmt::Return(Some(p(1)));
    let mut zq = class(0x7A, ClassKind::Class);
    zq.methods = vec![
        member(
            Role::Method,
            false,
            function(0x10, 1, Returns::Void, Vec::new()),
        ),
        member(
            Role::Getter,
            false,
            function(0x20, 1, Returns::Cell, vec![got]),
        ),
        member(
            Role::Constructor,
            false,
            function(0x30, 2, Returns::Void, vec![made]),
        ),
        member(
            Role::Constructor,
            false,
            function(0x08, 2, Returns::Cell, vec![handed]),
        ),
    ];
    let unit = Unit {
        program: PROGRAM,
        imports: Vec::new(),
        classes: vec![zq],
        functions: Vec::new(),
        front: None,
    };
    let text = file(&unit, &names, &project, unworded()).text;
    let at = |name: &str| text.find(name).unwrap_or(usize::MAX);
    let order = [
        "type_000000000000007A(Cell p1) // func_000030",
        "Cell func_000020 => ",
        "Cell func_000008(Cell p1)",
        "void func_000010()",
    ];
    assert!(
        order.windows(2).all(|pair| at(pair[0]) < at(pair[1])),
        "{text}"
    );
    // One blank line between two members, and none after the brace that opens the class.
    assert!(text.contains("\n{\n    type_000000000000007A("), "{text}");
    assert!(text.contains("}\n\n    Cell func_000020 => "), "{text}");

    // The form of old writes them by offset alone.
    let old = file(&unit, &names, &project, Options::baseline()).text;
    let at = |name: &str| old.find(name).unwrap_or(usize::MAX);
    let heads = [
        "func_000008(",
        "func_000010(",
        "func_000020(",
        "func_000030(",
    ];
    assert!(
        heads.windows(2).all(|pair| at(pair[0]) < at(pair[1])),
        "{old}"
    );
}

#[test]
fn a_function_written_as_a_static_member_says_static_before_its_head_and_after_its_comments() {
    let text = "    // a note\n    async Task f()\n    {\n    }\n";
    assert_eq!(
        modified(text, 1, "static "),
        "    // a note\n    static async Task f()\n    {\n    }\n"
    );
    // A function with no body is its comment alone.
    assert_eq!(
        modified("    // f: no body\n", 1, "static "),
        "    // f: no body\n"
    );
    // A head that `static` takes past the width is laid again.
    let params: Vec<String> = (0..11).map(|n| format!("Cell p{n}")).collect();
    let head = format!("    void func_000010({})", params.join(", "));
    assert!(head.len() <= 120 && head.len() + 7 > 120, "{}", head.len());
    let laid = modified(&format!("{head}\n    {{\n    }}\n"), 1, "static ");
    assert!(laid.lines().all(|line| line.len() <= 120), "{laid}");
    assert!(
        laid.starts_with("    static void func_000010(Cell p0, "),
        "{laid}"
    );
    assert!(laid.ends_with(")\n    {\n    }\n"), "{laid}");
}

/// A unit of one function that makes a closure object, keeps `p0` in it and binds the lambda of its closure class to it.
fn binding() -> Unit {
    let ty = |name: &str, id: u32| VmType {
        name: name.to_owned(),
        byte_size: 16,
        id,
        flags: 0,
    };
    let local = |n: u32| Expr::Var(Var::Local(n));
    let reference = Expr::FunctionRef {
        program: PROGRAM,
        at: 0xE0,
    };
    let ctor = Expr::Call {
        callee: Callee::Builtin {
            path: "System.Delegate.Ctor".to_owned(),
            ty: 9,
            method: 0,
        },
        args: vec![
            local(1),
            local(0),
            Expr::sugar(ExprSugar::Lambda, reference),
        ],
        returns: Some(0),
    };
    let parts = vec![
        Stmt::Assign {
            target: Var::Local(1),
            value: Expr::NewObject(ty("System.Delegate", 9)),
        },
        Stmt::Eval(ctor),
    ];
    let body = vec![
        tree::Stmt::Simple(Stmt::Assign {
            target: Var::Local(0),
            value: Expr::NewObject(ty("type_00000000000000BB", 5)),
        }),
        tree::Stmt::Simple(Stmt::Store {
            kind: StoreKind::U64,
            addr: local(0),
            offset: 0x8,
            value: p(0),
        }),
        tree::Stmt::Sugar(Box::new(tree::Sugar::Group {
            kind: tree::Group::Delegate,
            parts,
        })),
        tree::Stmt::Return(Some(local(1))),
    ];
    let called = Expr::Call {
        callee: Callee::Import {
            module: "shared".to_owned(),
            name: "func_00A1B2".to_owned(),
            program: 0x0A0B_0C0D,
            at: 0xA1B2,
        },
        args: vec![load(Scalar::U64, 0x8), p(1)],
        returns: Some(0),
    };
    let lambda = function(0xE0, 2, Returns::Void, vec![eval(called)]);
    let mut closure = class(0xBB, ClassKind::Closure);
    closure.fields = vec![field(0x8, 8, Kind::Unknown, false)];
    closure.methods = vec![member(Role::Lambda, false, lambda)];
    Unit {
        program: PROGRAM,
        imports: Vec::new(),
        classes: vec![closure],
        functions: vec![Method::free(function(0, 1, Returns::Cell, body))],
        front: None,
    }
}

#[test]
fn a_field_of_an_instance_of_a_generic_type_is_declared_as_the_type_and_its_arguments() {
    // ⚠ Spelled by its own hash, the instance is a type no file declares.
    let mut project = Project::default();
    let instance = TypeFacts {
        generic: Some((TypeKey(0x8000_004A), vec![TypeKey(0x44)])),
        ..TypeFacts::default()
    };
    project.types.insert(TypeKey(0x33), instance);
    let mut holder = class(0x11, ClassKind::Class);
    let listed = Kind::Object(TypeKey(0x33).to_string());
    holder.fields = vec![
        field(0x8, 8, listed.clone(), false),
        field(0x10, 8, Kind::Array(Box::new(listed)), false),
    ];
    let unit = Unit {
        program: PROGRAM,
        imports: Vec::new(),
        classes: vec![holder],
        functions: Vec::new(),
        front: None,
    };
    let mut names = Names::default();
    names
        .types
        .insert(0x8000_004A, "System.Collections.Generic.List`1".to_owned());
    let shown = crate::project::types::display(&project, &names, TypeKey(0x33));
    assert_ne!(shown, TypeKey(0x33).to_string());
    let text = file(&unit, &names, &project, unworded()).text;
    assert!(text.contains(&format!("    {shown} f_8;\n")), "{text}");
    assert!(text.contains(&format!("    {shown}[] f_10;\n")), "{text}");
}
