use super::stubs::{ABSTRACT, GENERATED};
use super::unsafety::holds_pointer;
use super::*;
use crate::class::Role;
use crate::ir::{
    BinOp, Const, ExprSugar, FunctionKey, Head, Returns, Scalar, Stmt, StoreKind, Var, VarInfo,
    VmType, Width,
};
use crate::listing::Import;
use crate::project::TypeFacts;
use crate::{Names, Options, Project};

mod access;
mod classes;
mod files;
mod globals;
mod indexers;
mod member_sigs;
mod operators;
mod overrides;
mod runtime_interfaces;
mod stubs;
mod unsafety;

const PROGRAM: u32 = 0x1234_ABCD;

fn function(at: u32, params: u32, returns: Returns, body: Vec<tree::Stmt>) -> tree::Function {
    let head = Head {
        program: PROGRAM,
        at,
        name: format!("func_{at:06X}"),
        returns,
        params,
        locals: 0,
        vars: BTreeMap::new(),
        incomplete: None,
        value_types: BTreeMap::new(),
    };
    tree::Function { head, body }
}

fn member(role: Role, is_static: bool, function: tree::Function) -> Method {
    Method {
        function,
        role,
        is_static,
        is_async: false,
        slot: None,
        overrides: false,
    }
}

fn p(n: u32) -> Expr {
    Expr::Var(Var::Param(n))
}

fn load(ty: Scalar, offset: u32) -> Expr {
    Expr::Load {
        ty,
        addr: Box::new(p(0)),
        offset,
    }
}

fn store(kind: StoreKind, offset: u32, value: Expr) -> tree::Stmt {
    tree::Stmt::Simple(Stmt::Store {
        kind,
        addr: p(0),
        offset,
        value,
    })
}

fn eval(e: Expr) -> tree::Stmt {
    tree::Stmt::Simple(Stmt::Eval(e))
}

fn field(offset: u32, bytes: u32, kind: Kind, is_static: bool) -> Field {
    Field {
        offset,
        bytes,
        kind,
        is_static,
    }
}

fn class(key: u64, kind: ClassKind) -> Class {
    Class {
        key: TypeKey(key),
        kind,
        base: None,
        interfaces: Vec::new(),
        fields: Vec::new(),
        methods: Vec::new(),
        nested: Vec::new(),
    }
}

/// A program of two free functions, a class with every kind of member and a class nested in it, a struct and an enum.
// ⚠ Out of order on purpose: the file's order is by offset and by key, whatever order the unit holds.
fn program() -> Unit {
    let shared = Callee::Import {
        module: "shared".to_owned(),
        name: "func_00A1B2".to_owned(),
        program: 0x0A0B_0C0D,
        at: 0xA1B2,
    };
    let call = Expr::Call {
        callee: shared,
        args: vec![p(0), Expr::Const(Const::f32(15.0))],
        returns: Some(0),
    };
    let free = function(0, 1, Returns::Void, vec![eval(call)]);
    let mut unread = function(0x20, 0, Returns::Void, Vec::new());
    unread.head.incomplete = Some("no code".to_owned());

    let stored = store(StoreKind::I32, 0x8, p(1));
    let mut made = function(0x40, 2, Returns::Void, vec![stored]);
    let mut count = VarInfo::new(Width::Cell);
    count.kind = Kind::I32;
    made.head.vars.insert(Var::Param(1), count);
    let read = Expr::cast(Scalar::I32, p(1));
    let sum = Expr::binary(
        BinOp::Add,
        Expr::cast(Scalar::I32, load(Scalar::I32, 0x8)),
        read,
    );
    let update = function(0x60, 2, Returns::Cell, vec![tree::Stmt::Return(Some(sum))]);
    let got = tree::Stmt::Return(Some(load(Scalar::I32, 0x8)));
    let get = function(0x80, 1, Returns::Cell, vec![got]);
    let kept = store(StoreKind::U64, 0x18, p(1));
    let set = function(0xA0, 2, Returns::Void, vec![kept]);
    let fixed = function(0xC0, 1, Returns::Void, vec![tree::Stmt::Return(None)]);
    let back = Expr::Call {
        callee: Callee::Local {
            at: 0,
            name: "func_000000".to_owned(),
        },
        args: vec![p(0)],
        returns: Some(0),
    };
    let lambda = function(0xE0, 1, Returns::Void, vec![eval(back)]);

    let mut closure = class(0xBB, ClassKind::Closure);
    closure.fields = vec![field(0x8, 8, Kind::Unknown, false)];
    closure.methods = vec![member(Role::Lambda, false, lambda)];
    let mut overriding = member(Role::Method, false, update);
    overriding.slot = Some(3);
    overriding.overrides = true;
    let mut whole = class(0x0123_4567_89AB_CDEF, ClassKind::Class);
    whole.base = Some(TypeKey(0xAA));
    whole.fields = vec![
        field(0x10, 16, Kind::Unknown, false),
        field(0x8, 4, Kind::I32, false),
    ];
    whole.methods = vec![
        member(Role::Method, true, fixed),
        member(Role::Setter, false, set),
        overriding,
        member(Role::Getter, false, get),
        member(Role::Constructor, false, made),
    ];
    whole.nested = vec![closure];
    let mut value = class(1, ClassKind::Struct);
    value.base = Some(TypeKey(0xCC));
    value.interfaces = vec![TypeKey(0xDD)];
    value.fields = vec![
        field(0x20, 8, Kind::Unknown, true),
        field(0, 4, Kind::Unknown, false),
    ];
    let listed = class(2, ClassKind::Enum);
    Unit {
        program: PROGRAM,
        imports: vec![Import {
            index: 1,
            program: 0x0A0B_0C0D,
            types: 2..100,
        }],
        classes: vec![listed, value, whole],
        functions: vec![Method::free(unread), Method::free(free)],
        front: None,
    }
}

/// A project that knows the values of the enum of `program`.
fn project() -> Project {
    let mut project = Project::default();
    let facts = TypeFacts {
        constants: vec![0, 1, 2],
        ..TypeFacts::default()
    };
    project.types.insert(TypeKey(2), facts);
    project
}

fn stats() -> Stats {
    Stats {
        functions: 9,
        incomplete: 1,
        ..Stats::default()
    }
}

/// The one file `unit` is written as by the options given.
fn file(unit: &Unit, names: &Names, project: &Project, options: Options) -> File {
    let cx = Context::new(names, project, options);
    let mut files = super::unit(unit, &cx, &stats());
    assert_eq!(files.len(), 1, "one file a program");
    files.remove(0)
}

/// Every pass but `modifiers`: the form a test of another rule compares, with no word of who reaches a member.
fn unworded() -> Options {
    Options::default().without(Pass::Modifiers)
}

const BODY: &str = "\
using static program_1234ABCD;

static partial class program_1234ABCD
{
    internal static void func_000000(Cell p0)
    {
        shared.func_00A1B2(p0, 15.0f);
    }

    // func_000020: no body (no code)
}

class type_0123456789ABCDEF : type_00000000000000AA
{
    internal int f_8;
    internal Cells2 f_10;

    internal type_0123456789ABCDEF(int p1) // func_000040
    {
        f_8 = p1;
    }

    internal type_0123456789ABCDEF() // no function of the program
    {
    }

    internal Cell func_000080 => (int)f_8;

    internal Cell func_0000A0
    {
        set
        {
            f_18 = value;
        }
    }

    public override Cell Method_3(Cell p1) // func_000060
    {
        return (int)f_8 + (int)p1;
    }

    internal static void func_0000C0(Cell p0)
    {
        return;
    }

    internal class type_00000000000000BB // a closure
    {
        internal Cell f_8;

        internal void func_0000E0()
        {
            func_000000(this);
        }
    }
}

struct type_0000000000000001 : type_00000000000000DD // base type_00000000000000CC
{
    internal Bytes4 f_0;
    internal static Cell f_20;

    public static bool operator ==(type_0000000000000001 a, type_0000000000000001 b) => default;
    public static bool operator !=(type_0000000000000001 a, type_0000000000000001 b) => default;
}

enum type_0000000000000002
{
    // values: 0, 1, 2
}
";
