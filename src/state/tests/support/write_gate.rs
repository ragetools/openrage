//! The functions that can put bytes on disk inside an install, which the write-gate tests read.

/// Each function that can put bytes on disk inside an install, as (file under `src/state`, function, why it is a write).
pub(crate) const WRITES: &[(&str, &str, &str)] = &[
    (
        "file_io/mod.rs",
        "save_active_document",
        "Ctrl+S on a loose file, which reaches spawn_save",
    ),
    (
        "file_io/mod.rs",
        "save_active_document_as",
        "Save As to a path the picker offered",
    ),
    (
        "file_io/mod.rs",
        "save_dirty_archives",
        "rebuilding and replacing an archive on disk",
    ),
    (
        "os_drop.rs",
        "bring_paths_into_folder",
        "files and folders dropped from Explorer into an archive folder",
    ),
    (
        "extract_job.rs",
        "extract_rpf_nodes",
        "writing an archive's entries into a directory a picker chose, \
         which is the one write whose target the user aims freely",
    ),
    (
        "files_view/mod.rs",
        "export_rpf_node_as",
        "writing one archive entry to a file a Save dialog named",
    ),
    (
        "convert.rs",
        "write_conversion",
        "writing what a conversion made to the file or folder a dialog named",
    ),
    (
        "dlc_pack.rs",
        "create_dlc_pack",
        "building a DLC pack into the folder a dialog named",
    ),
    (
        "gltf.rs",
        "write_gltf",
        "writing a glTF export, and the .bin and textures beside it, where a dialog named",
    ),
    (
        "save_destination.rs",
        "save_entry_to",
        "saving a document opened from an archive into the archive, a \
         loose file or the overlay, whichever the user chose",
    ),
    (
        "overlay/copy.rs",
        "answer_overlay_copy",
        "copying a shipped archive into the mods overlay",
    ),
    (
        "mod_manager.rs",
        "answer_mod_move",
        "moving a mod's folder between the mods overlay and mods_",
    ),
    (
        "install/journal.rs",
        "undo_install_steps",
        "undoing steps of the install journal, which moves files back inside the install",
    ),
    (
        "asi_manager.rs",
        "apply_asi_action",
        "enabling, disabling, installing or removing an ASI plugin in the game folder",
    ),
    (
        "rpf/rpf_tree.rs",
        "rpf_add_folder",
        "a folder in an archive",
    ),
    (
        "rpf/rpf_tree.rs",
        "rpf_rename_node",
        "renaming an archive entry",
    ),
    (
        "rpf/rpf_tree.rs",
        "rpf_delete_node",
        "deleting an archive entry",
    ),
    (
        "delete_prompt.rs",
        "answer_delete",
        "the delete itself, once its question is answered",
    ),
    (
        "rpf/rpf_moves.rs",
        "rpf_move_nodes",
        "moving archive entries or files on disk, one row or several",
    ),
    (
        "rpf/rpf_tree.rs",
        "rpf_import_file_to_folder",
        "importing a file into an archive",
    ),
    ("mod.rs", "rpf_add_empty_file", "a new file in an archive"),
    (
        "clipboard/mod.rs",
        "paste_rows",
        "pasting copied rows into an archive or a folder, and taking a cut's away",
    ),
    (
        "undo.rs",
        "may_write",
        "an undo or redo of a paste's cut, writing the cut file back or sending it to the bin",
    ),
    (
        "defrag_job.rs",
        "defragment_archive",
        "rebuilding an archive in place without its slack",
    ),
    (
        "defrag_job.rs",
        "answer_defrag",
        "the defragment's write, asked again once the preview is answered",
    ),
    (
        "batch.rs",
        "batch_export",
        "writing what a batch makes of the rows into the folder a picker chose",
    ),
    (
        "overlay/refresh.rs",
        "refresh_overlay_copy",
        "rebuilding an overlay copy from the patched archive",
    ),
    (
        "gta6/bodies/gta6_resource_save/mod.rs",
        "save_edited_resource",
        "saving a GTA VI resource file's edited sections over it",
    ),
    (
        "rpf/rpf9_scan/mod.rs",
        "extract_scanned_bodies",
        "writing the bodies a scan found into the folder a picker chose",
    ),
    (
        "gta6/modding/batch_export.rs",
        "gta6_batch_export",
        "writing GTA VI files as people open them into the folder a picker chose",
    ),
    (
        "gta6/modding/text_search/mod.rs",
        "save_gta6_text_edits",
        "writing copies of GTA VI archives with edited texts into the folder a picker chose",
    ),
    (
        "gta6/modding/mod_package/mod.rs",
        "make_gta6_package_in",
        "writing a GTA VI mod package into the folder a picker chose",
    ),
    (
        "rpf/rpf9_scan/rpf9_table/gta6_archive_save/mod.rs",
        "write_copy_on_worker",
        "writing a copy of a GTA VI archive with edits to the path a picker chose",
    ),
    (
        "convert.rs",
        "export_awc_wav_to",
        "writing a decoded AWC WAV stream to a path a picker chose",
    ),
    (
        "convert.rs",
        "export_awc_ogg_to",
        "writing GTA VI AWC Ogg Opus streams into a folder a picker chose",
    ),
    (
        "media_playback.rs",
        "awc_opus_decode",
        "decoding an Opus stream to a WAV path a picker chose",
    ),
    (
        "scaleform.rs",
        "export_gfx_swf",
        "writing a Scaleform movie as an SWF to a path a picker chose",
    ),
    (
        "search_session.rs",
        "export_search_results",
        "writing search results TSV to a path a picker chose",
    ),
    (
        "gta6/textures/gta6_textures.rs",
        "export_texture_to",
        "writing a texture as PNG or DDS to a path a picker chose",
    ),
    (
        "gta6/textures/gta6_textures.rs",
        "export_bound_texture",
        "writing a bound GTA VI texture to a path a picker chose",
    ),
    (
        "workbench/problems_actions.rs",
        "export_problems",
        "writing the workbench Problems list to a path a picker chose",
    ),
    (
        "workbench/problems_actions.rs",
        "export_rules",
        "writing the Wardrobe rules list to a path a picker chose",
    ),
    (
        "workbench/wardrobe/operations.rs",
        "package_garment",
        "writing a garment package into a folder a picker chose",
    ),
    (
        "workbench/wardrobe/operations.rs",
        "export_files",
        "writing exported garment or variation files into a folder a picker chose",
    ),
    (
        "workbench/dressed/catalogue.rs",
        "begin_catalogue",
        "writing dressed garment catalogue or review pictures into a folder a picker chose",
    ),
    (
        "front_door/mod.rs",
        "save_project_as_template",
        "writing a project template JSON file to a path a picker chose",
    ),
    (
        "gta6/characters/mod.rs",
        "save_character_picture",
        "writing the character's picture as a PNG to a path a picker chose",
    ),
    (
        "gta6/characters/mod.rs",
        "export_character_gltf",
        "writing the character as a glTF binary to a path a picker chose",
    ),
    (
        "workbench/power.rs",
        "export_pack_package",
        "writing a clothing pack as one package file to a path a picker chose",
    ),
    (
        "project/io.rs",
        "save_project_to",
        "writing the project file, to a path a picker chose on Save project as",
    ),
    // ⚠ Not `answer_gta6_apply` in `gta6_modding/mod_package_install.rs`: installing a
    // package is the one write into GTA VI's install, which the gate refuses in every
    // mode, and it is asked by a question of its own.
];
