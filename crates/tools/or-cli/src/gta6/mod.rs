pub(crate) mod anim;
pub(crate) mod anim_scene;
pub(crate) mod bound_edits;
pub(crate) mod character;
pub(crate) mod cutscene;
pub(crate) mod dlc;
pub(crate) mod dlc_inspect;
pub(crate) mod embedded_texture;
pub(crate) mod expression_tracks;
pub(crate) mod expressions;
pub(crate) mod fragment;
pub(crate) mod fragment_regroup;
pub(crate) mod frame_pass;
pub(crate) mod group_map;
pub(crate) mod ids;
pub(crate) mod import;
pub(crate) mod install;
pub(crate) mod inverse;
pub(crate) mod keys;
pub(crate) mod map;
pub(crate) mod matcher;
pub(crate) mod meta_census;
pub(crate) mod meta_import;
pub(crate) mod mission;
pub(crate) mod model;
pub(crate) mod mods;
pub(crate) mod motion_detail;
pub(crate) mod names;
pub(crate) mod navmesh;
pub(crate) mod navmesh_edit;
pub(crate) mod other_bodies;
pub(crate) mod package;
pub(crate) mod particle_copies;
pub(crate) mod particles;
pub(crate) mod ped_catalogue;
pub(crate) mod project;
pub(crate) mod rdna;
pub(crate) mod refs;
pub(crate) mod relayout;
pub(crate) mod resource;
pub(crate) mod save;
pub(crate) mod scripts;
pub(crate) mod shaders;
pub(crate) mod shading;
pub(crate) mod spans;
pub(crate) mod text;
pub(crate) mod texture;
pub(crate) mod texture_replace;
pub(crate) mod trace;
pub(crate) mod translate;
pub(crate) mod uidata;
pub(crate) mod world;

use std::process::ExitCode;

const USAGE: &str = "\
usage: openrage-cli gta6 <verb> [args...]
  anim       GTA VI animations: replace one of a clip dictionary from a glTF or another dictionary
  mod        GTA VI mod packages: pack, conflicts, install as patched copies, list, uninstall
  cutscene   GTA VI cutscenes: list them, and one's cast, camera shots and clips
  character  GTA VI characters: list the outfits and kits of a build, assemble one from them, as text, JSON or glTF
  text       GTA VI text tables: find a key or words in every language of an install; set, add or remove a key
  refs       What a file of a GTA VI install names, or what names it";

/// `openrage-cli gta6 <verb>`: each verb run with the tracing level its reads want.
pub(crate) fn run(args: &[String]) -> ExitCode {
    let Some((verb, rest)) = args.split_first() else {
        eprintln!("{USAGE}");
        return ExitCode::from(2);
    };
    match verb.as_str() {
        "anim" => crate::with_cli_tracing(|| anim::run(rest)),
        "mod" => package::run(rest),
        "character" => crate::with_cli_tracing_at("warn", || character::run(rest)),
        "cutscene" => crate::with_cli_tracing_at("warn", || cutscene::run(rest)),
        "text" => crate::with_cli_tracing(|| text::run(rest)),
        "refs" => crate::with_cli_tracing_at("warn", || refs::run(rest)),
        "-h" | "--help" | "help" => {
            eprintln!("{USAGE}");
            ExitCode::SUCCESS
        }
        other => {
            eprintln!("Error: Unknown gta6 command '{other}'");
            eprintln!();
            eprintln!("{USAGE}");
            ExitCode::from(2)
        }
    }
}

#[cfg(test)]
mod tests {
    use std::process::ExitCode;

    #[test]
    fn gta6_answers_for_itself_with_its_usage() {
        let words = |w: &[&str]| w.iter().map(|w| w.to_string()).collect::<Vec<_>>();
        assert_eq!(crate::run(&words(&["gta6", "help"])), ExitCode::SUCCESS);
        assert_eq!(crate::run(&words(&["gta6"])), ExitCode::from(2));
        assert_eq!(crate::run(&words(&["gta6", "nothing"])), ExitCode::from(2));
    }
}
