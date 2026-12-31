//! The parameters of this kit's commands that name files or folders on disk (KHP A28), declared
//! as typed files in the commands' schemas (`kition_kit::files`): a host lends them, and a
//! headless kit keeps those commands from agents (the host opens, saves and exports documents).

use kition_kit::files::FileParam;

/// Every file or folder parameter of the kit's commands.
pub const FILES: &[FileParam] = &[
    FileParam::read("file.open", "path", &["kslide", "pptx", "potx", "ppsx"]),
    FileParam::write("file.save", "path", &["kslide", "pptx"]),
    FileParam::create("file.saveAs", "path", &["kslide", "pptx", "potx"]),
    FileParam::create("file.export", "path", &["pdf", "png", "jpg", "txt", "mp4", "pptx"]),
    FileParam::create("file.saveCopy", "path", &["kslide"]),
    FileParam::read("image.insert", "path", PICTURES),
    FileParam::read("image.change", "path", PICTURES),
    FileParam::read("audio.insert", "path", SOUNDS),
    FileParam::read("animation.sound", "path", SOUNDS),
    FileParam::read("transition.sound", "path", SOUNDS),
    FileParam::read("video.insert", "path", &["mp4", "m4v", "mov", "ogv", "mkv", "webm", "wmv", "avi"]),
    FileParam::read("font.embed", "path", &["ttf", "otf", "ttc", "otc"]),
];

/// The sounds a slide plays.
const SOUNDS: &[&str] = &["wav", "mp3", "m4a", "m4b", "aac", "flac", "ogg", "aiff", "aif", "mka", "weba", "wma"];

/// The pictures the engine recognizes by their bytes (`content_type`).
const PICTURES: &[&str] = &["png", "jpg", "jpeg", "gif", "webp", "bmp", "tif", "tiff", "svg", "emf", "wmf"];

#[cfg(test)]
mod tests {
    use kition_kit::KitDocument;

    use super::*;

    /// Parameters whose names read like files but are not: animation paths, directions, ink
    /// strokes, shape geometry.
    const NOT_FILES: &[(&str, &str)] = &[("drawing.erase", "path"), ("text.delete", "direction")];

    #[test]
    fn every_file_parameter_is_declared() {
        let doc = crate::SlideDocument::create("Untitled.kslide", 64, 64).unwrap_or_else(|error| panic!("{error}"));
        let problems = kition_kit::files::check(&doc.commands(), FILES, NOT_FILES);
        assert!(problems.is_empty(), "{problems:#?}");
    }

    /// The file of an inserted picture is a member of a parameter, which the table cannot name: it
    /// is typed where the parameter is (`described::key_type`).
    #[test]
    fn the_file_of_an_inserted_picture_is_declared() {
        let doc = crate::SlideDocument::create("Untitled.kslide", 64, 64).unwrap_or_else(|error| panic!("{error}"));
        for commands in [doc.commands(), doc.agent_commands()] {
            let insert = commands.iter().find(|command| command.id == "drawing.insert").and_then(|command| command.schema.as_ref());
            let path = insert.map(|schema| schema["picture"]["properties"]["path"].clone()).unwrap_or_default();
            assert!(kition_kit::schema::names_file(&path) && path["access"] == "read", "{path}");
        }
    }
}
