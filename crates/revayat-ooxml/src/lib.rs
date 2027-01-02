#![forbid(unsafe_code)]

mod docqa;
mod error;
mod fonts;
mod furniture;
mod illustration;
mod lists;
mod media;
mod opc;
mod profile;
mod reader;
mod render;
mod sections;
mod settings;
mod table;
mod writer;
pub use writer::navigation::navigation_only_toc_links;

pub use docqa::{check_docx, check_docx_with_profile, check_docx_with_profiles};
pub use error::OoxmlError;
pub use fonts::PERSIAN_FONT;
pub use illustration::{
    ILLUSTRATION_PROFILE_FILENAME, ILLUSTRATION_PROFILE_PART, ILLUSTRATIONS_DIR,
    IllustrationApproval, IllustrationProfile,
};
pub use opc::{
    DrawingExtent, Package, Relationship, drawing_extents, footnote_bodies, footnote_references,
    qname, text_of,
};
pub use profile::{FONT_PROFILE_FILENAME, FONT_PROFILE_PART, FontProfile, FontRole};
pub use reader::read_docx;
pub use writer::{BuildOptions, BuildReport, build_docx};
