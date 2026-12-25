//! A file, and the drawings in it.
use crate::common::ImageSource;
use crate::error::{Error, Lang};
use crate::scene::Scene;
use crate::sexpr::Tree;
use crate::text::{Fonts, GlyphSource};
use crate::{board, schematic};
use std::path::Path;

pub const MAX_FILE: u64 = 400_000_000;

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Kind {
    Board,
    Schematic,
    Footprint,
    Library,
}

/// One entry in the list of symbols.
pub struct Item {
    pub name: String,
    pub description: String,
}

pub struct Document {
    pub kind: Kind,
    pub items: Vec<Item>,
    tree: Tree,
    file: String,
}

pub struct Drawing {
    pub scene: Scene,
    /// Size and counts, for the user.
    pub summary: String,
    /// What is missing in the picture. Can be empty.
    pub note: String,
}

impl Document {
    pub fn open(path: &Path, cancelled: &dyn Fn() -> bool) -> Result<Document, Error> {
        let info = std::fs::metadata(path).map_err(|_| Error::CannotRead)?;
        if !info.is_file() {
            return Err(Error::CannotRead);
        }
        if info.len() > MAX_FILE {
            return Err(Error::TooLarge);
        }
        let data = std::fs::read(path).map_err(|_| Error::CannotRead)?;
        let name = path.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default();
        Document::parse(data, &name, cancelled)
    }

    pub fn parse(data: Vec<u8>, file: &str, cancelled: &dyn Fn() -> bool) -> Result<Document, Error> {
        let start = data.iter().position(|c| !c.is_ascii_whitespace()).unwrap_or(data.len());
        if data[start..].is_empty() {
            return Err(Error::Empty);
        }
        for old in ["EESchema", "PCBNEW-BOARD", "PCBNEW-LibModule"] {
            if data[start..].starts_with(old.as_bytes()) {
                return Err(Error::Legacy);
            }
        }
        let tree = Tree::parse(data, cancelled)?;
        if cancelled() {
            return Err(Error::Cancelled);
        }
        let kind = match tree.root().tag() {
            b"kicad_pcb" => Kind::Board,
            b"kicad_sch" => Kind::Schematic,
            b"footprint" | b"module" => Kind::Footprint,
            b"kicad_symbol_lib" => Kind::Library,
            _ => return Err(Error::NotSupported),
        };
        let items = if kind == Kind::Library {
            let mut known = std::collections::HashMap::new();
            let items: Vec<Item> = schematic::symbols(tree.root())
                .into_iter()
                .map(|s| Item { description: s.description(&mut known), name: s.name })
                .collect();
            if items.is_empty() {
                return Err(Error::Nothing);
            }
            items
        } else {
            let name = if kind == Kind::Footprint { tree.root().arg_text(0).into_owned() } else { file.to_string() };
            vec![Item { name, description: String::new() }]
        };
        Ok(Document { kind, items, tree, file: file.to_string() })
    }

    pub fn draw(
        &self,
        index: usize,
        lang: Lang,
        glyphs: Option<GlyphSource>,
        images: Option<ImageSource>,
        cancelled: &(dyn Fn() -> bool + Sync),
    ) -> Result<Drawing, Error> {
        if cancelled() {
            return Err(Error::Cancelled);
        }
        let fonts = Fonts::new(glyphs);
        let root = self.tree.root();
        let count = |n: usize, one: &str, many: &str, turkish: &str| match lang {
            Lang::English => format!("{n} {}", if n == 1 { one } else { many }),
            Lang::Turkish => format!("{n} {turkish}"),
        };
        let size = |s: [f64; 2]| format!("{} × {} mm", short(s[0]), short(s[1]));
        let mut parts: Vec<String> = Vec::new();
        let mut notes: Vec<String> = Vec::new();
        let (scene, unknown) = match self.kind {
            Kind::Board | Kind::Footprint => {
                let (scene, info) = board::read(root, fonts, images, lang, cancelled)?;
                if self.kind == Kind::Board {
                    if info.size[0] > 0.0 {
                        parts.push(size(info.size));
                    }
                    parts.push(count(info.copper, "copper layer", "copper layers", "bakır katman"));
                    parts.push(count(info.footprints, "footprint", "footprints", "ayak izi"));
                    parts.push(count(info.vias, "via", "vias", "via"));
                    if info.unfilled > 0 {
                        notes.push(match lang {
                            Lang::English => format!("{} without saved copper: only the outline is shown.", count(info.unfilled, "zone", "zones", "")),
                            Lang::Turkish => format!("{} bölgenin bakırı dosyada kayıtlı değil: yalnız sınırı gösteriliyor.", info.unfilled),
                        });
                    }
                } else {
                    parts.push(self.items[0].name.clone());
                    parts.push(count(info.pads, "pad", "pads", "ped"));
                }
                (scene, info.unknown)
            }
            Kind::Schematic => {
                let (scene, info) = schematic::read(root, &self.file, fonts, images, lang, cancelled)?;
                parts.push(size(info.size));
                parts.push(count(info.symbols, "symbol", "symbols", "sembol"));
                parts.push(count(info.wires, "wire", "wires", "tel"));
                if info.sheets > 0 {
                    parts.push(count(info.sheets, "sheet", "sheets", "alt sayfa"));
                    notes.push(lang.pick("The sheets are in files of their own.", "Alt sayfalar kendi dosyalarındadır.").into());
                }
                (scene, info.unknown)
            }
            Kind::Library => {
                let (scene, info) = schematic::read_symbol(&self.tree, index, fonts, lang, cancelled)?;
                let item = &self.items[index];
                parts.push(item.name.clone());
                parts.push(count(info.pins, "pin", "pins", "bacak"));
                if info.units > 1 {
                    parts.push(count(info.units, "unit", "units", "birim"));
                }
                if !item.description.is_empty() {
                    parts.push(item.description.clone());
                }
                (scene, info.unknown)
            }
        };
        if unknown > 0 {
            notes.push(match lang {
                Lang::English => format!("{} can't be shown.", count(unknown, "object", "objects", "")),
                Lang::Turkish => format!("{unknown} nesne gösterilemiyor."),
            });
        }
        Ok(Drawing { scene, summary: parts.join("  ·  "), note: notes.join(" ") })
    }
}

fn short(v: f64) -> String {
    let text = format!("{v:.2}");
    text.trim_end_matches('0').trim_end_matches('.').to_string()
}
