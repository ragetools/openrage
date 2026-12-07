//! `openrage-cli dlc`: build a DLC pack, and read one back.

use std::path::{Path, PathBuf};
use std::process::ExitCode;

use or_io::container::rpf::RpfEncryption;
use or_title::dlc::{
    create_dlc_pack, dlc_pack_of_folder, ContentChangeSetDef, ContentDef, ContentXml,
    SetupContentType, SetupData,
};

pub fn run(args: &[String]) -> ExitCode {
    let result = match args.first().map(String::as_str) {
        Some("create") => cmd_create(&args[1..]),
        Some("inspect") => cmd_inspect(&args[1..]),
        Some("create-gta6") => crate::gta6::dlc::run(&args[1..]),
        Some("-h") | Some("--help") | Some("help") => {
            print_usage();
            return ExitCode::SUCCESS;
        }
        Some(other) => Err(format!("unknown command: {other}")),
        None => {
            print_usage();
            return ExitCode::from(2);
        }
    };
    match result {
        Ok(()) => ExitCode::SUCCESS,
        Err(e) => {
            eprintln!("error: {e}");
            ExitCode::FAILURE
        }
    }
}

fn print_usage() {
    eprintln!(
        "Usage:\n  \
         openrage-cli dlc create <src_dir> <out_dir> --name <name> [--type compat|level|tu|paid]\n                          \
         [--order N] [--minor-order N] [--encryption open|aes|ng]\n  \
         openrage-cli dlc inspect <dlc.rpf | document>\n\n\
         inspect also reads one setup, content or change-set document, GTA V's or GTA VI's.\n\
         A GTA VI pack (RPF9) is read with its key snapshot: --keys <snapshot> [--exe <game.exe>].\n\n\
         create builds <out_dir>/<name>/dlc.rpf from everything under <src_dir>,\n\
         preserving the tree, and prints the dlclist.xml line the pack needs.\n\n\
         It never writes into a game install: install the pack by copying the\n\
         folder it produced and adding that line yourself.\n"
    );
}

/// What `dlc create` was asked for.
struct CreateArgs {
    src: PathBuf,
    out_root: PathBuf,
    name: String,
    content_type: SetupContentType,
    order: i32,
    minor_order: i32,
    encryption: RpfEncryption,
}

/// The arguments of `dlc create` as it reads them; an `Err` is what it refuses.
fn create_args(args: &[String]) -> Result<CreateArgs, String> {
    let parsed = crate::args::parse(
        args,
        &[
            "--name",
            "--type",
            "--order",
            "--minor-order",
            "--encryption",
        ],
        &[],
    )?;
    let name = parsed.value("--name").unwrap_or_default().to_string();
    let content_type = match parsed
        .value("--type")
        .map(str::to_ascii_lowercase)
        .as_deref()
    {
        None | Some("compat") => SetupContentType::CompatPack,
        Some("level") => SetupContentType::LevelPack,
        Some("tu") => SetupContentType::TitleUpdate,
        Some("paid") => SetupContentType::PaidPack,
        Some(other) => return Err(format!("unknown --type {other}")),
    };
    let number = |flag: &str, default: i32| match parsed.value(flag) {
        Some(v) => v.parse().map_err(|_| format!("{flag} wants a number")),
        None => Ok(default),
    };
    let order = number("--order", 255)?;
    let minor_order = number("--minor-order", 0)?;
    let encryption = match parsed
        .value("--encryption")
        .map(str::to_ascii_lowercase)
        .as_deref()
    {
        None | Some("open") => RpfEncryption::Open,
        Some("aes") => RpfEncryption::Aes,
        Some("ng") => RpfEncryption::Ng,
        Some(other) => return Err(format!("unknown --encryption {other}")),
    };

    let [src, out_root] = parsed.positional.as_slice() else {
        return Err("expected <src_dir> and <out_dir>".into());
    };
    if name.is_empty() {
        return Err("--name is required; it becomes the folder, the device and the hash".into());
    }
    Ok(CreateArgs {
        src: PathBuf::from(src),
        out_root: PathBuf::from(out_root),
        name,
        content_type,
        order,
        minor_order,
        encryption,
    })
}

/// Whether `args` are ones `dlc create` takes, read as it reads them and without building a pack.
pub(crate) fn accepts_create(args: &[String]) -> Result<(), String> {
    create_args(args).map(drop)
}

fn cmd_create(args: &[String]) -> Result<(), String> {
    let CreateArgs {
        src,
        out_root,
        name,
        content_type,
        order,
        minor_order,
        encryption,
    } = create_args(args)?;

    if !src.is_dir() {
        return Err(format!("{} is not a directory", src.display()));
    }

    let mut spec = dlc_pack_of_folder(&src, &name);
    spec.content_type = content_type;
    spec.order = order;
    spec.minor_order = minor_order;
    let (out, docs) =
        create_dlc_pack(&spec, &out_root, encryption, &mut |_| true).map_err(|e| e.to_string())?;

    println!("wrote {}", out.display());
    println!(
        "  {} file(s), device {}",
        spec.files.len(),
        spec.device_name()
    );
    println!("  registered against {}", spec.content_device());
    println!();
    println!("Add this to dlclist.xml, inside <Paths>:");
    println!("  <Item>{}</Item>", docs.dlclist_entry);
    Ok(())
}

fn cmd_inspect(args: &[String]) -> Result<(), String> {
    let parsed = crate::args::parse(args, &["--keys", "--exe"], &[])?;
    let keys_override = parsed.value("--keys").map(PathBuf::from);
    let Some(path) = parsed.positional.first() else {
        return Err("expected <dlc.rpf>".into());
    };
    let path = PathBuf::from(path);
    if crate::rpf::is_rpf9(&path) {
        return crate::gta6::dlc_inspect::run(&path, keys_override.as_deref(), &parsed);
    }
    if is_xml_document(&path)? {
        let bytes = std::fs::read(&path).map_err(|e| format!("{}: {e}", path.display()))?;
        return inspect_document(&bytes);
    }
    // ⚠ A shipped `dlc.rpf` is NG-encrypted, so the common case for this
    // command needs keys. They come from the install the archive sits in, so
    // reading a pack in place asks for nothing.
    let crypto = crate::rpf::resolve_read_provider(&path, keys_override.as_deref())?;
    let archive = or_io::container::rpf::RpfArchive::open_with(&path, crypto)
        .map_err(|e| format!("{}: {e}", path.display()))?;

    let read = |want: &str| archive.read(want).ok();

    let setup_bytes = read("setup2.xml").ok_or("no setup2.xml; this is not a DLC pack")?;
    let setup = SetupData::parse(&setup_bytes).map_err(|e| format!("setup2.xml: {e}"))?;
    print_setup(&setup);
    println!("registers against {}", setup.content_device());
    print_groups(&setup);

    let dat = if setup.dat_file.is_empty() {
        "content.xml".to_string()
    } else {
        setup.dat_file.clone()
    };
    let Some(content_bytes) = read(&dat) else {
        println!("\n{dat} is missing, so the pack registers nothing");
        return Ok(());
    };
    let content = ContentXml::parse(&content_bytes).map_err(|e| format!("{dat}: {e}"))?;
    print_content(&content);
    Ok(())
}

fn print_setup(setup: &SetupData) {
    println!("name      {}", setup.name_hash);
    println!("device    {}", setup.device_name);
    println!("type      {}", setup.type_name());
    println!("order     {} (minor {})", setup.order, setup.minor_order);
    if let Some(under_root) = setup.platform_data_under_root {
        println!("platform data under root {under_root}");
    }
}

fn print_groups(setup: &SetupData) {
    for group in &setup.content_change_set_groups {
        let names: Vec<&str> = group
            .content_change_sets
            .iter()
            .map(|c| c.value.as_str())
            .collect();
        println!("group     {} -> {}", group.name_hash, names.join(", "));
    }
}

/// Whether `path` holds an XML document rather than an archive, judged by its first bytes.
fn is_xml_document(path: &Path) -> Result<bool, String> {
    use std::io::Read;
    let mut head = [0u8; 64];
    let n = std::fs::File::open(path)
        .and_then(|mut f| f.read(&mut head))
        .map_err(|e| format!("{}: {e}", path.display()))?;
    let head = &head[..n];
    let head = head.strip_prefix(&[0xEF, 0xBB, 0xBF]).unwrap_or(head);
    Ok(head
        .iter()
        .find(|b| !b.is_ascii_whitespace())
        .is_some_and(|&b| b == b'<'))
}

/// A setup, content or change-set document given on its own: GTA V's `setup2.xml` and `content.xml`, or GTA VI's.
///
/// ⚠ Paths are printed as written: what GTA VI's `$(root)`, `$(target)` and
/// `$(common)` expand to is not known.
pub(crate) fn inspect_document(bytes: &[u8]) -> Result<(), String> {
    let setup = match SetupData::parse(bytes) {
        Ok(setup) => {
            print_setup(&setup);
            print_groups(&setup);
            return Ok(());
        }
        Err(e) => e,
    };
    let content = match ContentXml::parse(bytes) {
        Ok(content) => {
            print_content(&content);
            return Ok(());
        }
        Err(e) => e,
    };
    let def = match ContentDef::parse(bytes) {
        Ok(def) => {
            print_content_def(&def);
            return Ok(());
        }
        Err(e) => e,
    };
    match ContentChangeSetDef::parse(bytes) {
        Ok(set) => {
            print_change_set("change set", &set);
            Ok(())
        }
        Err(set) => Err(format!("{setup}; {content}; {def}; {set}")),
    }
}

fn print_content_def(def: &ContentDef) {
    println!(
        "GTA VI content definition: {} content set(s), {} included set(s), {} included change set(s)",
        def.content_sets.len(),
        def.included_sets.len(),
        def.included_changesets.len()
    );
    for inc in &def.included_changesets {
        let mut line = format!("includes  {}", inc.load_path);
        if !inc.changeset_include_flags.is_empty() {
            line.push_str(&format!(" [{}]", inc.changeset_include_flags.join(" ")));
        }
        if !inc.platform.is_empty() || !inc.subplatform.is_empty() {
            line.push_str(&format!(" (platform {} {})", inc.platform, inc.subplatform));
        }
        println!("{}", line.trim_end());
    }
    for set in &def.included_sets {
        println!("set file  {}", set.value);
    }
    for set in &def.content_sets {
        print_change_set("content set", set);
    }
    print_unread("", &def.unread);
}

fn print_change_set(what: &str, set: &ContentChangeSetDef) {
    println!(
        "{what} {} [{}]: {} file(s)",
        set.id,
        set.flags.join(" "),
        set.file_list.len()
    );
    let include_flags = set.changeset_include_flags.join(" ");
    for (label, value) in [
        ("registration group", &set.registration_group),
        ("associated map", &set.associated_map),
        ("include flags", &include_flags),
    ] {
        if !value.is_empty() {
            println!("  {label} {value}");
        }
    }
    if let Some(conditions) = &set.execution_conditions {
        println!(
            "  conditions active `{}`, generic `{}`",
            conditions.active_changeset_conditions, conditions.generic_conditions
        );
    }
    let mut types = std::collections::BTreeMap::<&str, usize>::new();
    for file in &set.file_list {
        *types.entry(file.file_type.as_str()).or_default() += 1;
    }
    for (file_type, n) in types {
        let name = if file_type.is_empty() {
            "(no fileType)"
        } else {
            file_type
        };
        println!("  {n:>5} {name}");
    }
    let mut flags = std::collections::BTreeMap::<&str, usize>::new();
    for flag in set.file_list.iter().flat_map(|f| &f.flags) {
        *flags.entry(flag.as_str()).or_default() += 1;
    }
    for (flag, n) in flags {
        println!("  {n:>5} file(s) flagged {flag}");
    }
    for (path_macro, n) in set.unexpanded() {
        println!(
            "  {n:>5} file(s) under {path_macro}, as written: no document states what it expands to"
        );
    }
    print_unread("  ", &set.unread);
}

fn print_unread(indent: &str, unread: &[String]) {
    for path in unread {
        println!("{indent}not read  {path}");
    }
}

fn print_content(content: &ContentXml) {
    let enabled = content.files_to_enable();
    println!(
        "\n{} data file(s), {} change set(s)",
        content.data_files.len(),
        content.content_change_sets.len()
    );

    // ⚠ The one thing worth saying out loud about a pack: a registered file
    // no change set enables never loads, and the pack looks like it works.
    let orphans: Vec<&str> = content
        .data_files
        .iter()
        .filter(|d| {
            d.disabled
                && !enabled
                    .iter()
                    .any(|e| e.value.eq_ignore_ascii_case(&d.filename))
        })
        .map(|d| d.filename.as_str())
        .collect();
    if orphans.is_empty() {
        println!("every disabled file is enabled by a change set");
    } else {
        println!(
            "{} registered file(s) are disabled and no change set enables them:",
            orphans.len()
        );
        for path in orphans.iter().take(10) {
            println!("  {path}");
        }
        if orphans.len() > 10 {
            println!("  … and {} more", orphans.len() - 10);
        }
    }
}
