//! What can go wrong, with a message for the user in both languages.

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Lang {
    English,
    Turkish,
}

impl Lang {
    pub fn pick<'a>(self, english: &'a str, turkish: &'a str) -> &'a str {
        match self {
            Lang::English => english,
            Lang::Turkish => turkish,
        }
    }
}

#[derive(Clone, PartialEq, Eq, Debug)]
pub enum Error {
    Cancelled,
    CannotRead,
    Empty,
    TooLarge,
    TooDeep,
    /// The text ends or breaks off in this line.
    Damaged(usize),
    /// A file of the old text formats, before the S-expressions.
    Legacy,
    NotSupported,
    /// Readable, but there is nothing to draw.
    Nothing,
}

impl Error {
    pub fn message(&self, lang: Lang) -> String {
        let text = match self {
            Error::Cancelled => lang.pick("Cancelled.", "İptal edildi."),
            Error::CannotRead => lang.pick("The file can't be read.", "Dosya okunamıyor."),
            Error::Empty => lang.pick("The file is empty.", "Dosya boş."),
            Error::TooLarge => lang.pick("The file is too large for a preview.", "Dosya önizleme için çok büyük."),
            Error::TooDeep => lang.pick("The file is damaged: it is nested too deeply.", "Dosya hasarlı: iç içe geçme sınırı aşıldı."),
            Error::Damaged(line) => {
                return match lang {
                    Lang::English => format!("The file is damaged or incomplete (line {line})."),
                    Lang::Turkish => format!("Dosya hasarlı veya eksik (satır {line})."),
                }
            }
            Error::Legacy => lang.pick(
                "This file is in the old format from before KiCad 4 (boards) or 6 (schematics). Open and save it with a newer version to see it here.",
                "Bu dosya KiCad 4 (kart) veya 6 (şema) öncesindeki eski biçimde. Burada görmek için yeni bir sürümle açıp kaydedin.",
            ),
            Error::NotSupported => lang.pick(
                "This is not a KiCad board, schematic, footprint or symbol library.",
                "Bu dosya bir KiCad kartı, şeması, ayak izi veya sembol kütüphanesi değil.",
            ),
            Error::Nothing => lang.pick("There is nothing to show in this file.", "Bu dosyada gösterilecek bir şey yok."),
        };
        text.to_string()
    }
}
