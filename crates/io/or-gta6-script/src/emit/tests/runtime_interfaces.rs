//! The members a class implements for an interface of the runtime alone.

use super::*;

#[test]
fn the_members_a_runtime_interface_asks_for_are_implemented_for_it_alone_once_each() {
    let listed = [
        "System.Collections.Generic.IDictionary<HashString, (int, int)>".to_owned(),
        "System.Collections.IList".to_owned(),
        "System.Collections.Generic.IEnumerable<void*>".to_owned(),
        "IScriptFace".to_owned(),
    ];
    // What the class implements for an interface alone is not written again.
    let body = "    void System.Collections.IList.Clear() // func_000010\n    {\n    }\n\
                \x20   void Clear() // func_000020\n    {\n    }\n";
    let stubs = runtime_interface_stubs(&listed, body, &[]);
    let has = |line: &str| stubs.iter().filter(|stub| *stub == line).count();
    let pair = "System.Collections.Generic.KeyValuePair<HashString, (int, int)>";
    for line in [
        // The interface's own members, with its arguments where it names them.
        "(int, int) System.Collections.Generic.IDictionary<HashString, (int, int)>.this[HashString key] \
         { get => throw null; set => throw null; }"
            .to_owned(),
        "bool System.Collections.Generic.IDictionary<HashString, (int, int)>.TryGetValue(HashString key, \
         out (int, int) value) => throw null;"
            .to_owned(),
        // Those of each interface it holds, down to the last.
        format!("void System.Collections.Generic.ICollection<{pair}>.Add({pair} item) => throw null;"),
        format!(
            "System.Collections.Generic.IEnumerator<{pair}> System.Collections.Generic.IEnumerable<{pair}>\
             .GetEnumerator() => throw null;"
        ),
        "int System.Collections.IList.Add(object value) => throw null;".to_owned(),
        "object System.Collections.IList.this[int index] { get => throw null; set => throw null; }"
            .to_owned(),
        "void System.Collections.ICollection.CopyTo(System.Array array, int index) => throw null;"
            .to_owned(),
        // One two interfaces hold is written once.
        "System.Collections.IEnumerator System.Collections.IEnumerable.GetEnumerator() => throw null;"
            .to_owned(),
    ] {
        assert_eq!(has(&line), 1, "{line}\n{stubs:#?}");
    }
    assert_eq!(
        has("void System.Collections.IList.Clear() => throw null;"),
        0
    );
    // An interface of a pointer and one no list of the runtime holds are left as they are.
    assert!(!stubs.iter().any(|stub| stub.contains('*')), "{stubs:#?}");
    assert!(
        !stubs.iter().any(|stub| stub.contains("IScriptFace")),
        "{stubs:#?}"
    );
    let mut sorted = stubs.clone();
    sorted.sort();
    sorted.dedup();
    assert_eq!(sorted.len(), stubs.len(), "{stubs:#?}");

    // A read-only indexer has a getter alone.
    let read = runtime_interface_stubs(
        &["System.Collections.Generic.IReadOnlyList<int>".to_owned()],
        "",
        &[],
    );
    let indexer =
        "int System.Collections.Generic.IReadOnlyList<int>.this[int index] { get => throw null; }";
    assert!(read.iter().any(|stub| stub == indexer), "{read:#?}");
}

#[test]
fn a_class_that_lists_a_runtime_interface_writes_its_members_after_its_own_and_reads_back() {
    use crate::reparse::{agrees_file, unfiled};
    let ilist = TypeKey(0xBB10_0000_0000_0001);
    let mut names = Names::default();
    names
        .types
        .insert(ilist.0, "System.Collections.IList".to_owned());
    let project = Project::default();
    let mut listing = class(0x7A, ClassKind::Class);
    listing.interfaces = vec![ilist];
    listing.methods = vec![member(
        Role::Method,
        false,
        function(0x40, 1, Returns::Void, Vec::new()),
    )];
    // An interface a script declares asks for nothing here, and neither does a class that lists none.
    let mut face = class(0x7B, ClassKind::Interface);
    face.interfaces = vec![ilist];
    let plain = class(0x7C, ClassKind::Class);
    let free = function(0x08, 0, Returns::Void, Vec::new());
    let unit = Unit {
        program: PROGRAM,
        imports: Vec::new(),
        classes: vec![listing, face, plain],
        functions: vec![Method::free(free.clone())],
        front: None,
    };
    let options = Options::default();
    let text = file(&unit, &names, &project, options).text;
    let said = "    // no functions of the program: what the interfaces of the runtime ask for\n";
    assert_eq!(text.matches(said).count(), 1, "{text}");
    // Whichever of the runtime's types the file's `using` lines shorten.
    let flat = text.replace("System.Collections.", "");
    let at = |what: &str| flat.find(what).unwrap_or(usize::MAX);
    let order = [
        "void func_000040()",
        said,
        "    object IList.this[int index]\n    {\n        get => throw null;\n        set => throw null;\n    }\n",
        "    bool IList.IsFixedSize => throw null;\n",
        "    void IList.RemoveAt(int index) => throw null;\n",
        "    int ICollection.Count => throw null;\n",
        "    IEnumerator IEnumerable.GetEnumerator() => throw null;\n}\n",
    ];
    assert!(
        order.windows(2).all(|pair| at(pair[0]) < at(pair[1])),
        "{text}"
    );
    let read = agrees_file(&text, &names, &[&free], options, &project).expect("the file reads");
    assert!(read.iter().all(Result::is_ok), "{read:?}\n{text}");
    let parts = unfiled(&text).expect("the file reads");
    assert!(parts.rest.contains(said), "{text}");

    let old = file(&unit, &names, &project, unworded()).text;
    assert!(!old.contains("throw null"), "{old}");
}

#[test]
fn a_public_member_of_the_same_name_parameters_and_result_fills_what_an_interface_asks_for() {
    let method = |ret: &str, name: &str, params: &[&str]| OverrideSig::Method {
        ret: ret.to_owned(),
        name: name.to_owned(),
        params: params.iter().map(|ty| (*ty).to_owned()).collect(),
    };
    let property = |ret: &str, name: &str| OverrideSig::Property {
        ret: ret.to_owned(),
        name: name.to_owned(),
    };
    let indexer = |set: bool| {
        let sig = OverrideSig::Indexer {
            ret: "object".to_owned(),
            params: vec!["int".to_owned()],
        };
        (sig, set)
    };
    let listed = ["System.Collections.IList".to_owned()];
    let own = [
        (method("void", "Clear", &[]), false),
        (method("void", "RemoveAt", &["int"]), false),
        (property("int", "Count"), false),
        // Another result, other parameters and an indexer never written to fill nothing.
        (method("Cell", "Contains", &["object"]), false),
        (method("void", "Insert", &["int", "Cell"]), false),
        (property("Cell", "IsReadOnly"), false),
        indexer(false),
    ];
    let stubs = runtime_interface_stubs(&listed, "", &own);
    let has = |line: &str| stubs.iter().any(|stub| stub == line);
    for filled in [
        "void System.Collections.IList.Clear() => throw null;",
        "void System.Collections.IList.RemoveAt(int index) => throw null;",
        "int System.Collections.ICollection.Count => throw null;",
    ] {
        assert!(!has(filled), "{filled}\n{stubs:#?}");
    }
    for asked in [
        "bool System.Collections.IList.Contains(object value) => throw null;",
        "void System.Collections.IList.Insert(int index, object value) => throw null;",
        "bool System.Collections.IList.IsReadOnly => throw null;",
        "object System.Collections.IList.this[int index] { get => throw null; set => throw null; }",
        "System.Collections.IEnumerator System.Collections.IEnumerable.GetEnumerator() => throw null;",
    ] {
        assert!(has(asked), "{asked}\n{stubs:#?}");
    }
    // One written to fills an indexer read and written.
    let stubs = runtime_interface_stubs(&listed, "", &[indexer(true)]);
    assert!(
        !stubs.iter().any(|stub| stub.contains("this[")),
        "{stubs:#?}"
    );

    // A class whose own members fill every one writes none, and no comment over them.
    let project = Project::default();
    let idisposable = TypeKey(0xBB20_0000_0000_0001);
    let mut names_listed = Names::default();
    names_listed
        .types
        .insert(idisposable.0, "System.IDisposable".to_owned());
    names_listed
        .functions
        .insert(FunctionKey::new(PROGRAM, 0x40), "Dispose".to_owned());
    let mut disposed = class(0x7A, ClassKind::Class);
    disposed.interfaces = vec![idisposable];
    let mut dispose = member(
        Role::Method,
        false,
        function(0x40, 1, Returns::Void, Vec::new()),
    );
    dispose.slot = Some(4);
    disposed.methods = vec![dispose];
    let unit = Unit {
        program: PROGRAM,
        imports: Vec::new(),
        classes: vec![disposed],
        functions: Vec::new(),
        front: None,
    };
    let text = file(&unit, &names_listed, &project, Options::default()).text;
    assert!(text.contains("public virtual void Dispose()"), "{text}");
    assert!(!text.contains("throw null"), "{text}");
    assert!(!text.contains("no functions of the program"), "{text}");
    // Under no name of its own the member fills nothing, and the interface's is written.
    names_listed.functions.clear();
    let text = file(&unit, &names_listed, &project, Options::default()).text;
    assert!(
        text.contains("IDisposable.Dispose() => throw null;"),
        "{text}"
    );
}

#[test]
fn a_class_whose_base_lists_a_runtime_interface_takes_its_members_from_the_base() {
    let ilist = TypeKey(0xBB10_0000_0000_0001);
    let mut names = Names::default();
    names
        .types
        .insert(ilist.0, "System.Collections.IList".to_owned());
    let mut project = Project::default();
    let listing = |base: Option<TypeKey>| TypeFacts {
        home: PROGRAM + 1,
        base,
        interfaces: vec![ilist],
        ..TypeFacts::default()
    };
    // The base is another program's, and its base lists the interface.
    project.types.insert(TypeKey(0x7D), listing(None));
    project
        .types
        .insert(TypeKey(0x7E), listing(Some(TypeKey(0x7D))));
    let mut first = class(0x7A, ClassKind::Class);
    first.interfaces = vec![ilist];
    let mut derived = class(0x7B, ClassKind::Class);
    derived.base = Some(TypeKey(0x7E));
    derived.interfaces = vec![ilist];
    let unit = Unit {
        program: PROGRAM,
        imports: Vec::new(),
        classes: vec![first, derived],
        functions: Vec::new(),
        front: None,
    };
    let text = file(&unit, &names, &project, Options::default()).text;
    let said = "// no functions of the program: what the interfaces of the runtime ask for";
    assert_eq!(text.matches(said).count(), 1, "{text}");
    let at = text
        .find("class type_000000000000007B")
        .expect("the derived class");
    assert!(!text[at..].contains("throw null"), "{text}");
}
